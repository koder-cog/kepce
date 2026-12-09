use crate::core::error::AppError;
use crate::core::extractors::auth::AdminUser;
use crate::core::extractors::validated::ValidatedJson;
use crate::{
    core::config::AppState,
    modules::moderation::admin_service,
    modules::moderation::dto::admin::{
        CreateDishDto, DetachDishDto, MergeDishesDto, SplitDishDto, UpdateDishDto,
    },
};
use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{delete, get, post, put},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/dishes/stats", get(get_dish_stats))
        .route("/dishes", post(create_dish))
        .route("/dishes/:id", put(update_dish))
        .route("/dishes/:id", delete(delete_dish))
        .route("/dishes/merge", post(merge_dishes))
        .route("/dishes/split", post(split_dish))
        .route("/dishes/detach", post(detach_dish))
}

fn map_admin_err(err: anyhow::Error) -> AppError {
    let msg = err.to_string();
    if msg.contains("bulunamadı") {
        AppError::NotFound(msg)
    } else if msg.contains("bölünemedi") || msg.contains("oluşturulamadı") {
        AppError::BadRequest(msg)
    } else if msg.contains("duplicate key") || msg.contains("unique constraint") {
        AppError::Conflict("Bu yemek zaten kayıtlı.".to_string())
    } else {
        tracing::error!("Admin servis hatası: {}", msg);
        AppError::Internal("İşlem sırasında hata oluştu.".to_string())
    }
}

#[derive(serde::Deserialize)]
pub struct DishStatsQuery {
    pub search: Option<String>,
}

async fn get_dish_stats(
    State(state): State<AppState>,
    _admin: AdminUser,
    axum::extract::Query(query): axum::extract::Query<DishStatsQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let dtos = admin_service::get_dish_stats(&state.db, query.search)
        .await
        .map_err(map_admin_err)?;

    Ok(Json(serde_json::json!(dtos)))
}

async fn create_dish(
    State(state): State<AppState>,
    _admin: AdminUser,
    ValidatedJson(payload): ValidatedJson<CreateDishDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let dish = admin_service::create_dish(&state.db, payload)
        .await
        .map_err(map_admin_err)?;
    Ok(Json(serde_json::json!({
        "success": true,
        "dish": {
            "id": dish.id,
            "name": dish.name,
            "category": dish.category,
            "estimated_calories": dish.estimated_calories,
            "is_celiac": dish.is_celiac,
            "is_vegan": dish.is_vegan,
            "is_vegetarian": dish.is_vegetarian,
        }
    })))
}

async fn update_dish(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<i32>,
    ValidatedJson(payload): ValidatedJson<UpdateDishDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let dish = admin_service::update_dish(&state.db, id, payload)
        .await
        .map_err(map_admin_err)?;
    Ok(Json(serde_json::json!({
        "success": true,
        "dish": {
            "id": dish.id,
            "name": dish.name,
            "category": dish.category,
            "estimated_calories": dish.estimated_calories,
            "is_celiac": dish.is_celiac,
            "is_vegan": dish.is_vegan,
            "is_vegetarian": dish.is_vegetarian,
        }
    })))
}

async fn delete_dish(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<i32>,
) -> Result<Json<serde_json::Value>, AppError> {
    admin_service::delete_dish(&state.db, id)
        .await
        .map_err(map_admin_err)?;
    Ok(Json(serde_json::json!({ "success": true })))
}

async fn merge_dishes(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(payload): Json<MergeDishesDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    admin_service::merge_dishes(&state.db, payload)
        .await
        .map_err(map_admin_err)?;
    Ok(Json(serde_json::json!({ "success": true })))
}

async fn split_dish(
    State(state): State<AppState>,
    _admin: AdminUser,
    ValidatedJson(payload): ValidatedJson<SplitDishDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let dish = admin_service::split_dish(&state.db, payload)
        .await
        .map_err(map_admin_err)?;
    Ok(Json(serde_json::json!({
        "success": true,
        "dish": {
            "id": dish.id,
            "name": dish.name,
            "category": dish.category,
            "estimated_calories": dish.estimated_calories,
            "is_celiac": dish.is_celiac,
            "is_vegan": dish.is_vegan,
            "is_vegetarian": dish.is_vegetarian,
        }
    })))
}

async fn detach_dish(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(payload): Json<DetachDishDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    admin_service::detach_dish(&state.db, payload)
        .await
        .map_err(map_admin_err)?;
    Ok(Json(serde_json::json!({ "success": true })))
}
