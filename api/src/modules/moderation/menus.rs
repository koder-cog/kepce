//! Menü moderasyonu, öğe düzenleme, toplu onay ve il kapsama rotaları.

use super::error::ModerationError;
use super::menu_ops::{
    build_kitchen_coverage, create_menu as create_menu_op, meal_type_str, menu_status_str,
    refresh_hash_chain, update_menu_items as update_menu_items_op,
};
use crate::core::error::AppError;
use crate::core::extractors::auth::AdminUser;
use crate::core::extractors::validated::ValidatedJson;
use crate::modules::community::notification_service::NotificationService;
use crate::modules::moderation::dto::moderation::{
    BulkUpdateMenuStatusDto, BulkUpdateMenuStatusResponseDto, CreateMenuDto, GetMenusQuery,
    MenuDishItemDto, MenuModerationCityDto, MenuModerationResponseDto, UpdateMenuCommentaryDto,
    UpdateMenuItemsDto,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{get, post, put},
};
use chrono::NaiveDate;
use sea_orm::*;
use shared::entities::{
    cities, dish_aliases, dishes, menu_dishes, menus, prelude::*,
    sea_orm_active_enums::MenuStatusEnum,
};
use std::collections::HashMap;

pub fn router() -> Router<crate::core::config::AppState> {
    Router::new()
        .route("/pending", get(get_pending_menus))
        .route("/menus", get(get_menus).post(create_menu))
        .route("/menus/bulk-status", post(bulk_update_menu_status))
        .route("/:menu_id/approve", post(approve_menu))
        .route("/:menu_id/reject", post(reject_menu))
        .route("/menus/:menu_id/commentary", put(update_menu_commentary))
        .route(
            "/:menu_id/items",
            get(get_menu_items).put(update_menu_items),
        )
        .route("/kitchen/coverage", get(get_kitchen_coverage))
}

fn to_response_dto(m: menus::Model, city_opt: Option<cities::Model>) -> MenuModerationResponseDto {
    MenuModerationResponseDto {
        id: m.id,
        date: m.serve_date.to_string(),
        meal_type: meal_type_str(&m.meal_type).to_string(),
        status: menu_status_str(&m.status).to_string(),
        source_type: m.source_type,
        notice: m.notice,
        bot_commentary: m.bot_commentary,
        city: city_opt.map(|c| MenuModerationCityDto { name: c.name }),
    }
}

async fn notify_submitter(
    db: &DatabaseConnection,
    submitter_id: Option<uuid::Uuid>,
    menu_id: i32,
    approved: bool,
) {
    let Some(sub_id) = submitter_id else {
        return;
    };
    if approved {
        let action_url = format!("/menu/{menu_id}");
        let _ = NotificationService::send_notification(
            db,
            sub_id,
            "moderation",
            "Menü Gönderin Onaylandı",
            "Gönderdiğin menü moderatörler tarafından incelendi ve yayına alındı.",
            Some("Menüyü Gör"),
            Some(&action_url),
        )
        .await;
    } else {
        let _ = NotificationService::send_notification(
            db,
            sub_id,
            "moderation",
            "Menü Gönderin Reddedildi",
            "Gönderdiğin menü inceleme sonucunda uygun bulunmadı.",
            None,
            None,
        )
        .await;
    }
}

async fn get_pending_menus(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
) -> Result<Json<Vec<MenuModerationResponseDto>>, AppError> {
    let menus_with_cities = Menus::find()
        .filter(menus::Column::Status.eq(MenuStatusEnum::Pending))
        .find_also_related(cities::Entity)
        .all(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    Ok(Json(
        menus_with_cities
            .into_iter()
            .map(|(m, c)| to_response_dto(m, c))
            .collect(),
    ))
}

async fn get_menus(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Query(query): Query<GetMenusQuery>,
) -> Result<Json<Vec<MenuModerationResponseDto>>, AppError> {
    let mut condition = Condition::all();

    if let Some(status) = &query.status
        && !status.is_empty()
    {
        let status_enum = match status.as_str() {
            "pending" => MenuStatusEnum::Pending,
            "approved" => MenuStatusEnum::Approved,
            "rejected" => MenuStatusEnum::Rejected,
            _ => return Err(AppError::BadRequest("Invalid status".to_string())),
        };
        condition = condition.add(menus::Column::Status.eq(status_enum));
    }

    if let Some(month) = &query.month
        && !month.is_empty()
    {
        if month.len() == 7 {
            let parts: Vec<&str> = month.split('-').collect();
            if parts.len() == 2
                && let (Ok(y), Ok(m)) = (parts[0].parse::<i32>(), parts[1].parse::<u32>())
            {
                let (next_y, next_m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
                if let (Some(start), Some(end)) = (
                    NaiveDate::from_ymd_opt(y, m, 1),
                    NaiveDate::from_ymd_opt(next_y, next_m, 1),
                ) {
                    condition = condition
                        .add(menus::Column::ServeDate.gte(start))
                        .add(menus::Column::ServeDate.lt(end));
                }
            }
        } else if month.len() == 4
            && let Ok(y) = month.parse::<i32>()
            && let (Some(start), Some(end)) = (
                NaiveDate::from_ymd_opt(y, 1, 1),
                NaiveDate::from_ymd_opt(y + 1, 1, 1),
            )
        {
            condition = condition
                .add(menus::Column::ServeDate.gte(start))
                .add(menus::Column::ServeDate.lt(end));
        }
    }

    let mut select = Menus::find().filter(condition);

    if let Some(city_slug) = &query.city_slug
        && !city_slug.is_empty()
    {
        let city = cities::Entity::find()
            .filter(cities::Column::Slug.eq(city_slug))
            .one(&db)
            .await
            .map_err(ModerationError::DatabaseError)?;
        if let Some(c) = city {
            select = select.filter(menus::Column::CityId.eq(c.id));
        } else {
            return Ok(Json(Vec::new()));
        }
    }

    let menus_with_cities = select
        .find_also_related(cities::Entity)
        .order_by_desc(menus::Column::ServeDate)
        .all(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    Ok(Json(
        menus_with_cities
            .into_iter()
            .map(|(m, c)| to_response_dto(m, c))
            .collect(),
    ))
}

async fn create_menu(
    State(db): State<DatabaseConnection>,
    AdminUser(user): AdminUser,
    ValidatedJson(dto): ValidatedJson<CreateMenuDto>,
) -> Result<Json<MenuModerationResponseDto>, AppError> {
    let menu = create_menu_op(&db, dto, user.id).await?;
    refresh_hash_chain(&db, menu.city_id, &menu.meal_type, menu.serve_date).await?;

    let city = cities::Entity::find_by_id(menu.city_id)
        .one(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    Ok(Json(to_response_dto(menu, city)))
}

async fn approve_menu(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(menu_id): Path<i32>,
) -> Result<Json<()>, AppError> {
    let original = Menus::find_by_id(menu_id)
        .one(&db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::MenuNotFound)?;

    let city_id = original.city_id;
    let meal_type = original.meal_type.clone();
    let serve_date = original.serve_date;
    let submitter_id = original.submitted_by;

    let mut menu: menus::ActiveModel = original.into();
    menu.status = Set(MenuStatusEnum::Approved);
    menu.update(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    refresh_hash_chain(&db, city_id, &meal_type, serve_date).await?;
    notify_submitter(&db, submitter_id, menu_id, true).await;

    Ok(Json(()))
}

async fn reject_menu(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(menu_id): Path<i32>,
) -> Result<Json<()>, AppError> {
    let original = Menus::find_by_id(menu_id)
        .one(&db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::MenuNotFound)?;

    let submitter_id = original.submitted_by;
    let mut menu: menus::ActiveModel = original.into();
    menu.status = Set(MenuStatusEnum::Rejected);
    menu.update(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    notify_submitter(&db, submitter_id, menu_id, false).await;
    Ok(Json(()))
}

async fn bulk_update_menu_status(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    ValidatedJson(payload): ValidatedJson<BulkUpdateMenuStatusDto>,
) -> Result<Json<BulkUpdateMenuStatusResponseDto>, AppError> {
    let target_status = match payload.status.to_lowercase().as_str() {
        "approved" => MenuStatusEnum::Approved,
        "rejected" => MenuStatusEnum::Rejected,
        _ => {
            return Err(AppError::BadRequest(
                "Geçersiz menü durumu (yalnızca 'approved' veya 'rejected')".to_string(),
            ));
        }
    };

    let target_menus = Menus::find()
        .filter(menus::Column::Id.is_in(payload.menu_ids.clone()))
        .all(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    let mut updated_count = 0;
    let mut earliest_by_chain: HashMap<
        (i32, String),
        (
            shared::entities::sea_orm_active_enums::MealTypeEnum,
            NaiveDate,
        ),
    > = HashMap::new();

    for original in target_menus {
        let menu_id = original.id;
        let city_id = original.city_id;
        let meal_type = original.meal_type.clone();
        let serve_date = original.serve_date;
        let submitter_id = original.submitted_by;

        let mut active: menus::ActiveModel = original.into();
        active.status = Set(target_status.clone());
        active
            .update(&db)
            .await
            .map_err(ModerationError::DatabaseError)?;
        updated_count += 1;

        if target_status == MenuStatusEnum::Approved {
            let key = (city_id, meal_type_str(&meal_type).to_string());
            earliest_by_chain
                .entry(key)
                .and_modify(|(_, min_d)| {
                    if serve_date < *min_d {
                        *min_d = serve_date;
                    }
                })
                .or_insert((meal_type, serve_date));
            notify_submitter(&db, submitter_id, menu_id, true).await;
        } else {
            notify_submitter(&db, submitter_id, menu_id, false).await;
        }
    }

    for ((city_id, _), (meal_type, min_date)) in earliest_by_chain {
        refresh_hash_chain(&db, city_id, &meal_type, min_date).await?;
    }

    Ok(Json(BulkUpdateMenuStatusResponseDto { updated_count }))
}

async fn update_menu_commentary(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(menu_id): Path<i32>,
    ValidatedJson(payload): ValidatedJson<UpdateMenuCommentaryDto>,
) -> Result<Json<()>, AppError> {
    let mut menu: menus::ActiveModel = Menus::find_by_id(menu_id)
        .one(&db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::MenuNotFound)?
        .into();

    let sanitized =
        shared::domain::quality::content_guard::ContentGuard::sanitize_html(&payload.content);
    menu.bot_commentary = Set(Some(sanitized));
    menu.update(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    Ok(Json(()))
}

async fn update_menu_items(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(menu_id): Path<i32>,
    ValidatedJson(payload): ValidatedJson<UpdateMenuItemsDto>,
) -> Result<Json<()>, AppError> {
    update_menu_items_op(&db, menu_id, payload).await?;

    if let Some(m) = Menus::find_by_id(menu_id)
        .one(&db)
        .await
        .map_err(ModerationError::DatabaseError)?
        && m.status == MenuStatusEnum::Approved
    {
        refresh_hash_chain(&db, m.city_id, &m.meal_type, m.serve_date).await?;
    }

    Ok(Json(()))
}

async fn get_menu_items(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(menu_id): Path<i32>,
) -> Result<Json<Vec<MenuDishItemDto>>, AppError> {
    let menu_dishes = menu_dishes::Entity::find()
        .filter(menu_dishes::Column::MenuId.eq(menu_id))
        .order_by_asc(menu_dishes::Column::OrderIndex)
        .order_by_asc(menu_dishes::Column::IsAlternative)
        .find_also_related(dish_aliases::Entity)
        .all(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    let dish_ids: Vec<i32> = menu_dishes
        .iter()
        .filter_map(|(_, a)| a.as_ref().and_then(|al| al.dish_id))
        .collect();

    let dishes_map: HashMap<i32, dishes::Model> = if dish_ids.is_empty() {
        HashMap::new()
    } else {
        dishes::Entity::find()
            .filter(dishes::Column::Id.is_in(dish_ids))
            .all(&db)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|d| (d.id, d))
            .collect()
    };

    let result = menu_dishes
        .into_iter()
        .filter_map(|(md, alias_opt)| {
            let d_id = alias_opt?.dish_id?;
            let dish = dishes_map.get(&d_id)?;
            Some(MenuDishItemDto {
                id: dish.id,
                name: dish.name.clone(),
                order_index: md.order_index,
                is_alternative: md.is_alternative,
                package_name: md.package_name,
                category: dish.category.clone(),
            })
        })
        .collect();

    Ok(Json(result))
}

#[derive(serde::Deserialize)]
pub struct KitchenCoverageQuery {
    pub year: Option<i32>,
    pub month: Option<i32>,
}

async fn get_kitchen_coverage(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Query(query): Query<KitchenCoverageQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let today = crate::core::utils::time::istanbul_today();
    let year = query.year.unwrap_or_else(|| chrono::Datelike::year(&today));
    let month = query
        .month
        .unwrap_or_else(|| chrono::Datelike::month(&today) as i32);

    let payload = build_kitchen_coverage(&db, year, month).await?;
    Ok(Json(payload))
}
