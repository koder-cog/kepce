//! Etiketler, sistem olayları ve veritabanı yönetim konsolu yönlendiricisi.

use super::error::ModerationError;
use crate::core::error::AppError;
use crate::core::extractors::auth::AdminUser;
use crate::core::extractors::validated::ValidatedJson;
use crate::modules::moderation::dto::moderation::{
    CreateIncidentDto, CreateTagDto, IncidentAdminDto, TagResponseDto, UpdateIncidentDto,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{get, put},
};
use sea_orm::*;
use shared::entities::{prelude::*, system_incidents, tags};

pub fn router() -> Router<crate::core::config::AppState> {
    Router::new()
        .route("/tags", get(get_tags).post(create_tag))
        .route("/tags/:tag_id", put(update_tag).delete(delete_tag))
        .route("/incidents", get(get_incidents).post(create_incident))
        .route(
            "/incidents/:incident_id",
            put(update_incident).delete(delete_incident),
        )
        .nest("/database", super::db_admin::router())
}

async fn get_tags(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
) -> Result<Json<Vec<TagResponseDto>>, AppError> {
    let tags_list = Tags::find()
        .order_by_asc(tags::Column::SortOrder)
        .order_by_asc(tags::Column::Id)
        .all(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    Ok(Json(
        tags_list
            .into_iter()
            .map(|t| TagResponseDto {
                id: t.id,
                name: t.name,
                category: t.category,
                sort_order: t.sort_order,
            })
            .collect(),
    ))
}

async fn create_tag(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    ValidatedJson(payload): ValidatedJson<CreateTagDto>,
) -> Result<Json<()>, AppError> {
    let tag = tags::ActiveModel {
        name: Set(payload.name),
        category: Set(payload.category),
        sort_order: Set(payload.sort_order),
        ..Default::default()
    };
    tag.insert(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    Ok(Json(()))
}

async fn update_tag(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(tag_id): Path<i32>,
    ValidatedJson(payload): ValidatedJson<CreateTagDto>,
) -> Result<Json<()>, AppError> {
    let mut tag: tags::ActiveModel = Tags::find_by_id(tag_id)
        .one(&db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or_else(|| AppError::NotFound("Etiket bulunamadı.".to_string()))?
        .into();

    tag.name = Set(payload.name);
    tag.category = Set(payload.category);
    tag.sort_order = Set(payload.sort_order);
    tag.update(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    Ok(Json(()))
}

async fn delete_tag(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(tag_id): Path<i32>,
) -> Result<Json<()>, AppError> {
    Tags::delete_by_id(tag_id)
        .exec(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    Ok(Json(()))
}

async fn get_incidents(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
) -> Result<Json<Vec<IncidentAdminDto>>, AppError> {
    let incidents = system_incidents::Entity::find()
        .order_by_desc(system_incidents::Column::CreatedAt)
        .all(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    Ok(Json(
        incidents
            .into_iter()
            .map(|i| IncidentAdminDto {
                id: i.id,
                component: i.component,
                title: i.title,
                message: i.message,
                status: i.status,
                impact: i.impact,
                created_at: i.created_at.map(|d| d.to_rfc3339()),
                resolved_at: i.resolved_at.map(|d| d.to_rfc3339()),
            })
            .collect(),
    ))
}

async fn create_incident(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    ValidatedJson(payload): ValidatedJson<CreateIncidentDto>,
) -> Result<Json<i32>, AppError> {
    let new_incident = system_incidents::ActiveModel {
        component: Set(payload.component),
        title: Set(payload.title),
        message: Set(payload.message),
        status: Set("investigating".to_string()),
        impact: Set(payload.impact),
        created_at: Set(Some(chrono::Utc::now().into())),
        ..Default::default()
    };

    let result = new_incident
        .insert(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    Ok(Json(result.id))
}

async fn update_incident(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(incident_id): Path<i32>,
    ValidatedJson(payload): ValidatedJson<UpdateIncidentDto>,
) -> Result<Json<()>, AppError> {
    let mut incident: system_incidents::ActiveModel =
        system_incidents::Entity::find_by_id(incident_id)
            .one(&db)
            .await
            .map_err(ModerationError::DatabaseError)?
            .ok_or(ModerationError::IncidentNotFound)?
            .into();

    incident.status = Set(payload.status.clone());
    if payload.status == "resolved" {
        incident.resolved_at = Set(Some(chrono::Utc::now().into()));
    } else {
        incident.resolved_at = Set(None);
    }

    incident
        .update(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    Ok(Json(()))
}

async fn delete_incident(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(incident_id): Path<i32>,
) -> Result<Json<()>, AppError> {
    let incident = system_incidents::Entity::find_by_id(incident_id)
        .one(&db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::IncidentNotFound)?;

    incident
        .delete(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    Ok(Json(()))
}
