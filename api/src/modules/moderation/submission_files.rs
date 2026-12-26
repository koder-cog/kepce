//! Gönderilen menü dosyalarının karantina, arşiv taşıma ve güvenli önizleme yardımcıları.

use super::error::ModerationError;
use axum::http::header;
use shared::entities::menu_submissions;
use std::path::{Path, PathBuf};

pub fn quarantine_base_dir() -> String {
    std::env::var("MENU_SUBMISSIONS_DIR")
        .or_else(|_| std::env::var("MENU_QUARANTINE_DIR"))
        .unwrap_or_else(|_| "uploads/submissions".to_string())
}

pub fn ingest_base_dir() -> String {
    std::env::var("MENU_INGEST_DIR").unwrap_or_else(|_| "/app/data/menuler".to_string())
}

fn validate_segment(seg: &str) -> Result<(), ModerationError> {
    if seg.trim().is_empty() || seg.contains("..") || seg.contains('/') || seg.contains('\\') {
        return Err(ModerationError::FileReleaseError(
            "Güvenlik ihlali: geçersiz dosya yolu tespit edildi.".to_string(),
        ));
    }
    Ok(())
}

/// Gönderime ait mevcut dosyaların bulunduğu dizini (karantina, reddedilen veya onaylanan) çözer.
pub fn resolve_submission_source_dir(
    sub: &menu_submissions::Model,
    quarantine_base: &str,
    ingest_base: &str,
) -> Result<Option<PathBuf>, ModerationError> {
    let storage_ref = match sub.storage_ref.as_deref() {
        Some(s) if !s.trim().is_empty() => s,
        _ => return Ok(None),
    };
    validate_segment(storage_ref)?;
    validate_segment(&sub.city_slug)?;

    let quarantine_dir = PathBuf::from(quarantine_base)
        .join(&sub.city_slug)
        .join(sub.year.to_string())
        .join(storage_ref);
    if quarantine_dir.exists() {
        return Ok(Some(quarantine_dir));
    }

    let rejected_dir = PathBuf::from(ingest_base)
        .join("reddedilen")
        .join(&sub.city_slug)
        .join(storage_ref);
    if rejected_dir.exists() {
        return Ok(Some(rejected_dir));
    }

    Ok(None)
}

fn approved_submission_dir(
    sub: &menu_submissions::Model,
    ingest_base: &str,
) -> Result<Option<PathBuf>, ModerationError> {
    if sub.status != "approved" {
        return Ok(None);
    }
    validate_segment(&sub.city_slug)?;
    let folder = if sub.user_id.is_some() {
        "kullanici"
    } else {
        "anonim"
    };
    let dir = PathBuf::from(ingest_base)
        .join(folder)
        .join("bekleyen")
        .join(&sub.city_slug);
    if dir.exists() {
        Ok(Some(dir))
    } else {
        Ok(None)
    }
}

/// Gönderim kaydı için diskte veya not metninde bulunan dosya adlarını toplar.
pub fn list_submission_files(
    sub: &menu_submissions::Model,
    quarantine_base: &str,
    ingest_base: &str,
) -> Vec<String> {
    if let Ok(Some(dir)) = resolve_submission_source_dir(sub, quarantine_base, ingest_base)
        && let Ok(read_dir) = std::fs::read_dir(&dir)
    {
        let mut names: Vec<String> = read_dir
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort();
        if !names.is_empty() {
            return names;
        }
    }

    if let Some(notes) = &sub.notes {
        for line in notes.lines() {
            if let Some(rest) = line.trim().strip_prefix("Dosyalar:") {
                return rest
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
        }
    }

    Vec::new()
}

/// Önizleme için güvenli dosya yolu ve MIME tipi döner (path-traversal korumalı).
pub fn resolve_preview_file(
    sub: &menu_submissions::Model,
    requested_name: Option<&str>,
    quarantine_base: &str,
    ingest_base: &str,
) -> Result<(PathBuf, &'static str), ModerationError> {
    let dir = match resolve_submission_source_dir(sub, quarantine_base, ingest_base)? {
        Some(d) => d,
        None => {
            approved_submission_dir(sub, ingest_base)?.ok_or(ModerationError::SubmissionNotFound)?
        }
    };
    let canon_dir = dir
        .canonicalize()
        .map_err(|_| ModerationError::SubmissionNotFound)?;

    let target_name = match requested_name {
        Some(name) if !name.trim().is_empty() => {
            validate_segment(name)?;
            name.trim().to_string()
        }
        _ => {
            let files = list_submission_files(sub, quarantine_base, ingest_base);
            files
                .into_iter()
                .next()
                .ok_or(ModerationError::SubmissionNotFound)?
        }
    };

    let candidate = canon_dir.join(&target_name);
    let canon_file = candidate
        .canonicalize()
        .map_err(|_| ModerationError::SubmissionNotFound)?;

    if !canon_file.starts_with(&canon_dir) || !canon_file.is_file() {
        return Err(ModerationError::FileReleaseError(
            "Güvenlik ihlali: dosya sınır dışında.".to_string(),
        ));
    }

    let mime = mime_for_path(&canon_file);
    Ok((canon_file, mime))
}

pub fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("xls") => "application/vnd.ms-excel",
        _ => "application/octet-stream",
    }
}

pub fn content_disposition_for(mime: &str, filename: &str) -> (axum::http::HeaderName, String) {
    let safe_name = filename.replace(['"', '\r', '\n'], "_");
    let kind = if mime.starts_with("image/") || mime == "application/pdf" {
        "inline"
    } else {
        "attachment"
    };
    (
        header::CONTENT_DISPOSITION,
        format!("{kind}; filename=\"{safe_name}\""),
    )
}

pub async fn release_submission_files(
    sub: &menu_submissions::Model,
) -> Result<(), ModerationError> {
    release_submission_files_inner(sub, &quarantine_base_dir(), &ingest_base_dir()).await
}

pub async fn release_submission_files_inner(
    sub: &menu_submissions::Model,
    quarantine_base: &str,
    ingest_base: &str,
) -> Result<(), ModerationError> {
    let storage_ref = match sub.storage_ref.as_deref() {
        Some(s) if !s.trim().is_empty() => s,
        _ => return Ok(()),
    };

    let Some(source_dir) = resolve_submission_source_dir(sub, quarantine_base, ingest_base)? else {
        return Ok(());
    };

    let folder = if sub.user_id.is_some() {
        "kullanici"
    } else {
        "anonim"
    };
    let target_dir = PathBuf::from(ingest_base)
        .join(folder)
        .join("bekleyen")
        .join(&sub.city_slug);

    tokio::fs::create_dir_all(&target_dir).await.map_err(|e| {
        ModerationError::FileReleaseError(format!(
            "Hedef dizin oluşturulamadı ({:?}): {}",
            target_dir, e
        ))
    })?;

    move_dir_files(&source_dir, &target_dir, Some(storage_ref), false).await
}

pub async fn reject_submission_files(sub: &menu_submissions::Model) -> Result<(), ModerationError> {
    reject_submission_files_inner(sub, &quarantine_base_dir(), &ingest_base_dir()).await
}

pub async fn reject_submission_files_inner(
    sub: &menu_submissions::Model,
    quarantine_base: &str,
    ingest_base: &str,
) -> Result<(), ModerationError> {
    let storage_ref = match sub.storage_ref.as_deref() {
        Some(s) if !s.trim().is_empty() => s,
        _ => return Ok(()),
    };
    validate_segment(storage_ref)?;
    validate_segment(&sub.city_slug)?;

    let source_dir = PathBuf::from(quarantine_base)
        .join(&sub.city_slug)
        .join(sub.year.to_string())
        .join(storage_ref);

    if !source_dir.exists() {
        return Ok(());
    }

    let target_dir = PathBuf::from(ingest_base)
        .join("reddedilen")
        .join(&sub.city_slug)
        .join(storage_ref);

    tokio::fs::create_dir_all(&target_dir).await.map_err(|e| {
        ModerationError::FileReleaseError(format!(
            "Reddedilen hedef dizini oluşturulamadı ({:?}): {}",
            target_dir, e
        ))
    })?;

    move_dir_files(&source_dir, &target_dir, None, true).await
}

async fn move_dir_files(
    source_dir: &Path,
    target_dir: &Path,
    collision_ref: Option<&str>,
    touch_mtime: bool,
) -> Result<(), ModerationError> {
    let mut entries = tokio::fs::read_dir(source_dir).await.map_err(|e| {
        ModerationError::FileReleaseError(format!(
            "Kaynak dizin okunamadı ({:?}): {}",
            source_dir, e
        ))
    })?;

    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|e| ModerationError::FileReleaseError(format!("Dizin girdisi okunamadı: {e}")))?
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(file_name) = path.file_name() else {
            continue;
        };

        let mut dest = target_dir.join(file_name);
        if let Some(ref_id) = collision_ref
            && dest.exists()
        {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("menu");
            let short_ref = &ref_id[..8.min(ref_id.len())];
            let unique_name = match path.extension().and_then(|e| e.to_str()) {
                Some(ext) => format!("{stem}_{short_ref}.{ext}"),
                None => format!("{stem}_{short_ref}"),
            };
            dest = target_dir.join(unique_name);
        }

        if tokio::fs::rename(&path, &dest).await.is_err() {
            tokio::fs::copy(&path, &dest).await.map_err(|ce| {
                ModerationError::FileReleaseError(format!("Dosya taşınamadı ({:?}): {ce}", path))
            })?;
            let _ = tokio::fs::remove_file(&path).await;
        }

        if touch_mtime && let Ok(file) = std::fs::File::open(&dest) {
            let _ = file.set_modified(std::time::SystemTime::now());
        }
    }

    let _ = tokio::fs::remove_dir_all(source_dir).await;
    Ok(())
}
