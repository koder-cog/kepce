//! Menü gönderim kuyruğu, onay/red durumu ve dosya önizleme uç noktaları.

use super::error::ModerationError;
use super::submission_files::{
    content_disposition_for, ingest_base_dir, list_submission_files, quarantine_base_dir,
    reject_submission_files, release_submission_files, resolve_preview_file,
};
use crate::core::error::AppError;
use crate::core::extractors::auth::AdminUser;
use crate::core::extractors::validated::ValidatedJson;
use crate::modules::moderation::dto::moderation::{SubmissionItemDto, UpdateSubmissionStatusDto};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::Response,
    routing::{get, post},
};
use sea_orm::*;
use shared::entities::{menu_submissions, sea_orm_active_enums::AccountStatusEnum, users};
use std::collections::HashMap;
use uuid::Uuid;

pub fn router() -> Router<crate::core::config::AppState> {
    Router::new()
        .route("/submissions", get(get_submissions_handler))
        .route(
            "/submissions/:submission_id/status",
            post(update_submission_status_handler),
        )
        .route(
            "/submissions/:submission_id/unblock",
            post(unblock_submission_handler),
        )
        .route(
            "/submissions/:submission_id/file",
            get(get_submission_file_handler),
        )
        .route(
            "/submissions/:submission_id/draft",
            get(get_submission_draft_handler),
        )
}

#[derive(Debug, serde::Deserialize, Default)]
pub struct UnblockSubmissionDto {
    #[serde(default)]
    pub clear_hash: bool,
}

#[derive(Debug, serde::Deserialize)]
pub struct SubmissionsQuery {
    pub status: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct SubmissionFileQuery {
    pub name: Option<String>,
}

async fn get_submissions_handler(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Query(params): Query<SubmissionsQuery>,
) -> Result<Json<Vec<SubmissionItemDto>>, AppError> {
    let items = get_submissions(&db, params.status.as_deref()).await?;
    Ok(Json(items))
}

async fn update_submission_status_handler(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(submission_id): Path<i32>,
    ValidatedJson(dto): ValidatedJson<UpdateSubmissionStatusDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let updated =
        update_submission_status(&db, submission_id, &dto.status, dto.reject_kind.as_deref())
            .await?;
    Ok(Json(serde_json::json!({
        "success": true,
        "id": updated.id,
        "status": updated.status
    })))
}

async fn get_submission_draft_handler(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(submission_id): Path<i32>,
) -> Result<Json<serde_json::Value>, AppError> {
    let sub = menu_submissions::Entity::find_by_id(submission_id)
        .one(&db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::SubmissionNotFound)?;
    Ok(Json(serde_json::json!({
        "id": sub.id,
        "city_slug": sub.city_slug,
        "year": sub.year,
        "month": sub.month,
        "doc_type": sub.doc_type,
        "status": sub.status,
        "diagnostics": sub.diagnostics,
        "draft_payload": sub.draft_payload,
    })))
}

async fn unblock_submission_handler(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(submission_id): Path<i32>,
    body: Option<Json<UnblockSubmissionDto>>,
) -> Result<Json<serde_json::Value>, AppError> {
    let clear_hash = body.map(|b| b.0.clear_hash).unwrap_or(false);
    let updated = unblock_submission(&db, submission_id, clear_hash).await?;
    Ok(Json(serde_json::json!({
        "success": true,
        "id": updated.id,
        "status": updated.status
    })))
}

async fn get_submission_file_handler(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(submission_id): Path<i32>,
    Query(query): Query<SubmissionFileQuery>,
) -> Result<Response, AppError> {
    let sub = menu_submissions::Entity::find_by_id(submission_id)
        .one(&db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::SubmissionNotFound)?;

    let (file_path, mime) = resolve_preview_file(
        &sub,
        query.name.as_deref(),
        &quarantine_base_dir(),
        &ingest_base_dir(),
    )?;

    let bytes = tokio::fs::read(&file_path)
        .await
        .map_err(|e| AppError::Internal(format!("Dosya okunamadı: {e}")))?;

    let filename = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("submission");
    let (disp_name, disp_val) = content_disposition_for(mime, filename);

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(disp_name, disp_val)
        .header(header::CACHE_CONTROL, "private, no-store")
        .body(Body::from(bytes))
        .map_err(|e| AppError::Internal(format!("Yanıt oluşturulamadı: {e}")))
}

pub async fn get_submissions(
    db: &DatabaseConnection,
    status_filter: Option<&str>,
) -> Result<Vec<SubmissionItemDto>, ModerationError> {
    let mut query =
        menu_submissions::Entity::find().order_by_desc(menu_submissions::Column::CreatedAt);

    if let Some(s) = status_filter
        && !s.trim().is_empty()
    {
        if s == "pending" {
            query = query.filter(menu_submissions::Column::Status.is_in([
                "pending",
                "needs_review",
                "queued",
                "queued_retry",
                "processing",
            ]));
        } else {
            query = query.filter(menu_submissions::Column::Status.eq(s));
        }
    }

    let submissions = query
        .all(db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    let user_ids: Vec<Uuid> = submissions.iter().filter_map(|s| s.user_id).collect();
    let user_map: HashMap<Uuid, users::Model> = if user_ids.is_empty() {
        HashMap::new()
    } else {
        users::Entity::find()
            .filter(users::Column::Id.is_in(user_ids))
            .all(db)
            .await
            .map_err(ModerationError::DatabaseError)?
            .into_iter()
            .map(|u| (u.id, u))
            .collect()
    };

    let q_base = quarantine_base_dir();
    let i_base = ingest_base_dir();

    let result = submissions
        .into_iter()
        .map(|sub| {
            let files = list_submission_files(&sub, &q_base, &i_base);
            let user_info = sub.user_id.and_then(|uid| user_map.get(&uid));
            SubmissionItemDto {
                id: sub.id,
                user_id: sub.user_id,
                username: user_info.map(|u| u.nickname.clone()),
                user_is_banned: user_info.map(|u| u.account_status == AccountStatusEnum::Banned),
                city_slug: sub.city_slug,
                year: sub.year,
                month: sub.month,
                notes: sub.notes,
                files,
                status: sub.status,
                doc_type: sub.doc_type,
                has_draft: sub.draft_payload.is_some(),
                diagnostics: sub.diagnostics,
                reject_kind: sub.reject_kind,
                file_sha256: sub.file_sha256,
                attempt_count: sub.attempt_count,
                created_at: sub.created_at.map(|dt| dt.into()),
            }
        })
        .collect();

    Ok(result)
}

pub async fn update_submission_status(
    db: &DatabaseConnection,
    submission_id: i32,
    new_status: &str,
    reject_kind: Option<&str>,
) -> Result<menu_submissions::Model, ModerationError> {
    let valid_statuses = [
        "queued",
        "processing",
        "pending",
        "needs_review",
        "queued_retry",
        "approved",
        "rejected",
    ];
    if !valid_statuses.contains(&new_status) {
        return Err(ModerationError::InvalidSubmissionStatus(
            new_status.to_string(),
        ));
    }

    let sub = menu_submissions::Entity::find_by_id(submission_id)
        .one(db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::SubmissionNotFound)?;

    let was_not_approved = sub.status != "approved";
    let was_not_rejected = sub.status != "rejected";

    let mut active: menu_submissions::ActiveModel = sub.clone().into();
    active.status = Set(new_status.to_string());
    active.updated_at = Set(Some(chrono::Utc::now().into()));

    if new_status == "approved" && was_not_approved {
        if let Some(ref draft_val) = sub.draft_payload {
            let payload: shared::domain::ingest::models::ParsedDocumentPayload =
                serde_json::from_value(draft_val.clone()).map_err(|e| {
                    ModerationError::InvalidSubmissionStatus(format!("Taslak JSON bozuk: {e}"))
                })?;
            let scope_month =
                shared::domain::ingest::publisher::infer_dominant_scope_month(&payload)
                    .or(Some((sub.year, sub.month as u32)));
            let report = shared::domain::ingest::publisher::publish_payload(
                db,
                &sub.city_slug,
                "kepce-admin",
                payload,
                scope_month,
                shared::domain::ingest::models::ApproveTarget::Auto,
                &format!("submission_{}", sub.id),
            )
            .await
            .map_err(|e| {
                ModerationError::InvalidSubmissionStatus(format!("Yayına alma başarısız: {e:#}"))
            })?;
            if report.pricing_written
                && let Err(e) =
                    crate::modules::menus::pricing_service::load_pricing_from_db(db).await
            {
                tracing::warn!("Fiyat önbelleği yenilenemedi: {e:#}");
            }
            active.diagnostics = Set(Some(report.summary));
        } else {
            release_submission_files(&sub).await?;
        }
        active.reject_kind = Set(None);
    } else if new_status == "rejected" && was_not_rejected {
        let kind = match reject_kind.unwrap_or("operator_invalid").trim() {
            "operator_spam" => "operator_spam",
            "system_error" => "system_error",
            _ => "operator_invalid",
        };
        if sub.draft_payload.is_none() {
            reject_submission_files(&sub).await?;
        }
        active.reject_kind = Set(Some(kind.to_string()));
    }

    let updated = active
        .update(db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    if new_status == "approved"
        && was_not_approved
        && let Some(user_id) = sub.user_id
        && let Ok(Some(user)) = users::Entity::find_by_id(user_id).one(db).await
    {
        let mut user_active: users::ActiveModel = user.clone().into();
        user_active.karma_score = Set(user.karma_score + 25);
        let _ = user_active.update(db).await;
    }

    Ok(updated)
}

/// Reddedilmiş veya kara listeye alınmış gönderimin engelini kaldırır ve kuyruğa alır.
pub async fn unblock_submission(
    db: &DatabaseConnection,
    submission_id: i32,
    clear_hash: bool,
) -> Result<menu_submissions::Model, ModerationError> {
    let sub = menu_submissions::Entity::find_by_id(submission_id)
        .one(db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::SubmissionNotFound)?;

    let mut active: menu_submissions::ActiveModel = sub.into();
    active.status = Set("queued".to_string());
    active.reject_kind = Set(None);
    active.attempt_count = Set(0);
    active.draft_payload = Set(None);
    active.diagnostics = Set(None);
    active.retry_after = Set(None);
    if clear_hash {
        active.file_sha256 = Set(None);
    }
    active.updated_at = Set(Some(chrono::Utc::now().into()));

    active
        .update(db)
        .await
        .map_err(ModerationError::DatabaseError)
}

#[cfg(test)]
mod tests {
    use super::super::submission_files::{
        reject_submission_files_inner, release_submission_files_inner, resolve_preview_file,
    };
    use super::*;

    fn make_sub(storage_ref: Option<String>) -> menu_submissions::Model {
        menu_submissions::Model {
            id: 42,
            user_id: None,
            city_slug: "istanbul".to_string(),
            year: 2026,
            month: 3,
            status: "queued".to_string(),
            doc_type: "unknown".to_string(),
            reject_kind: None,
            draft_payload: None,
            diagnostics: None,
            file_sha256: None,
            attempt_count: 0,
            retry_after: None,
            notes: None,
            storage_ref,
            created_at: None,
            updated_at: None,
        }
    }

    #[tokio::test]
    async fn test_reject_and_release_submission_files_lifecycle() {
        let base_temp =
            std::env::temp_dir().join(format!("kepce_test_lifecycle_{}", Uuid::new_v4()));
        let quarantine = base_temp.join("quarantine");
        let ingest = base_temp.join("ingest");
        let ref_id = "lifecycle_uuid_101";
        let sub = make_sub(Some(ref_id.to_string()));

        let source_folder = quarantine.join("istanbul").join("2026").join(ref_id);
        tokio::fs::create_dir_all(&source_folder).await.unwrap();
        tokio::fs::write(source_folder.join("march_menu.pdf"), b"pdf-bytes")
            .await
            .unwrap();

        let (preview_path, mime) = resolve_preview_file(
            &sub,
            Some("march_menu.pdf"),
            quarantine.to_str().unwrap(),
            ingest.to_str().unwrap(),
        )
        .unwrap();
        assert_eq!(mime, "application/pdf");
        assert!(preview_path.ends_with("march_menu.pdf"));

        reject_submission_files_inner(&sub, quarantine.to_str().unwrap(), ingest.to_str().unwrap())
            .await
            .unwrap();
        let rejected = ingest
            .join("reddedilen")
            .join("istanbul")
            .join(ref_id)
            .join("march_menu.pdf");
        assert!(rejected.exists());
        assert!(!source_folder.exists());

        release_submission_files_inner(
            &sub,
            quarantine.to_str().unwrap(),
            ingest.to_str().unwrap(),
        )
        .await
        .unwrap();
        let approved = ingest
            .join("anonim")
            .join("bekleyen")
            .join("istanbul")
            .join("march_menu.pdf");
        assert!(approved.exists());

        let _ = tokio::fs::remove_dir_all(&base_temp).await;
    }

    #[tokio::test]
    async fn test_submission_path_traversal_blocked() {
        let base_temp =
            std::env::temp_dir().join(format!("kepce_test_traversal_{}", Uuid::new_v4()));
        let q = base_temp.join("quarantine");
        let i = base_temp.join("ingest");

        let sub_bad_ref = make_sub(Some("../../etc".to_string()));
        assert!(
            resolve_preview_file(&sub_bad_ref, None, q.to_str().unwrap(), i.to_str().unwrap())
                .is_err()
        );
        assert!(
            release_submission_files_inner(&sub_bad_ref, q.to_str().unwrap(), i.to_str().unwrap())
                .await
                .is_err()
        );

        let sub_ok = make_sub(Some("valid_ref".to_string()));
        let folder = q.join("istanbul").join("2026").join("valid_ref");
        tokio::fs::create_dir_all(&folder).await.unwrap();
        tokio::fs::write(folder.join("menu.png"), b"png")
            .await
            .unwrap();

        assert!(
            resolve_preview_file(
                &sub_ok,
                Some("../secret.txt"),
                q.to_str().unwrap(),
                i.to_str().unwrap()
            )
            .is_err()
        );

        let _ = tokio::fs::remove_dir_all(&base_temp).await;
    }
}
