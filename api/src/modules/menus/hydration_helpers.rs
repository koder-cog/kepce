//! Menü hidrasyonu için toplu veritabanı sorguları, alternatif geçmiş ve kalori yardımcıları.

use crate::modules::menus::dto::{AlternativeMenuDto, MealType, MenuItemDto};
use crate::modules::menus::hydration::{map_meal_type, meal_type_key};
use chrono::NaiveDate;
use sea_orm::sea_query::Expr;
use sea_orm::*;
use shared::domain::quality::content_guard::ContentGuard;
use shared::entities::{
    comments, dish_votes, menu_history, menu_votes, menus, prelude::*,
    sea_orm_active_enums::SentimentEnum,
};
use shared::infra::source_registry::{SourceRegistry, TrustTier};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, Default)]
pub struct DishVoteStats {
    pub total: i32,
    pub positive: i32,
    pub negative: i32,
    pub dislike_ratio: Option<f64>,
    pub like_ratio: Option<f64>,
}

pub struct MenuEngagement {
    pub comment_counts: HashMap<i32, i32>,
    pub rating_sums: HashMap<i32, i32>,
    pub vote_counts: HashMap<i32, i32>,
    pub my_votes: HashMap<i32, String>,
}

pub(crate) fn calculate_total_calories(items: &[MenuItemDto]) -> Option<i32> {
    let mut total = 0;
    let mut has_calories = false;
    for item in items {
        // Alternatif yemekler aynı öğünde seçilemeyen ek seçenekler olduğundan
        // tabldot toplam kalorisine çift eklenmez.
        if !item.is_alternative
            && let Some(cal) = item.calories
        {
            total += cal;
            has_calories = true;
        }
    }
    if has_calories { Some(total) } else { None }
}

pub fn parse_alternative_from_history(
    hist: &menu_history::Model,
    meal_type: MealType,
) -> Option<AlternativeMenuDto> {
    let payload = &hist.dishes_payload;
    let dish_list = payload
        .as_array()
        .or_else(|| payload.get("dishes").and_then(|d| d.as_array()))?;

    let mut items = Vec::new();
    for (idx, val) in dish_list.iter().enumerate() {
        let name = match val {
            serde_json::Value::String(s) => s.trim().to_string(),
            serde_json::Value::Object(map) => map
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            _ => continue,
        };
        if name.is_empty() || ContentGuard::is_junk_dish_text(&name) {
            continue;
        }
        let is_alt = val
            .get("is_alternative")
            .and_then(|b| b.as_bool())
            .unwrap_or(false);
        items.push(MenuItemDto {
            order_index: idx as i32,
            name,
            raw_name: None,
            is_alternative: is_alt,
            amount: None,
            calories: None,
            price: None,
            category: None,
            master_data: None,
        });
    }

    if items.is_empty() {
        return None;
    }

    Some(AlternativeMenuDto {
        id: Some(hist.id),
        source_type: hist.source_type.clone(),
        meal_type,
        items,
        calories: None,
    })
}

pub fn compute_menu_dishes_signature(items: &[MenuItemDto]) -> Vec<String> {
    let mut names: Vec<String> = items
        .iter()
        .map(|it| {
            it.raw_name
                .as_deref()
                .unwrap_or(&it.name)
                .trim()
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .collect();
    names.sort();
    names
}

pub async fn get_dish_vote_stats_map(
    db: &DatabaseConnection,
    dish_ids: &[i32],
) -> HashMap<i32, DishVoteStats> {
    if dish_ids.is_empty() {
        return HashMap::new();
    }

    let rows: Vec<(i32, i64, i64, i64)> = dish_votes::Entity::find()
        .select_only()
        .column(dish_votes::Column::DishId)
        .column_as(dish_votes::Column::Id.count(), "total_votes")
        .column_as(
            Expr::cust("COALESCE(SUM(CASE WHEN sentiment = 'positive' THEN 1 ELSE 0 END), 0)"),
            "positive_votes",
        )
        .column_as(
            Expr::cust("COALESCE(SUM(CASE WHEN sentiment = 'negative' THEN 1 ELSE 0 END), 0)"),
            "negative_votes",
        )
        .filter(dish_votes::Column::DishId.is_in(dish_ids.to_vec()))
        .group_by(dish_votes::Column::DishId)
        .into_tuple()
        .all(db)
        .await
        .unwrap_or_default();

    rows.into_iter()
        .map(|(d_id, total, pos, neg)| {
            let (like_ratio, dislike_ratio) = if total > 0 {
                (
                    Some((pos as f64) / (total as f64)),
                    Some((neg as f64) / (total as f64)),
                )
            } else {
                (None, None)
            };
            (
                d_id,
                DishVoteStats {
                    total: total as i32,
                    positive: pos as i32,
                    negative: neg as i32,
                    dislike_ratio,
                    like_ratio,
                },
            )
        })
        .collect()
}

pub async fn load_history_map(
    db: &DatabaseConnection,
    menus: &[menus::Model],
) -> HashMap<(i32, NaiveDate, String), Vec<menu_history::Model>> {
    let dates: Vec<NaiveDate> = menus.iter().map(|m| m.serve_date).collect();
    let city_ids: Vec<i32> = menus.iter().map(|m| m.city_id).collect();
    if dates.is_empty() || city_ids.is_empty() {
        return HashMap::new();
    }

    let records = MenuHistory::find()
        .filter(menu_history::Column::CityId.is_in(city_ids))
        .filter(menu_history::Column::ServeDate.is_in(dates))
        .order_by_desc(menu_history::Column::Id)
        .all(db)
        .await
        .unwrap_or_default();

    let mut map: HashMap<(i32, NaiveDate, String), Vec<menu_history::Model>> = HashMap::new();
    for hist in records {
        let key = (hist.city_id, hist.serve_date, hist.meal_type.to_lowercase());
        map.entry(key).or_default().push(hist);
    }
    map
}

pub async fn load_menu_engagement(
    db: &DatabaseConnection,
    menu_ids: &[i32],
    user_id: Option<uuid::Uuid>,
) -> MenuEngagement {
    if menu_ids.is_empty() {
        return MenuEngagement {
            comment_counts: HashMap::new(),
            rating_sums: HashMap::new(),
            vote_counts: HashMap::new(),
            my_votes: HashMap::new(),
        };
    }

    let comment_counts = comments::Entity::find()
        .select_only()
        .column(comments::Column::MenuId)
        .column_as(comments::Column::Id.count(), "count")
        .filter(comments::Column::MenuId.is_in(menu_ids.to_vec()))
        .filter(comments::Column::IsDeleted.eq(false))
        .group_by(comments::Column::MenuId)
        .into_tuple::<(i32, i64)>()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|(m_id, count)| (m_id, count as i32))
        .collect();

    let stats: Vec<(i32, i64, i64)> = menu_votes::Entity::find()
        .select_only()
        .column(menu_votes::Column::MenuId)
        .column_as(menu_votes::Column::Id.count(), "vote_count")
        .column_as(
            Expr::cust("SUM(CASE WHEN sentiment = 'positive' THEN 1 WHEN sentiment = 'negative' THEN -1 ELSE 0 END)"),
            "rating_sum",
        )
        .filter(menu_votes::Column::MenuId.is_in(menu_ids.to_vec()))
        .group_by(menu_votes::Column::MenuId)
        .into_tuple()
        .all(db)
        .await
        .unwrap_or_default();

    let (mut vote_counts, mut rating_sums) = (HashMap::new(), HashMap::new());
    for (m_id, count, sum) in stats {
        vote_counts.insert(m_id, count as i32);
        rating_sums.insert(m_id, sum as i32);
    }

    let mut my_votes = HashMap::new();
    if let Some(uid) = user_id {
        let votes = menu_votes::Entity::find()
            .filter(menu_votes::Column::MenuId.is_in(menu_ids.to_vec()))
            .filter(menu_votes::Column::UserId.eq(uid))
            .all(db)
            .await
            .unwrap_or_default();
        for v in votes {
            let sent = match v.sentiment {
                SentimentEnum::Positive => "positive",
                SentimentEnum::Negative => "negative",
                SentimentEnum::Neutral => "neutral",
            };
            my_votes.insert(v.menu_id, sent.to_string());
        }
    }

    MenuEngagement {
        comment_counts,
        rating_sums,
        vote_counts,
        my_votes,
    }
}

pub fn collect_alternatives(
    menu: &menus::Model,
    items: &[MenuItemDto],
    history_map: &HashMap<(i32, NaiveDate, String), Vec<menu_history::Model>>,
) -> Vec<AlternativeMenuDto> {
    let key = (
        menu.city_id,
        menu.serve_date,
        meal_type_key(&menu.meal_type).to_string(),
    );
    let Some(hist_list) = history_map.get(&key) else {
        return vec![];
    };
    let meal_type_enum = map_meal_type(&menu.meal_type);
    let current_src = menu.source_type.as_deref().unwrap_or("unknown");
    let main_sig = compute_menu_dishes_signature(items);
    let mut seen_signatures = HashSet::new();
    if !main_sig.is_empty() {
        seen_signatures.insert(main_sig);
    }
    let mut seen_sources = HashSet::new();
    let mut alternatives = Vec::new();

    for hist in hist_list {
        let meta = SourceRegistry::resolve(&hist.source_type);
        if meta.tier == TrustTier::Quarantined {
            continue;
        }
        if hist.source_type != current_src
            && seen_sources.insert(hist.source_type.clone())
            && let Some(alt_dto) = parse_alternative_from_history(hist, meal_type_enum.clone())
        {
            let alt_sig = compute_menu_dishes_signature(&alt_dto.items);
            if !alt_sig.is_empty() && seen_signatures.insert(alt_sig) {
                alternatives.push(alt_dto);
            }
        }
    }
    alternatives
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::menus::dto::DishMasterDataDto;

    fn make_item(
        name: &str,
        raw_name: Option<&str>,
        is_alt: bool,
        calories: Option<i32>,
    ) -> MenuItemDto {
        MenuItemDto {
            order_index: 0,
            name: name.into(),
            raw_name: raw_name.map(Into::into),
            is_alternative: is_alt,
            amount: None,
            calories,
            price: None,
            category: None,
            master_data: calories.map(|c| DishMasterDataDto {
                dish_id: 1,
                name: name.into(),
                is_celiac: false,
                is_vegan: false,
                is_vegetarian: false,
                estimated_calories: Some(c),
                total_votes: 0,
                positive_votes: 0,
                negative_votes: 0,
                dislike_ratio: None,
                like_ratio: None,
            }),
        }
    }

    #[test]
    fn test_calculate_total_calories() {
        assert_eq!(calculate_total_calories(&[]), None);
        assert_eq!(
            calculate_total_calories(&[make_item("A", None, false, None)]),
            None
        );
        assert_eq!(
            calculate_total_calories(&[
                make_item("A", None, false, Some(250)),
                make_item("Alt", None, true, Some(600)),
                make_item("B", None, false, Some(350)),
            ]),
            Some(600)
        );
    }

    #[test]
    fn test_parse_alternative_from_history() {
        let hist_obj = menu_history::Model {
            id: 10,
            city_id: 34,
            serve_date: NaiveDate::from_ymd_opt(2026, 9, 13).unwrap(),
            meal_type: "dinner".into(),
            source_type: "kykyemek".into(),
            submitted_by: None,
            dishes_payload: serde_json::json!({
                "dishes": [
                    { "name": "Mercimek Çorbası", "is_alternative": false },
                    { "name": "Kuru Fasulye", "is_alternative": false }
                ]
            }),
            created_at: None,
        };
        let alt = parse_alternative_from_history(&hist_obj, MealType::Dinner).unwrap();
        assert_eq!(alt.items.len(), 2);

        let hist_junk = menu_history::Model {
            dishes_payload: serde_json::json!([
                "Veri yok. Menüye sahipseniz bize yazın",
                "Ezogelin Çorbası"
            ]),
            ..hist_obj
        };
        let alt2 = parse_alternative_from_history(&hist_junk, MealType::Dinner).unwrap();
        assert_eq!(alt2.items.len(), 1);
        assert_eq!(alt2.items[0].name, "Ezogelin Çorbası");
    }

    #[test]
    fn test_compute_menu_dishes_signature_deduplication() {
        let items1 = vec![
            make_item("Mercimek Çorbası", None, false, None),
            make_item("Pirinç Pilavı", None, false, None),
        ];
        let items2 = vec![
            make_item("pirinç pilavı", Some("  pirinç pilavı  "), false, None),
            make_item("Mercimek Çorbası", Some("Mercimek Çorbası."), false, None),
        ];
        assert_eq!(
            compute_menu_dishes_signature(&items1),
            compute_menu_dishes_signature(&items2)
        );
    }
}
