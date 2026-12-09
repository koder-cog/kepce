//! JWT kimlik doğrulama ve yönetici yetki extractor'ları.
//!
//! İstek başlıklarındaki `kepce_token` çerezini veya `Authorization: Bearer`
//! başlığını çözümleyerek doğrulanmış kullanıcı oturumunu (`AuthenticatedUser`)
//! ve veritabanından canlı rol/sürüm teyitli yönetici oturumunu (`AdminUser`) sağlar.

use crate::core::config::AppState;
use crate::core::error::AppError;
use crate::modules::identity::dto::UserRole;
use axum::{
    async_trait,
    extract::{FromRef, FromRequestParts},
    http::{HeaderMap, request::Parts},
};
use jsonwebtoken::{DecodingKey, Validation, decode};
use sea_orm::EntityTrait;
use serde::{Deserialize, Serialize};
use shared::entities::{
    sea_orm_active_enums::{AccountStatusEnum, UserRoleEnum},
    users,
};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub username: String,
    pub role: UserRole,
    pub exp: usize,
    pub iss: String,
    pub aud: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_version: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RefreshClaims {
    pub sub: Uuid,
    pub exp: usize,
    pub iss: String,
    pub aud: String,
    pub rem: bool,
    /// Oturum ID (jti) - user_sessions tablosundaki ID ile eşleşmeli
    pub jti: Uuid,
}

#[derive(Debug)]
pub struct AuthenticatedUser {
    pub id: Uuid,
    pub username: String,
    pub role: UserRole,
    pub token_version: Option<i32>,
}

/// İstek başlıklarındaki `kepce_token` çerezini veya `Authorization: Bearer` belirtecini çıkarır.
pub fn extract_bearer_or_cookie_token(headers: &HeaderMap) -> Option<&str> {
    if let Some(cookie_token) = headers
        .get(axum::http::header::COOKIE)
        .and_then(|h| h.to_str().ok())
        .and_then(|cookie_str| {
            cookie_str
                .split(';')
                .map(|pair| pair.trim())
                .find(|pair| pair.starts_with("kepce_token="))
                .map(|pair| &pair["kepce_token=".len()..])
        })
    {
        return Some(cookie_token);
    }

    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .filter(|s| s.starts_with("Bearer "))
        .map(|s| &s[7..])
}

#[async_trait]
impl<S> FromRequestParts<S> for AuthenticatedUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let token = extract_bearer_or_cookie_token(&parts.headers).ok_or_else(|| {
            AppError::Unauthorized("Missing or invalid authorization header or cookie".to_string())
        })?;

        let mut validation = Validation::default();
        validation.set_issuer(&["kepce"]);
        validation.set_audience(&["kepce-web"]);

        let token_data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(app_state.config.jwt_secret.as_bytes()),
            &validation,
        )
        .map_err(|_| AppError::Unauthorized("Invalid or expired token".to_string()))?;

        Ok(AuthenticatedUser {
            id: token_data.claims.sub,
            username: token_data.claims.username,
            role: token_data.claims.role,
            token_version: token_data.claims.token_version,
        })
    }
}

pub struct OptionalUser(pub Option<AuthenticatedUser>);

#[async_trait]
impl<S> FromRequestParts<S> for OptionalUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let user = AuthenticatedUser::from_request_parts(parts, state)
            .await
            .ok();
        Ok(OptionalUser(user))
    }
}

/// Yönetici yetkisi gerektiren rotalarda JWT yanında canlı DB durumunu ve sürümünü doğrular.
pub struct AdminUser(pub AuthenticatedUser);

#[async_trait]
impl<S> FromRequestParts<S> for AdminUser
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let user = AuthenticatedUser::from_request_parts(parts, state).await?;
        let app_state = AppState::from_ref(state);

        let db_user = users::Entity::find_by_id(user.id)
            .one(&app_state.db)
            .await
            .map_err(|e| AppError::Internal(format!("Yetki doğrulama hatası: {e}")))?
            .ok_or_else(|| AppError::Unauthorized("Kullanıcı hesabı bulunamadı.".to_string()))?;

        if db_user.account_status != AccountStatusEnum::Active {
            return Err(AppError::Forbidden("Hesabınız aktif değil.".to_string()));
        }

        if let Some(tv) = user.token_version
            && tv != db_user.token_version
        {
            return Err(AppError::Unauthorized(
                "Oturum geçersiz kılınmış.".to_string(),
            ));
        }

        if db_user.role != UserRoleEnum::Admin {
            return Err(AppError::Forbidden(
                "Bu işlem yalnızca yöneticilere açıktır.".to_string(),
            ));
        }

        Ok(AdminUser(user))
    }
}
