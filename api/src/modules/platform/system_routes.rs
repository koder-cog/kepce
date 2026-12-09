use crate::core::error::AppError;
use crate::core::extractors::auth::AdminUser;
use crate::modules::platform::dto::system::{
    ComponentHistoryDto, SystemHealthResponseDto, SystemStatusDto, VerifyTreeResponseDto,
};
use crate::modules::platform::system_service::SystemService;
use axum::{Json, Router, extract::State, routing::get};

pub fn router() -> Router<crate::core::config::AppState> {
    Router::new()
        .route("/health", get(health_check))
        .route("/status", get(system_status))
        .route("/verify", get(verify_tree))
        .route("/status/history", get(get_status_history))
}

async fn health_check(
    State(db): State<sea_orm::DatabaseConnection>,
) -> Result<Json<SystemHealthResponseDto>, AppError> {
    let result = SystemService::get_system_health(&db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Json(result))
}

async fn system_status(
    State(db): State<sea_orm::DatabaseConnection>,
) -> Result<Json<SystemStatusDto>, AppError> {
    let result = SystemService::get_system_status(&db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Json(result))
}

/// Bütünlük doğrulaması iç altyapı ayrıntısı içerdiği için yalnız yöneticilere açıktır.
async fn verify_tree(
    State(db): State<sea_orm::DatabaseConnection>,
    _admin: AdminUser,
) -> Result<Json<VerifyTreeResponseDto>, AppError> {
    let result = SystemService::verify_chain(&db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Json(result))
}

async fn get_status_history(
    State(db): State<sea_orm::DatabaseConnection>,
) -> Result<Json<Vec<ComponentHistoryDto>>, AppError> {
    let result = SystemService::get_status_history(&db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Json(result))
}
