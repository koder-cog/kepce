//! PostgreSQL `menu_submissions` kuyruk erişimi ve sabit dosya yolu çözücüsü.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{Duration, TimeZone, Utc};
use sea_orm::*;
use serde_json::{Value, json};
use shared::entities::menu_submissions;

pub const STATUS_QUEUED: &str = "queued";
pub const STATUS_PROCESSING: &str = "processing";
pub const STATUS_APPROVED: &str = "approved";
pub const STATUS_NEEDS_REVIEW: &str = "needs_review";
pub const STATUS_QUEUED_RETRY: &str = "queued_retry";
pub const STATUS_REJECTED: &str = "rejected";

pub const REJECT_KIND_VISUAL_GATE: &str = "visual_gate";
pub const REJECT_KIND_OPERATOR_SPAM: &str = "operator_spam";
pub const REJECT_KIND_OPERATOR_INVALID: &str = "operator_invalid";
pub const REJECT_KIND_SYSTEM_ERROR: &str = "system_error";

pub const STALE_PROCESSING_TIMEOUT_MINS: i64 = 15;
pub const MAX_PROCESSING_ATTEMPTS: i32 = 5;

/// Sabit yükleme kök dizinini çözer (eski karantina yolunu da geriye dönük destekler).
pub fn submissions_base_dir() -> PathBuf {
    let raw = std::env::var("MENU_SUBMISSIONS_DIR")
        .or_else(|_| std::env::var("MENU_QUARANTINE_DIR"))
        .unwrap_or_else(|_| "/app/uploads/submissions".to_string());
    PathBuf::from(raw)
}

/// Gönderime ait dosyaları sabit dizinden listeler (path-traversal korumalı).
pub fn resolve_submission_files(sub: &menu_submissions::Model) -> Result<Vec<PathBuf>> {
    let Some(storage_ref) = sub.storage_ref.as_deref() else {
        return Ok(Vec::new());
    };
    if storage_ref.is_empty()
        || storage_ref.contains("..")
        || storage_ref.contains('/')
        || storage_ref.contains('\\')
        || sub.city_slug.contains("..")
        || sub.city_slug.contains('/')
    {
        anyhow::bail!("Geçersiz storage_ref veya city_slug: id={}", sub.id);
    }

    let candidates = [
        submissions_base_dir()
            .join(&sub.city_slug)
            .join(sub.year.to_string())
            .join(storage_ref),
        PathBuf::from("/app/uploads/quarantine/menus")
            .join(&sub.city_slug)
            .join(sub.year.to_string())
            .join(storage_ref),
        PathBuf::from("uploads/submissions")
            .join(&sub.city_slug)
            .join(sub.year.to_string())
            .join(storage_ref),
        PathBuf::from("uploads/quarantine/menus")
            .join(&sub.city_slug)
            .join(sub.year.to_string())
            .join(storage_ref),
    ];

    let Some(dir) = candidates.into_iter().find(|p| p.is_dir()) else {
        return Ok(Vec::new());
    };

    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .with_context(|| format!("Gönderim dizini okunamadı: {}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    Ok(files)
}

fn should_escalate_stale_processing(attempt_count: i32) -> bool {
    attempt_count >= MAX_PROCESSING_ATTEMPTS
}

async fn recover_stale_processing(
    db: &DatabaseConnection,
    now: chrono::DateTime<Utc>,
) -> Result<()> {
    let cutoff = now - Duration::minutes(STALE_PROCESSING_TIMEOUT_MINS);
    let stale_items = menu_submissions::Entity::find()
        .filter(menu_submissions::Column::Status.eq(STATUS_PROCESSING))
        .filter(menu_submissions::Column::UpdatedAt.lte(cutoff))
        .all(db)
        .await?;

    for sub in stale_items {
        let mut active: menu_submissions::ActiveModel = sub.clone().into();
        if should_escalate_stale_processing(sub.attempt_count) {
            active.status = Set(STATUS_NEEDS_REVIEW.to_string());
            active.diagnostics = Set(Some(
                "Gönderim art arda birkaç kez yarım kaldı, lütfen inceleyin.".to_string(),
            ));
        } else {
            active.status = Set(STATUS_QUEUED_RETRY.to_string());
            active.retry_after = Set(None);
            active.diagnostics = Set(Some(
                "Önceki işleme yarım kaldığı için otomatik yeniden kuyruğa alındı.".to_string(),
            ));
        }
        active.updated_at = Set(Some(now.into()));
        active.update(db).await?;
    }
    Ok(())
}

/// İşlenmeyi bekleyen bir sonraki gönderimi atomik olarak sahiplenir (`processing`).
pub async fn claim_next_submission(
    db: &DatabaseConnection,
) -> Result<Option<menu_submissions::Model>> {
    let now = Utc::now();
    recover_stale_processing(db, now).await?;
    let cond = Condition::any()
        .add(menu_submissions::Column::Status.eq(STATUS_QUEUED))
        .add(
            Condition::all()
                .add(menu_submissions::Column::Status.eq(STATUS_QUEUED_RETRY))
                .add(
                    Condition::any()
                        .add(menu_submissions::Column::RetryAfter.is_null())
                        .add(menu_submissions::Column::RetryAfter.lte(now)),
                ),
        );

    let Some(sub) = menu_submissions::Entity::find()
        .filter(cond)
        .order_by_asc(menu_submissions::Column::CreatedAt)
        .one(db)
        .await?
    else {
        return Ok(None);
    };

    let mut active: menu_submissions::ActiveModel = sub.clone().into();
    active.status = Set(STATUS_PROCESSING.to_string());
    active.attempt_count = Set(sub.attempt_count + 1);
    active.updated_at = Set(Some(now.into()));
    let claimed = active.update(db).await?;
    Ok(Some(claimed))
}

pub async fn mark_approved(
    db: &DatabaseConnection,
    sub: &menu_submissions::Model,
    doc_type: &str,
    diagnostics: &str,
) -> Result<menu_submissions::Model> {
    let mut active: menu_submissions::ActiveModel = sub.clone().into();
    active.status = Set(STATUS_APPROVED.to_string());
    active.doc_type = Set(doc_type.to_string());
    active.diagnostics = Set(Some(diagnostics.to_string()));
    active.retry_after = Set(None);
    active.updated_at = Set(Some(Utc::now().into()));
    Ok(active.update(db).await?)
}

pub async fn mark_needs_review(
    db: &DatabaseConnection,
    sub: &menu_submissions::Model,
    doc_type: &str,
    draft_payload: Option<Value>,
    diagnostics: &str,
) -> Result<menu_submissions::Model> {
    let mut active: menu_submissions::ActiveModel = sub.clone().into();
    active.status = Set(STATUS_NEEDS_REVIEW.to_string());
    active.doc_type = Set(doc_type.to_string());
    active.draft_payload = Set(draft_payload);
    active.diagnostics = Set(Some(diagnostics.to_string()));
    active.retry_after = Set(None);
    active.updated_at = Set(Some(Utc::now().into()));
    Ok(active.update(db).await?)
}

pub async fn mark_queued_retry(
    db: &DatabaseConnection,
    sub: &menu_submissions::Model,
    diagnostics: &str,
    wait_until_utc_midnight: bool,
) -> Result<menu_submissions::Model> {
    let now = Utc::now();
    let retry_at = if wait_until_utc_midnight {
        let tomorrow = (now + Duration::days(1)).date_naive();
        Utc.from_utc_datetime(&tomorrow.and_hms_opt(0, 5, 0).expect("00:05:00"))
    } else {
        now + Duration::minutes(10)
    };

    let mut active: menu_submissions::ActiveModel = sub.clone().into();
    active.status = Set(STATUS_QUEUED_RETRY.to_string());
    active.diagnostics = Set(Some(diagnostics.to_string()));
    active.retry_after = Set(Some(retry_at.into()));
    active.updated_at = Set(Some(now.into()));
    Ok(active.update(db).await?)
}

pub async fn mark_rejected(
    db: &DatabaseConnection,
    sub: &menu_submissions::Model,
    diagnostics: &str,
    reject_kind: &str,
) -> Result<menu_submissions::Model> {
    let mut active: menu_submissions::ActiveModel = sub.clone().into();
    active.status = Set(STATUS_REJECTED.to_string());
    active.reject_kind = Set(Some(reject_kind.to_string()));
    active.diagnostics = Set(Some(diagnostics.to_string()));
    active.retry_after = Set(None);
    active.updated_at = Set(Some(Utc::now().into()));
    Ok(active.update(db).await?)
}

/// Reddedilmiş veya kara listeye alınmış gönderimin engelini kaldırır ve kuyruğa alır.
pub async fn mark_unblocked(
    db: &DatabaseConnection,
    sub: &menu_submissions::Model,
) -> Result<menu_submissions::Model> {
    let mut active: menu_submissions::ActiveModel = sub.clone().into();
    active.status = Set(STATUS_QUEUED.to_string());
    active.reject_kind = Set(None);
    active.attempt_count = Set(0);
    active.draft_payload = Set(None);
    active.diagnostics = Set(None);
    active.retry_after = Set(None);
    active.updated_at = Set(Some(Utc::now().into()));
    Ok(active.update(db).await?)
}

pub async fn find_submission(
    db: &DatabaseConnection,
    id: i32,
) -> Result<Option<menu_submissions::Model>> {
    Ok(menu_submissions::Entity::find_by_id(id).one(db).await?)
}

pub async fn list_needs_review(db: &DatabaseConnection) -> Result<Vec<menu_submissions::Model>> {
    Ok(menu_submissions::Entity::find()
        .filter(menu_submissions::Column::Status.is_in([
            STATUS_NEEDS_REVIEW,
            STATUS_QUEUED_RETRY,
            "pending",
        ]))
        .order_by_asc(menu_submissions::Column::CreatedAt)
        .all(db)
        .await?)
}

/// Telegram operatör kartı için tek satır buton klavyesi üretir.
pub fn submission_inline_keyboard(id: i32) -> Value {
    json!({
        "inline_keyboard": [
            [
                { "text": "Yayına Al", "callback_data": format!("q:approve:{id}") },
                { "text": "Reddet", "callback_data": format!("q:reject_confirm:{id}") }
            ],
            [
                { "text": "Detay", "callback_data": format!("q:detail:{id}") },
                { "text": "Dosyayı Gör", "callback_data": format!("q:file:{id}") }
            ]
        ]
    })
}

pub fn format_submission_detail(sub: &menu_submissions::Model) -> String {
    let diag = sub
        .diagnostics
        .as_deref()
        .unwrap_or("Henüz teşhis kaydı yok.");
    let files = resolve_submission_files(sub)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .collect::<Vec<_>>()
        .join(", ");
    let files_label = if files.is_empty() { "-" } else { &files };
    format!(
        "Gönderim #{}\nŞehir: {}\nDönem: {}-{:02}\nTür: {}\nDurum: {}\nDeneme: {}\nDosyalar: {}\nÖzet: {}",
        sub.id,
        sub.city_slug,
        sub.year,
        sub.month,
        sub.doc_type,
        sub.status,
        sub.attempt_count,
        files_label,
        diag
    )
}

pub async fn format_queue_listing(db: &DatabaseConnection) -> String {
    let items = match list_needs_review(db).await {
        Ok(v) => v,
        Err(e) => return format!("Kuyruk okunamadı: {e}"),
    };
    if items.is_empty() {
        return "İnceleme bekleyen gönderim yok.".to_string();
    }
    let mut lines = vec![format!("İnceleme bekleyen {} gönderim:", items.len())];
    for sub in items.iter().take(15) {
        let diag = sub.diagnostics.as_deref().unwrap_or("-");
        lines.push(format!(
            "#{} [{} | {} | {}] {}",
            sub.id, sub.city_slug, sub.doc_type, sub.status, diag
        ));
    }
    if items.len() > 15 {
        lines.push(format!("... ve {} kayıt daha.", items.len() - 15));
    }
    lines.join("\n")
}

pub fn first_submission_file(sub: &menu_submissions::Model) -> Option<PathBuf> {
    resolve_submission_files(sub)
        .ok()
        .and_then(|v| v.into_iter().next())
        .filter(|p: &PathBuf| Path::new(p).exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stale_processing_escalation_threshold() {
        assert!(!should_escalate_stale_processing(1));
        assert!(!should_escalate_stale_processing(4));
        assert!(should_escalate_stale_processing(5));
        assert!(should_escalate_stale_processing(8));
    }
}
