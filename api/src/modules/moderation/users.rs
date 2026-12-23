//! Kullanıcı moderasyonu: listeleme, durum/rol güncelleme, ban ve uyarı uç noktaları.

use super::error::ModerationError;
use crate::core::error::AppError;
use crate::core::extractors::auth::AdminUser;
use crate::core::extractors::validated::ValidatedJson;
use crate::modules::community::notification_service::NotificationService;
use crate::modules::moderation::dto::moderation::{
    UpdateUserDto, UserModerationResponseDto, WarnUserDto,
};
use crate::modules::platform::dto::pagination::PaginatedResponse;
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{get, post, put},
};
use sea_orm::*;
use shared::entities::{
    prelude::*,
    sea_orm_active_enums::{AccountStatusEnum, UserRoleEnum},
    user_sessions, user_warnings, users,
};
use uuid::Uuid;

pub fn router() -> Router<crate::core::config::AppState> {
    Router::new()
        .route("/users", get(get_users))
        .route("/users/:user_id", put(update_user))
        .route("/users/:user_id/ban", post(ban_user))
        .route("/users/:user_id/warn", post(warn_user))
}

#[derive(Debug, serde::Deserialize)]
pub struct GetUsersQuery {
    pub search: Option<String>,
    pub page: Option<u64>,
    pub limit: Option<u64>,
}

async fn get_users(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Query(query): Query<GetUsersQuery>,
) -> Result<Json<PaginatedResponse<UserModerationResponseDto>>, AppError> {
    let limit = query.limit.unwrap_or(20).clamp(1, 200);
    let page = query.page.unwrap_or(1).max(1);
    let offset = (page - 1) * limit;

    let mut select = Users::find().order_by_desc(users::Column::CreatedAt);
    if let Some(search) = &query.search {
        let term = search.trim().to_lowercase();
        if !term.is_empty() {
            let pattern = format!("%{term}%");
            select = select.filter(
                sea_orm::sea_query::Expr::expr(sea_orm::sea_query::Func::lower(
                    sea_orm::sea_query::Expr::col(users::Column::Nickname),
                ))
                .like(pattern),
            );
        }
    }

    let total_items = select
        .clone()
        .count(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    let users_list = select
        .limit(limit)
        .offset(offset)
        .all(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    let items = users_list
        .into_iter()
        .map(|u| {
            let is_admin = u.role == UserRoleEnum::Admin;
            let is_banned = u.account_status == AccountStatusEnum::Banned;
            let created_at_time = u
                .created_at
                .unwrap_or_else(|| chrono::Utc::now().into())
                .into();
            UserModerationResponseDto {
                id: u.id,
                username: u.nickname,
                role: match u.role {
                    UserRoleEnum::Admin => "admin".to_string(),
                    UserRoleEnum::User => "user".to_string(),
                    _ => "unknown".to_string(),
                },
                status: match u.account_status {
                    AccountStatusEnum::Active => "active".to_string(),
                    AccountStatusEnum::Suspended => "suspended".to_string(),
                    AccountStatusEnum::Banned => "banned".to_string(),
                },
                is_admin,
                is_verified: u.is_verified,
                is_banned,
                created_at: created_at_time,
                avatar_url: u.avatar_url,
            }
        })
        .collect();

    let total_pages = ((total_items as f64) / (limit as f64)).ceil().max(1.0) as u64;

    Ok(Json(PaginatedResponse {
        items,
        total_items,
        total_pages,
        current_page: page,
    }))
}

async fn update_user(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(user_id): Path<Uuid>,
    ValidatedJson(payload): ValidatedJson<UpdateUserDto>,
) -> Result<Json<()>, AppError> {
    update_user_op(
        &db,
        user_id,
        payload.is_verified,
        payload.is_admin,
        payload.is_banned,
    )
    .await?;
    Ok(Json(()))
}

async fn ban_user(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(user_id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    update_user_status_op(&db, user_id, "banned").await?;
    Ok(Json(()))
}

async fn warn_user(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(user_id): Path<Uuid>,
    ValidatedJson(payload): ValidatedJson<WarnUserDto>,
) -> Result<Json<()>, AppError> {
    let warning = user_warnings::ActiveModel {
        id: ActiveValue::NotSet,
        user_id: Set(user_id),
        message: Set(payload.message.clone()),
        created_at: Set(Some(chrono::Utc::now().into())),
    };

    warning
        .insert(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    let _ = NotificationService::send_notification(
        &db,
        user_id,
        "moderation",
        "Moderasyon Uyarısı",
        &payload.message,
        None,
        None,
    )
    .await;

    Ok(Json(()))
}

async fn revoke_user_sessions(
    db: &DatabaseConnection,
    user_id: Uuid,
) -> Result<(), ModerationError> {
    user_sessions::Entity::delete_many()
        .filter(user_sessions::Column::UserId.eq(user_id))
        .exec(db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    Ok(())
}

pub async fn update_user_status_op(
    db: &DatabaseConnection,
    user_id: Uuid,
    status_str: &str,
) -> Result<(), ModerationError> {
    let parsed_status = match status_str.to_lowercase().as_str() {
        "active" => AccountStatusEnum::Active,
        "suspended" => AccountStatusEnum::Suspended,
        "banned" => AccountStatusEnum::Banned,
        other => return Err(ModerationError::InvalidStatus(other.to_string())),
    };

    let mut user: users::ActiveModel = Users::find_by_id(user_id)
        .one(db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::UserNotFound)?
        .into();

    user.account_status = Set(parsed_status.clone());

    if parsed_status != AccountStatusEnum::Active {
        let current_version = user.token_version.clone().unwrap();
        user.token_version = Set(current_version + 1);
    }

    user.update(db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    if parsed_status != AccountStatusEnum::Active {
        revoke_user_sessions(db, user_id).await?;
    }

    Ok(())
}

pub async fn update_user_op(
    db: &DatabaseConnection,
    user_id: Uuid,
    is_verified: Option<bool>,
    is_admin: Option<bool>,
    is_banned: Option<bool>,
) -> Result<(), ModerationError> {
    let mut user: users::ActiveModel = Users::find_by_id(user_id)
        .one(db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::UserNotFound)?
        .into();

    if let Some(verified) = is_verified {
        user.is_verified = Set(verified);
    }

    if let Some(admin) = is_admin {
        let role = if admin {
            UserRoleEnum::Admin
        } else {
            UserRoleEnum::User
        };
        user.role = Set(role);
    }

    let mut deactivated = false;
    if let Some(banned) = is_banned {
        let status = if banned {
            AccountStatusEnum::Banned
        } else {
            AccountStatusEnum::Active
        };
        user.account_status = Set(status.clone());
        if status != AccountStatusEnum::Active {
            let current_version = user.token_version.clone().unwrap();
            user.token_version = Set(current_version + 1);
            deactivated = true;
        }
    }

    user.update(db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    if deactivated {
        revoke_user_sessions(db, user_id).await?;
    }

    Ok(())
}
