//! Kullanıcı profili, istatistikleri ve hesap yönetim endpoint'leri.
use crate::core::error::AppError;
use crate::modules::community::comment_service::CommentService;
use crate::modules::community::dto::comment::CommentResponseDto;
use crate::modules::identity::block_service::{BlockError, BlockService};
use crate::modules::identity::dto::UserProfileDto;
use crate::modules::identity::user_service::UserService;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{get, post, put},
};
use uuid::Uuid;

use crate::core::extractors::auth::{AuthenticatedUser, OptionalUser};

pub fn router() -> Router<crate::core::config::AppState> {
    Router::new()
        .route("/me/pinned-badges", put(update_my_pinned_badges))
        .route("/:username", get(get_profile))
        .route("/:username/comments", get(get_profile_comments))
        .route(
            "/:username/stats/dashboard",
            get(get_profile_dashboard_stats),
        )
        .route("/block/:blocked_id", post(block_user).delete(unblock_user))
}

async fn update_my_pinned_badges(
    State(db): State<sea_orm::DatabaseConnection>,
    user: AuthenticatedUser,
    Json(payload): Json<crate::modules::identity::dto::UpdatePinnedBadgesDto>,
) -> Result<Json<Vec<String>>, AppError> {
    use validator::Validate;
    payload
        .validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let updated = UserService::update_pinned_badges(&db, user.id, payload.pinned_badges).await?;
    Ok(Json(updated))
}

async fn get_profile(
    State(db): State<sea_orm::DatabaseConnection>,
    user: OptionalUser,
    Path(username): Path<String>,
) -> Result<Json<UserProfileDto>, AppError> {
    use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
    use shared::entities::user_blocks;

    let mut profile = UserService::get_user_profile_by_username(&db, &username).await?;
    if let Some(auth_user) = user.0
        && auth_user.id != profile.id
    {
        let is_blocked = user_blocks::Entity::find()
            .filter(user_blocks::Column::BlockerId.eq(auth_user.id))
            .filter(user_blocks::Column::BlockedId.eq(profile.id))
            .one(&db)
            .await
            .map_err(|e| AppError::Internal(format!("Database error: {}", e)))?
            .is_some();
        let is_blocked_by = user_blocks::Entity::find()
            .filter(user_blocks::Column::BlockerId.eq(profile.id))
            .filter(user_blocks::Column::BlockedId.eq(auth_user.id))
            .one(&db)
            .await
            .map_err(|e| AppError::Internal(format!("Database error: {}", e)))?
            .is_some();
        profile.is_blocked = Some(is_blocked);
        profile.is_blocked_by = Some(is_blocked_by);
    }
    Ok(Json(profile))
}

use crate::modules::platform::dto::pagination::PaginationQuery;

async fn get_profile_comments(
    State(db): State<sea_orm::DatabaseConnection>,
    user: OptionalUser,
    Path(username): Path<String>,
    Query(query): Query<PaginationQuery>,
) -> Result<
    Json<crate::modules::platform::dto::pagination::PaginatedResponse<CommentResponseDto>>,
    AppError,
> {
    let limit = query.limit_num();
    let offset = query.offset();

    // First get the user id
    let profile = UserService::get_user_profile_by_username(&db, &username).await?;

    let current_user_id = user.0.map(|u| u.id);

    let comments =
        CommentService::get_user_comments(&db, profile.id, current_user_id, limit, offset).await?;
    Ok(Json(comments))
}

use crate::modules::moderation::dto::moderation::BlockUserDto;

async fn block_user(
    State(db): State<sea_orm::DatabaseConnection>,
    user: AuthenticatedUser,
    Path(blocked_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    match BlockService::block_user(
        &db,
        user.id,
        BlockUserDto {
            blocked_user_id: blocked_id,
        },
    )
    .await
    {
        Ok(_) | Err(BlockError::AlreadyBlocked) => Ok(Json(
            serde_json::json!({ "status": "success", "is_blocked": true }),
        )),
        Err(e) => Err(e.into()),
    }
}

async fn unblock_user(
    State(db): State<sea_orm::DatabaseConnection>,
    user: AuthenticatedUser,
    Path(blocked_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    BlockService::unblock_user(&db, user.id, blocked_id).await?;
    Ok(Json(
        serde_json::json!({ "status": "success", "is_blocked": false }),
    ))
}

async fn get_profile_dashboard_stats(
    State(db): State<sea_orm::DatabaseConnection>,
    Path(username): Path<String>,
) -> Result<Json<crate::modules::identity::dto::UserDashboardStatsDto>, AppError> {
    // Profilin varlığını kontrol et ve user_id al
    let profile = UserService::get_user_profile_by_username(&db, &username).await?;

    let stats = UserService::get_dashboard_stats(&db, profile.id).await?;
    Ok(Json(stats))
}
