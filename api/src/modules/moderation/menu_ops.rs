//! Menü moderasyon iş mantığı: oluşturma, öğe güncelleme ve il kapsama sorgusu.

use super::error::ModerationError;
use crate::modules::moderation::dto::moderation::{
    CreateMenuDto, MenuDishItemInputDto, UpdateMenuItemsDto,
};
use chrono::NaiveDate;
use sea_orm::*;
use shared::entities::{
    dish_aliases, dishes, menu_dishes, menus,
    sea_orm_active_enums::{MealTypeEnum, MenuStatusEnum},
};
use std::collections::BTreeMap;
use uuid::Uuid;

pub fn parse_meal_type(raw: &str) -> Result<MealTypeEnum, ModerationError> {
    match raw.to_lowercase().as_str() {
        "breakfast" | "kahvalti" | "kahvaltı" => Ok(MealTypeEnum::Breakfast),
        "lunch" | "ogle" | "öğle" => Ok(MealTypeEnum::Lunch),
        "dinner" | "aksam" | "akşam" => Ok(MealTypeEnum::Dinner),
        other => Err(ModerationError::InvalidMealType(other.to_string())),
    }
}

pub fn meal_type_str(meal: &MealTypeEnum) -> &'static str {
    match meal {
        MealTypeEnum::Breakfast => "breakfast",
        MealTypeEnum::Lunch => "lunch",
        MealTypeEnum::Dinner => "dinner",
    }
}

pub fn menu_status_str(status: &MenuStatusEnum) -> &'static str {
    match status {
        MenuStatusEnum::Pending => "pending",
        MenuStatusEnum::Approved => "approved",
        MenuStatusEnum::Rejected => "rejected",
    }
}

/// Moderasyon panelinden yeni menü oluşturur.
pub async fn create_menu(
    db: &DatabaseConnection,
    dto: CreateMenuDto,
    submitted_by: Uuid,
) -> Result<menus::Model, ModerationError> {
    let meal_type = parse_meal_type(&dto.meal_type)?;

    let existing = menus::Entity::find()
        .filter(menus::Column::CityId.eq(dto.city_id))
        .filter(menus::Column::ServeDate.eq(dto.serve_date))
        .filter(menus::Column::MealType.eq(meal_type.clone()))
        .one(db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    if existing.is_some() {
        return Err(ModerationError::MenuAlreadyExists);
    }

    let new_menu = menus::ActiveModel {
        city_id: Set(dto.city_id),
        serve_date: Set(dto.serve_date),
        meal_type: Set(meal_type),
        source_type: Set(dto.source_type.or_else(|| Some("kepce-admin".to_string()))),
        status: Set(MenuStatusEnum::Approved),
        notice: Set(dto.notice),
        submitted_by: Set(Some(submitted_by)),
        ..Default::default()
    };

    new_menu
        .insert(db)
        .await
        .map_err(ModerationError::DatabaseError)
}

/// Menü öğelerini ve isteğe bağlı menü not/kaynak alanlarını günceller.
pub async fn update_menu_items(
    db: &DatabaseConnection,
    menu_id: i32,
    payload: UpdateMenuItemsDto,
) -> Result<(), ModerationError> {
    let txn = db.begin().await.map_err(ModerationError::DatabaseError)?;

    if (payload.notice.is_some() || payload.source_type.is_some())
        && let Some(menu) = menus::Entity::find_by_id(menu_id)
            .one(&txn)
            .await
            .map_err(ModerationError::DatabaseError)?
    {
        let mut active: menus::ActiveModel = menu.into();
        if let Some(notice) = payload.notice {
            let trimmed = notice.trim();
            active.notice = Set((!trimmed.is_empty()).then(|| trimmed.to_string()));
        }
        if let Some(source_type) = payload.source_type {
            let trimmed = source_type.trim();
            active.source_type = Set((!trimmed.is_empty()).then(|| trimmed.to_string()));
        }
        active
            .update(&txn)
            .await
            .map_err(ModerationError::DatabaseError)?;
    }

    let items_to_process: Vec<MenuDishItemInputDto> = if let Some(items) = payload.items {
        items
    } else {
        payload
            .dish_ids
            .into_iter()
            .enumerate()
            .map(|(index, id)| MenuDishItemInputDto {
                dish_id: id,
                order_index: index as i32,
                is_alternative: false,
                package_name: "NORMAL".to_string(),
            })
            .collect()
    };

    menu_dishes::Entity::delete_many()
        .filter(menu_dishes::Column::MenuId.eq(menu_id))
        .exec(&txn)
        .await
        .map_err(ModerationError::DatabaseError)?;

    const MAX_MENU_ITEMS: usize = 200;
    if items_to_process.len() > MAX_MENU_ITEMS {
        return Err(ModerationError::DatabaseError(DbErr::Custom(
            "Bir menüde en fazla 200 öğe bulunabilir.".to_string(),
        )));
    }

    if !items_to_process.is_empty() {
        let mut inserts = Vec::with_capacity(items_to_process.len().min(MAX_MENU_ITEMS));
        for item in items_to_process {
            let alias_id = resolve_dish_alias_id(&txn, item.dish_id).await?;
            let pkg = if item.package_name.trim().is_empty() {
                "NORMAL".to_string()
            } else {
                item.package_name.trim().to_string()
            };

            inserts.push(menu_dishes::ActiveModel {
                menu_id: Set(menu_id),
                dish_alias_id: Set(alias_id),
                order_index: Set(item.order_index),
                is_alternative: Set(item.is_alternative),
                package_name: Set(pkg),
                ..Default::default()
            });
        }
        menu_dishes::Entity::insert_many(inserts)
            .exec(&txn)
            .await
            .map_err(ModerationError::DatabaseError)?;
    }

    txn.commit().await.map_err(ModerationError::DatabaseError)?;
    Ok(())
}

async fn resolve_dish_alias_id(
    txn: &DatabaseTransaction,
    dish_id: i32,
) -> Result<i32, ModerationError> {
    if let Some(direct) = dish_aliases::Entity::find_by_id(dish_id)
        .one(txn)
        .await
        .map_err(ModerationError::DatabaseError)?
        && direct.dish_id == Some(dish_id)
    {
        return Ok(direct.id);
    }

    if let Some(alias) = dish_aliases::Entity::find()
        .filter(dish_aliases::Column::DishId.eq(dish_id))
        .order_by_asc(dish_aliases::Column::Id)
        .one(txn)
        .await
        .map_err(ModerationError::DatabaseError)?
    {
        return Ok(alias.id);
    }

    if let Some(dish) = dishes::Entity::find_by_id(dish_id)
        .one(txn)
        .await
        .map_err(ModerationError::DatabaseError)?
    {
        let new_alias = dish_aliases::ActiveModel {
            name: Set(dish.name),
            dish_id: Set(Some(dish.id)),
            ..Default::default()
        };
        let inserted = new_alias
            .insert(txn)
            .await
            .map_err(ModerationError::DatabaseError)?;
        return Ok(inserted.id);
    }

    Err(ModerationError::DatabaseError(DbErr::Custom(format!(
        "Yemek bulunamadı: {dish_id}"
    ))))
}

/// Onaylanan menüden başlayarak aynı şehir ve öğünün ileriye dönük hash zincirini yeniler.
pub async fn refresh_hash_chain(
    db: &DatabaseConnection,
    city_id: i32,
    meal_type: &MealTypeEnum,
    serve_date: NaiveDate,
) -> Result<(), ModerationError> {
    shared::infra::immutable_store::ImmutableStore::recalculate_chain_from_date(
        db, city_id, meal_type, serve_date,
    )
    .await
    .map_err(ModerationError::DatabaseError)
}

pub fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

pub async fn build_kitchen_coverage(
    db: &DatabaseConnection,
    year: i32,
    month: i32,
) -> Result<serde_json::Value, ModerationError> {
    let sql = r#"
        SELECT
            c.id AS city_id,
            c.name AS city_name,
            c.slug AS city_slug,
            m.id AS menu_id,
            TO_CHAR(m.serve_date, 'YYYY-MM-DD') AS menu_date,
            EXTRACT(DAY FROM m.serve_date)::int AS day_num,
            m.meal_type::text AS meal_type,
            (m.status = 'approved') AS is_approved,
            m.source_type AS source,
            (m.bot_commentary IS NOT NULL AND m.bot_commentary != '') AS has_bot_commentary,
            (SELECT COUNT(*) FROM menu_dishes md WHERE md.menu_id = m.id)::int AS dish_count
        FROM cities c
        LEFT JOIN menus m ON m.city_id = c.id
            AND m.status != 'rejected'
            AND EXTRACT(YEAR FROM m.serve_date) = $1
            AND EXTRACT(MONTH FROM m.serve_date) = $2
        ORDER BY c.id ASC, m.serve_date ASC;
    "#;

    let stmt = Statement::from_sql_and_values(
        db.get_database_backend(),
        sql,
        vec![year.into(), month.into()],
    );
    let rows = db
        .query_all(stmt)
        .await
        .map_err(ModerationError::DatabaseError)?;

    struct CityItem {
        id: i32,
        name: String,
        slug: String,
        days: BTreeMap<i32, serde_json::Map<String, serde_json::Value>>,
    }

    let mut cities_map: BTreeMap<i32, CityItem> = BTreeMap::new();

    for row in rows {
        let city_id: i32 = row.try_get("", "city_id").unwrap_or(0);
        let city_name: String = row.try_get("", "city_name").unwrap_or_default();
        let city_slug: String = row.try_get("", "city_slug").unwrap_or_default();

        let entry = cities_map.entry(city_id).or_insert_with(|| CityItem {
            id: city_id,
            name: city_name,
            slug: city_slug,
            days: BTreeMap::new(),
        });

        if let Ok(Some(d)) = row.try_get::<Option<i32>>("", "day_num") {
            let menu_id: Option<i32> = row.try_get("", "menu_id").ok();
            let meal_type: Option<String> = row.try_get("", "meal_type").ok();
            let is_approved: Option<bool> = row.try_get("", "is_approved").ok();
            let source: Option<String> = row.try_get("", "source").ok();
            let has_bot_commentary: Option<bool> = row.try_get("", "has_bot_commentary").ok();
            let dish_count: Option<i32> = row.try_get("", "dish_count").ok();

            if let Some(m_type) = meal_type {
                let day_entry = entry.days.entry(d).or_default();
                day_entry.insert(
                    m_type.to_lowercase(),
                    serde_json::json!({
                        "menu_id": menu_id,
                        "is_approved": is_approved.unwrap_or(false),
                        "source": source,
                        "has_bot_commentary": has_bot_commentary.unwrap_or(false),
                        "dish_count": dish_count.unwrap_or(0),
                    }),
                );
            }
        }
    }

    let cities_list: Vec<serde_json::Value> = cities_map
        .into_values()
        .map(|c| {
            serde_json::json!({
                "id": c.id,
                "name": c.name,
                "slug": c.slug,
                "days": c.days,
            })
        })
        .collect();

    Ok(serde_json::json!({
        "year": year,
        "month": month,
        "days_in_month": days_in_month(year, month),
        "cities": cities_list,
    }))
}
