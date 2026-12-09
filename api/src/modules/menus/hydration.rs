//! Menü DTO hidrasyonu, durum dönüşümü ve hibrit fiyat çözümleme servisi.

use crate::modules::menus::dto::{
    DishMasterDataDto, MealType, MenuItemDto, MenuResponseDto, TakeawayMenuDto,
};
use crate::modules::menus::hydration_helpers::{
    calculate_total_calories, collect_alternatives, get_dish_vote_stats_map, load_history_map,
    load_menu_engagement,
};
use crate::modules::menus::menu_service::MenuError;
use crate::modules::menus::pricing_service;
use sea_orm::*;
use shared::domain::quality::content_guard::ContentGuard;
use shared::entities::{
    cities, dish_aliases, dishes, menu_dishes, menus,
    sea_orm_active_enums::{MealTypeEnum, MenuStatusEnum},
};
use std::collections::HashMap;

pub const KEPCE_ATTRIBUTION: &str = "https://kepce.org - Veriler FSEK Ek Madde 8 ve TTK Madde 55 uyarınca kaynak belirtilerek kullanılabilir.";

/// Özel/basılı fiyat varsa onu döndürür, yoksa dinamik fiyat yedeğini kullanır.
pub fn resolve_item_price(
    db_price: Option<sea_orm::prelude::Decimal>,
    fallback_price: Option<f64>,
) -> Option<f64> {
    db_price
        .and_then(|d| d.to_string().parse::<f64>().ok())
        .or(fallback_price)
}

pub fn map_meal_type(db_meal_type: &MealTypeEnum) -> MealType {
    match db_meal_type {
        MealTypeEnum::Breakfast => MealType::Breakfast,
        MealTypeEnum::Lunch => MealType::Lunch,
        MealTypeEnum::Dinner => MealType::Dinner,
    }
}

pub fn meal_type_key(db_meal_type: &MealTypeEnum) -> &'static str {
    match db_meal_type {
        MealTypeEnum::Breakfast => "breakfast",
        MealTypeEnum::Lunch => "lunch",
        MealTypeEnum::Dinner => "dinner",
    }
}

pub fn map_menu_status(status: &MenuStatusEnum) -> String {
    match status {
        MenuStatusEnum::Pending => "pending".to_string(),
        MenuStatusEnum::Approved => "approved".to_string(),
        MenuStatusEnum::Rejected => "rejected".to_string(),
    }
}

/// Verilen menü ve şehir çiftlerini N+1 sorgu üretmeden tam `MenuResponseDto` listesine dönüştürür.
pub async fn hydrate_menus(
    db: &DatabaseConnection,
    menus_with_cities: Vec<(menus::Model, Option<cities::Model>)>,
    dietary_type: Option<String>,
    user_id: Option<uuid::Uuid>,
    include_alternatives: bool,
    drop_empty: bool,
) -> Result<Vec<MenuResponseDto>, MenuError> {
    if menus_with_cities.is_empty() {
        return Ok(vec![]);
    }

    let menus: Vec<menus::Model> = menus_with_cities.iter().map(|(m, _)| m.clone()).collect();
    let history_map = if include_alternatives {
        load_history_map(db, &menus).await
    } else {
        HashMap::new()
    };

    let menu_dishes_groups = menus
        .load_many(
            menu_dishes::Entity::find().order_by_asc(menu_dishes::Column::OrderIndex),
            db,
        )
        .await
        .map_err(MenuError::DatabaseError)?;
    let flat_menu_dishes: Vec<menu_dishes::Model> =
        menu_dishes_groups.iter().flatten().cloned().collect();
    let dish_aliases_opts = flat_menu_dishes
        .load_one(dish_aliases::Entity, db)
        .await
        .map_err(MenuError::DatabaseError)?;
    let flat_dish_aliases: Vec<dish_aliases::Model> =
        dish_aliases_opts.iter().flatten().cloned().collect();
    let dishes_opts = flat_dish_aliases
        .load_one(dishes::Entity, db)
        .await
        .map_err(MenuError::DatabaseError)?;

    let menu_ids: Vec<i32> = menus.iter().map(|m| m.id).collect();
    let engagement = load_menu_engagement(db, &menu_ids, user_id).await;
    let dish_ids: Vec<i32> = dishes_opts.iter().flatten().map(|d| d.id).collect();
    let dish_stats_map = get_dish_vote_stats_map(db, &dish_ids).await;
    let is_celiac_mode = dietary_type.as_deref() == Some("celiac");

    let mut result = Vec::with_capacity(menus.len());
    let (mut alias_idx, mut dish_idx) = (0usize, 0usize);

    for (i, (menu, city_opt)) in menus_with_cities.into_iter().enumerate() {
        let Some(city) = city_opt else {
            // Şehir kaydı olmayan menü atlansa da düzleştirilmiş indisler senkron tutulur.
            for _ in &menu_dishes_groups[i] {
                if dish_aliases_opts[alias_idx].is_some() {
                    dish_idx += 1;
                }
                alias_idx += 1;
            }
            continue;
        };

        let mut items = Vec::with_capacity(menu_dishes_groups[i].len());
        let mut takeaway_map: HashMap<String, Vec<MenuItemDto>> = HashMap::new();
        let meal_str = meal_type_key(&menu.meal_type);

        for md in &menu_dishes_groups[i] {
            let alias = dish_aliases_opts[alias_idx].as_ref().ok_or_else(|| {
                MenuError::DatabaseError(DbErr::Custom(
                    "Yabancı anahtar bozuk: Alias bulunamadı".into(),
                ))
            })?;
            alias_idx += 1;
            let dish_opt = &dishes_opts[dish_idx];
            dish_idx += 1;

            if ContentGuard::is_junk_dish_text(&alias.name) {
                continue;
            }

            let master_data = dish_opt.as_ref().map(|dish| {
                let stats = dish_stats_map.get(&dish.id).copied().unwrap_or_default();
                DishMasterDataDto {
                    dish_id: dish.id,
                    name: dish.name.clone(),
                    is_celiac: dish.is_celiac,
                    is_vegan: dish.is_vegan,
                    is_vegetarian: dish.is_vegetarian,
                    estimated_calories: dish.estimated_calories,
                    total_votes: stats.total,
                    positive_votes: stats.positive,
                    negative_votes: stats.negative,
                    dislike_ratio: stats.dislike_ratio,
                    like_ratio: stats.like_ratio,
                }
            });

            let dish_is_celiac = master_data.as_ref().is_some_and(|m| m.is_celiac);
            let pkg_upper = md.package_name.to_uppercase();
            let is_celiac_pkg = pkg_upper.contains("ÇÖLYAK") || pkg_upper.contains("COLYAK");
            let is_takeaway_pkg = md.package_name != "NORMAL" && !is_celiac_pkg;
            let dish_category = dish_opt
                .as_ref()
                .and_then(|d| d.category.clone())
                .filter(|c| c != "dish" && !c.is_empty());
            let dish_name_for_pricing = dish_opt
                .as_ref()
                .map(|d| d.name.as_str())
                .unwrap_or(alias.name.as_str());

            let price_info = pricing_service::get_pricing_info_for_city(
                &city.slug,
                Some(menu.serve_date),
                meal_str,
                dish_category.as_deref(),
                dish_name_for_pricing,
            );
            let amount = md
                .amount
                .clone()
                .or_else(|| price_info.as_ref().map(|p| p.amount.clone()));
            let price = resolve_item_price(md.price, price_info.map(|p| p.price as f64));
            let display_name = master_data
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_else(|| alias.name.clone());
            let raw_name = (display_name != alias.name).then(|| alias.name.clone());
            let calories = md
                .calories
                .or_else(|| master_data.as_ref().and_then(|m| m.estimated_calories));

            let item_dto = MenuItemDto {
                order_index: md.order_index,
                name: display_name,
                raw_name,
                is_alternative: md.is_alternative,
                amount,
                calories,
                price,
                category: dish_category,
                master_data,
            };

            if is_celiac_mode {
                if is_celiac_pkg || (md.package_name == "NORMAL" && dish_is_celiac) {
                    if is_takeaway_pkg {
                        takeaway_map
                            .entry(md.package_name.clone())
                            .or_default()
                            .push(item_dto);
                    } else {
                        items.push(item_dto);
                    }
                }
            } else if !is_celiac_pkg {
                if md.package_name != "NORMAL" {
                    takeaway_map
                        .entry(md.package_name.clone())
                        .or_default()
                        .push(item_dto);
                } else {
                    items.push(item_dto);
                }
            }
        }

        let mut takeaways: Vec<TakeawayMenuDto> = takeaway_map
            .into_iter()
            .map(|(name, mut t_items)| {
                t_items.sort_by_key(|it| (it.order_index, it.is_alternative));
                TakeawayMenuDto {
                    name,
                    items: t_items,
                }
            })
            .collect();
        takeaways.sort_by(|a, b| a.name.cmp(&b.name));

        if drop_empty && items.is_empty() && takeaways.is_empty() {
            continue;
        }

        let alternatives = if include_alternatives {
            collect_alternatives(&menu, &items, &history_map)
        } else {
            vec![]
        };

        result.push(MenuResponseDto {
            id: menu.id,
            city_name: city.name,
            city_slug: city.slug.clone(),
            serve_date: menu.serve_date,
            meal_type: map_meal_type(&menu.meal_type),
            source_type: menu.source_type.unwrap_or_else(|| "unknown".to_string()),
            status: map_menu_status(&menu.status),
            bot_commentary: menu.bot_commentary.clone(),
            notice: menu.notice.clone(),
            comment_count: *engagement.comment_counts.get(&menu.id).unwrap_or(&0),
            rating_sum: *engagement.rating_sums.get(&menu.id).unwrap_or(&0),
            vote_count: *engagement.vote_counts.get(&menu.id).unwrap_or(&0),
            my_vote: engagement.my_votes.get(&menu.id).cloned(),
            calculated_calories: calculate_total_calories(&items),
            items,
            takeaways,
            alternatives,
            calorie_range_min: menu.calorie_range_min,
            calorie_range_max: menu.calorie_range_max,
            attribution: Some(KEPCE_ATTRIBUTION.to_string()),
        });
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_item_price_prefers_db_price() {
        let fixed = sea_orm::prelude::Decimal::new(1450, 2);
        assert_eq!(resolve_item_price(Some(fixed), Some(99.0)), Some(14.5));
        assert_eq!(resolve_item_price(None, Some(99.0)), Some(99.0));
        assert_eq!(resolve_item_price(None, None), None);
    }
}
