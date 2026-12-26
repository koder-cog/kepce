//! Tek PostgreSQL kuyruğu orkestratörü ve operatör komutları.

use std::path::Path;

use anyhow::{Context, Result};
use reqwest::Client;
use sea_orm::{ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, Set};
use shared::entities::{cities, menu_submissions};
use shared::infra::alerting::AlertingService;

use crate::domain::models::{MenuDatabase, ParsedDocumentPayload};
use crate::jobs::ingestion::ingest::decision::{
    ApproveTarget, DecisionOutcome, GateInput, evaluate_submission, is_transient_error,
};
use crate::jobs::ingestion::ingest::queue;
use crate::jobs::ingestion::ingest::writer;
use crate::pipeline::ParseDiagnostics;

static INGEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Tek bir dosyayı L0 (Excel / Dijital PDF / JSON) veya L1-L2 görsel hattıyla ayrıştırır.
///
/// Dönüşteki `bool` değeri L0 deterministik yolla çözülüp çözülmediğini belirtir.
pub async fn parse_file_polymorphic(
    path: &Path,
    reqwest_client: &Client,
    gemini_api_key: Option<&str>,
) -> Result<Option<(ParsedDocumentPayload, ParseDiagnostics, bool)>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("dosya");

    if ext == "xlsx" || ext == "xls" {
        let mut db = MenuDatabase::new();
        let diag = crate::pipeline::l0_router::excel::parse_excel_with_diagnostics(
            path.to_str().context("Dosya yolu UTF-8 değil")?,
            &mut db,
        )?;
        return Ok(Some((ParsedDocumentPayload::DailyMenu(db), diag, true)));
    }

    if ext == "json" {
        let content = tokio::fs::read_to_string(path).await?;
        let (payload, mismatches) =
            crate::pipeline::l2_vlm::parse_and_finalize_polymorphic(&content, file_name)
                .map_err(|e| anyhow::anyhow!("JSON ayrıştırma hatası: {e}"))?;
        let diag = ParseDiagnostics {
            date_raw_mismatches: mismatches,
            ..Default::default()
        };
        return Ok(Some((payload, diag, true)));
    }

    if ext == "pdf" {
        let mut db = MenuDatabase::new();
        match crate::pipeline::l0_router::digital_pdf::parse_digital_pdf_with_diagnostics(
            path, &mut db,
        ) {
            Ok(Some(diag)) => {
                tracing::info!(
                    "{file_name}: dijital PDF L0 hızlı yol ile çözüldü ({} gün, 0 LLM).",
                    db.len()
                );
                return Ok(Some((ParsedDocumentPayload::DailyMenu(db), diag, true)));
            }
            Ok(None) => {
                tracing::debug!("{file_name}: dijital PDF metni yetersiz, görsel hatta geçiliyor.");
            }
            Err(e) => {
                tracing::warn!("{file_name}: dijital PDF L0 hatası ({e}), görsel hatta geçiliyor.");
            }
        }
    }

    if matches!(
        ext.as_str(),
        "pdf" | "png" | "jpg" | "jpeg" | "webp" | "heic" | "heif"
    ) {
        if !crate::pipeline::l2_vlm::llm_available(gemini_api_key) {
            anyhow::bail!("Görsel çıkarım için Gemini veya OpenRouter anahtarı yok.");
        }
        let (payload, diag) = crate::pipeline::l2_vlm::parse_document_with_llm_polymorphic(
            reqwest_client,
            gemini_api_key,
            path,
        )
        .await
        .map_err(|e| anyhow::anyhow!("Görsel belge ayrıştırma hatası: {e}"))?;
        return Ok(Some((payload, diag, false)));
    }

    Ok(None)
}

/// PostgreSQL `menu_submissions` kuyruğundaki bekleyen kayıtları sırayla işler.
pub async fn process_submission_queue(
    db: &DatabaseConnection,
    reqwest_client: &Client,
    gemini_api_key: Option<&str>,
) -> Result<usize> {
    let Ok(_guard) = INGEST_LOCK.try_lock() else {
        tracing::debug!("[INGEST] Önceki kuyruk turu sürüyor, atlanıyor.");
        return Ok(0);
    };

    let mut processed = 0usize;
    while let Some(sub) = queue::claim_next_submission(db).await? {
        processed += 1;
        if let Err(e) = process_single_submission(db, &sub, reqwest_client, gemini_api_key).await {
            tracing::error!("[INGEST] Gönderim #{} işleme hatası: {e:#}", sub.id);
        }
    }
    Ok(processed)
}

async fn process_single_submission(
    db: &DatabaseConnection,
    sub: &shared::entities::menu_submissions::Model,
    reqwest_client: &Client,
    gemini_api_key: Option<&str>,
) -> Result<()> {
    let files = queue::resolve_submission_files(sub)?;
    if files.is_empty() {
        queue::mark_needs_review(
            db,
            sub,
            "unknown",
            None,
            "Gönderime ait dosya diskte bulunamadı.",
        )
        .await?;
        return Ok(());
    }

    let first_path = &files[0];
    let display_name = if files.len() == 1 {
        first_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("dosya")
            .to_string()
    } else {
        format!("{} dosya", files.len())
    };

    let mut parsed_items: Vec<(ParsedDocumentPayload, ParseDiagnostics)> =
        Vec::with_capacity(files.len());
    let mut all_l0 = true;
    let mut gate_reject_reasons: Vec<String> = Vec::new();
    let mut unsupported_count = 0usize;

    for path in &files {
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("dosya");
        match parse_file_polymorphic(path, reqwest_client, gemini_api_key).await {
            Ok(Some((payload, diag, is_l0))) => {
                if !is_l0 {
                    all_l0 = false;
                }
                parsed_items.push((payload, diag));
            }
            Ok(None) => {
                unsupported_count += 1;
            }
            Err(e) => {
                if let Some(rej) =
                    e.downcast_ref::<crate::pipeline::l2_vlm::VisualGateRejectedError>()
                {
                    tracing::info!(
                        "[INGEST] Gönderim #{} ({fname}) ön görsel kapıdan elendi: {}",
                        sub.id,
                        rej.reason
                    );
                    gate_reject_reasons.push(format!("{fname}: {}", rej.reason));
                    continue;
                }
                let msg = format!("{e:#}");
                if is_transient_error(&msg) {
                    let is_quota = msg.to_lowercase().contains("429")
                        || msg.to_lowercase().contains("quota")
                        || msg.to_lowercase().contains("resource_exhausted");
                    let summary = if is_quota {
                        "Günlük yapay zeka kotası doldu, ertesi gün otomatik yeniden denenecek."
                            .to_string()
                    } else {
                        "Sağlayıcı geçici olarak yanıt vermedi, kısa süre sonra yeniden denenecek."
                            .to_string()
                    };
                    queue::mark_queued_retry(db, sub, &summary, is_quota).await?;
                } else {
                    let summary = format!("{} ({fname}) okunamadı: {msg}", sub.city_slug);
                    queue::mark_needs_review(db, sub, "unknown", None, &summary).await?;
                    notify_operator(sub.id, &summary, Some(path)).await;
                }
                return Ok(());
            }
        }
    }

    if parsed_items.is_empty() {
        if !gate_reject_reasons.is_empty() {
            let summary = format!(
                "Ön görsel kapı reddetti ({})",
                gate_reject_reasons.join(" | ")
            );
            queue::mark_rejected(db, sub, &summary, queue::REJECT_KIND_VISUAL_GATE).await?;
            return Ok(());
        }
        let summary = if unsupported_count > 0 {
            format!("{display_name}: desteklenmeyen dosya biçimi.")
        } else {
            format!("{display_name}: işlenebilir veri bulunamadı.")
        };
        queue::mark_needs_review(db, sub, "irrelevant", None, &summary).await?;
        return Ok(());
    }

    let (payload, diag) = if parsed_items.len() == 1 {
        parsed_items.into_iter().next().expect("len == 1")
    } else {
        match crate::pipeline::l2_vlm::merge_page_payloads(parsed_items) {
            Ok(merged) => merged,
            Err(e) => {
                let summary = format!(
                    "{} ({display_name}) dosyaları birleştirilemedi: {e}",
                    sub.city_slug
                );
                queue::mark_needs_review(db, sub, "unknown", None, &summary).await?;
                notify_operator(sub.id, &summary, Some(first_path)).await;
                return Ok(());
            }
        }
    };

    let source_type = if sub.user_id.is_some() {
        "kepce-kullanici"
    } else {
        "kepce-anonim"
    };

    let decision = evaluate_submission(&GateInput {
        city_slug: &sub.city_slug,
        file_name: &display_name,
        is_deterministic_l0: all_l0,
        payload: &payload,
        diag: &diag,
    });

    match decision {
        DecisionOutcome::AutoApprove {
            doc_type,
            scope_month,
            summary,
        } => {
            let report = writer::write_payload(
                db,
                &sub.city_slug,
                source_type,
                payload,
                scope_month,
                ApproveTarget::Auto,
                &display_name,
            )
            .await?;
            if report.takeaway_written
                && let Err(e) =
                    crate::quality::takeaway::reload_city_takeaway_cache_from_db(db, &sub.city_slug)
                        .await
            {
                tracing::warn!(
                    "[INGEST] Al-götür önbelleği yenilenemedi ({}): {e}",
                    sub.city_slug
                );
            }
            queue::mark_approved(db, sub, doc_type, &summary).await?;
            award_submission_karma(db, sub).await;
            tracing::info!("[INGEST] #{} otomatik onaylandı: {summary}", sub.id);
        }
        DecisionOutcome::NeedsReview {
            doc_type,
            scope_month: _,
            summary,
        } => {
            let draft_json = serde_json::to_value(&payload).ok();
            queue::mark_needs_review(db, sub, doc_type, draft_json, &summary).await?;
            notify_operator(sub.id, &summary, Some(first_path)).await;
        }
    }

    Ok(())
}

async fn award_submission_karma(db: &DatabaseConnection, sub: &menu_submissions::Model) {
    if sub.status == queue::STATUS_APPROVED {
        return;
    }
    let Some(user_id) = sub.user_id else {
        return;
    };
    if let Ok(Some(user)) = shared::entities::users::Entity::find_by_id(user_id)
        .one(db)
        .await
    {
        let mut active: shared::entities::users::ActiveModel = user.clone().into();
        active.karma_score = Set(user.karma_score + 25);
        if let Err(e) = active.update(db).await {
            tracing::warn!("[INGEST] Karma ödülü yazılamadı (#{}): {e}", sub.id);
        }
    }
}

async fn notify_operator(submission_id: i32, summary: &str, file_path: Option<&Path>) {
    let text = format!("İnceleme Bekliyor (#{submission_id})\n{summary}");
    let kb = queue::submission_inline_keyboard(submission_id);
    let res = match file_path {
        Some(path) if path.exists() => {
            AlertingService::send_telegram_document_with_buttons(&text, path, kb).await
        }
        _ => AlertingService::send_telegram_alert(&text).await,
    };
    if let Err(e) = res {
        tracing::warn!(
            "[INGEST] Telegram operatör bildirimi gönderilemedi (#{submission_id}): {e}"
        );
    }
}

/// Telegram veya moderasyon onayı: `draft_payload` varsa doğrudan canlıya yazar,
/// yoksa dosyayı yeniden ayrıştırıp canlıya alır.
pub async fn approve_submission(
    db: &DatabaseConnection,
    reqwest_client: &Client,
    gemini_api_key: Option<&str>,
    submission_id: i32,
    target: ApproveTarget,
) -> Result<String> {
    let sub = queue::find_submission(db, submission_id)
        .await?
        .with_context(|| format!("Gönderim bulunamadı: #{submission_id}"))?;

    let payload: ParsedDocumentPayload = if let Some(ref draft) = sub.draft_payload {
        serde_json::from_value(draft.clone()).context("Taslak JSON çözülemedi")?
    } else {
        let files = queue::resolve_submission_files(&sub)?;
        let path = files
            .first()
            .with_context(|| format!("Gönderim #{submission_id} için dosya bulunamadı"))?;
        let (p, _, _) = parse_file_polymorphic(path, reqwest_client, gemini_api_key)
            .await?
            .context("Dosya desteklenen bir belge olarak ayrıştırılamadı")?;
        p
    };

    let scope_month = shared::domain::ingest::publisher::infer_dominant_scope_month(&payload)
        .or(Some((sub.year, sub.month as u32)));
    let source_type = "kepce-admin";
    let report = writer::write_payload(
        db,
        &sub.city_slug,
        source_type,
        payload,
        scope_month,
        target,
        &format!("submission_{}", sub.id),
    )
    .await?;

    if report.takeaway_written
        && let Err(e) =
            crate::quality::takeaway::reload_city_takeaway_cache_from_db(db, &sub.city_slug).await
    {
        tracing::warn!(
            "[INGEST] Al-götür önbelleği yenilenemedi ({}): {e}",
            sub.city_slug
        );
    }

    queue::mark_approved(db, &sub, &sub.doc_type, &report.summary).await?;
    award_submission_karma(db, &sub).await;
    Ok(report.summary)
}

/// Gönderimi belirtilen sebeple reddeder (`operator_invalid`, `operator_spam`, `system_error`).
pub async fn reject_submission_with_kind(
    db: &DatabaseConnection,
    submission_id: i32,
    reject_kind: &str,
) -> Result<String> {
    let sub = queue::find_submission(db, submission_id)
        .await?
        .with_context(|| format!("Gönderim bulunamadı: #{submission_id}"))?;
    let label = match reject_kind {
        queue::REJECT_KIND_OPERATOR_SPAM => "spam (kara liste)",
        queue::REJECT_KIND_SYSTEM_ERROR => "sistem hatası (kara listeye alınmadı)",
        _ => "geçersiz veya okunamadı",
    };
    let msg = format!(
        "Gönderim #{} ({}) reddedildi ({label}).",
        sub.id, sub.city_slug
    );
    queue::mark_rejected(db, &sub, &msg, reject_kind).await?;
    Ok(msg)
}

/// Gönderimi varsayılan `operator_invalid` sebebiyle reddeder.
pub async fn reject_submission(db: &DatabaseConnection, submission_id: i32) -> Result<String> {
    reject_submission_with_kind(db, submission_id, queue::REJECT_KIND_OPERATOR_INVALID).await
}

/// Reddedilmiş veya kara listeye alınmış gönderimin engelini kaldırır ve kuyruğa alır.
pub async fn unblock_submission(db: &DatabaseConnection, submission_id: i32) -> Result<String> {
    let sub = queue::find_submission(db, submission_id)
        .await?
        .with_context(|| format!("Gönderim bulunamadı: #{submission_id}"))?;
    queue::mark_unblocked(db, &sub).await?;
    Ok(format!(
        "Gönderim #{} ({}) engeli kaldırıldı ve yeniden işleme kuyruğuna alındı.",
        sub.id, sub.city_slug
    ))
}

/// Gönderimi tekrar kuyruğa (`queued`) alır.
pub async fn reprocess_submission(db: &DatabaseConnection, submission_id: i32) -> Result<String> {
    let sub = queue::find_submission(db, submission_id)
        .await?
        .with_context(|| format!("Gönderim bulunamadı: #{submission_id}"))?;
    let mut active: shared::entities::menu_submissions::ActiveModel = sub.clone().into();
    active.status = Set(queue::STATUS_QUEUED.to_string());
    active.draft_payload = Set(None);
    active.retry_after = Set(None);
    active.updated_at = Set(Some(chrono::Utc::now().into()));
    active.update(db).await?;
    Ok(format!(
        "Gönderim #{} ({}) yeniden işleme kuyruğuna alındı.",
        sub.id, sub.city_slug
    ))
}

/// Gönderimin şehrini günceller ve yeniden kuyruğa alır.
pub async fn assign_submission_city(
    db: &DatabaseConnection,
    submission_id: i32,
    city_slug: &str,
) -> Result<String> {
    let exists = cities::Entity::find()
        .filter(cities::Column::Slug.eq(city_slug))
        .one(db)
        .await?
        .is_some();
    if !exists {
        anyhow::bail!("Geçersiz şehir: {city_slug}");
    }
    let sub = queue::find_submission(db, submission_id)
        .await?
        .with_context(|| format!("Gönderim bulunamadı: #{submission_id}"))?;
    let mut active: shared::entities::menu_submissions::ActiveModel = sub.clone().into();
    active.city_slug = Set(city_slug.to_string());
    active.status = Set(queue::STATUS_QUEUED.to_string());
    active.draft_payload = Set(None);
    active.updated_at = Set(Some(chrono::Utc::now().into()));
    active.update(db).await?;
    Ok(format!(
        "Gönderim #{submission_id} için şehir '{city_slug}' olarak atandı ve kuyruğa alındı."
    ))
}
