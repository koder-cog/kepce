use crate::modules::platform::dto::developer::MenuSubmissionResponseDto;
use sea_orm::*;
use sha2::{Digest, Sha256};
use shared::entities::{cities, menu_submissions, prelude::*};
use uuid::Uuid;

use chrono::{Datelike, Utc};

const MAX_FILE_SIZE: usize = 20 * 1024 * 1024; // 20MB
const MAX_FILES: usize = 5;
const ALLOWED_EXTENSIONS: &[&str] = &["xlsx", "xls", "pdf", "png", "jpg", "jpeg", "webp"];
const ALLOWED_MIME_TYPES: &[&str] = &[
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.ms-excel",
    "application/x-excel",
    "application/x-msexcel",
    "application/pdf",
    "application/x-pdf",
    "image/png",
    "image/jpeg",
    "image/pjpeg",
    "image/jpg",
    "image/webp",
    "application/zip",
    "application/octet-stream",
];

#[derive(Debug)]
pub enum IngestionError {
    CityNotFound,
    InvalidInput(String),
    FileTooLarge,
    TooManyFiles,
    InvalidFileType(String),
    IoError(std::io::Error),
    DatabaseError(DbErr),
}

impl From<DbErr> for IngestionError {
    fn from(err: DbErr) -> Self {
        IngestionError::DatabaseError(err)
    }
}

impl From<std::io::Error> for IngestionError {
    fn from(err: std::io::Error) -> Self {
        IngestionError::IoError(err)
    }
}

pub struct IngestedFile {
    pub name: String,
    pub content_type: Option<String>,
    pub data: Vec<u8>,
}

/// Input parsed from multipart form data.
pub struct MenuSubmissionInput {
    pub city_slug: String,
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub notes: Option<String>,
    pub files: Vec<IngestedFile>,
}

fn verify_file_signature(data: &[u8], ext: &str) -> bool {
    match ext {
        "png" => data.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]),
        "jpg" | "jpeg" => data.starts_with(&[0xFF, 0xD8]),
        "pdf" => data.starts_with(&[0x25, 0x50, 0x44, 0x46]),
        "xlsx" => data.starts_with(&[0x50, 0x4B, 0x03, 0x04]),
        "xls" => data.starts_with(&[0xD0, 0xCF, 17, 224, 161, 177, 26, 225]),
        "webp" => data.starts_with(b"RIFF") && data.len() >= 12 && &data[8..12] == b"WEBP",
        _ => false,
    }
}

/// Görsel yüklemesinde KVKK gereği EXIF (GPS, cihaz) bilgisini sınırda temizler;
/// varsa EXIF yön etiketini önce piksellere uygular, ardından yeniden kodlar.
fn strip_exif_and_normalize_image(data: &[u8], ext: &str) -> Vec<u8> {
    use image::ImageDecoder;

    if !matches!(ext, "jpg" | "jpeg" | "png" | "webp") {
        return data.to_vec();
    }
    let Ok(reader) = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()
    else {
        return data.to_vec();
    };
    let Ok(mut decoder) = reader.into_decoder() else {
        return data.to_vec();
    };
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let Ok(mut img) = image::DynamicImage::from_decoder(decoder) else {
        return data.to_vec();
    };
    img.apply_orientation(orientation);

    let mut out = Vec::new();
    let encoded = match ext {
        "jpg" | "jpeg" => {
            let rgb = img.to_rgb8();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
            enc.encode_image(&rgb).is_ok()
        }
        "png" => img
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .is_ok(),
        "webp" => img
            .write_to(
                &mut std::io::Cursor::new(&mut out),
                image::ImageFormat::WebP,
            )
            .is_ok(),
        _ => false,
    };
    if encoded && !out.is_empty() {
        out
    } else {
        data.to_vec()
    }
}

/// Aynı SHA-256 için mevcut geçmiş satırlarına göre dosyanın kara listede
/// olup olmadığını belirler. `system_error` retleri asla kara liste sayılmaz.
fn should_block_rejected_history(reject_kinds: &[Option<&str>]) -> Option<&'static str> {
    if reject_kinds.contains(&Some("operator_spam")) {
        return Some("Bu dosya spam gerekçesiyle engellendiği için tekrar kabul edilmiyor.");
    }
    let content_rejects = reject_kinds
        .iter()
        .filter(|k| matches!(k, Some("visual_gate") | Some("operator_invalid") | None))
        .count();
    if content_rejects >= 3 {
        return Some("Bu dosya daha önce üç kez reddedildiği için tekrar kabul edilmiyor.");
    }
    None
}

fn is_unique_violation(err: &DbErr) -> bool {
    let msg = err.to_string().to_lowercase();
    msg.contains("23505")
        || msg.contains("duplicate key")
        || msg.contains("uq_menu_submissions_active_sha256")
}

pub struct IngestionService;

impl IngestionService {
    pub async fn submit_menu(
        db: &DatabaseConnection,
        user_id: Option<Uuid>,
        input: MenuSubmissionInput,
    ) -> Result<MenuSubmissionResponseDto, IngestionError> {
        // 1. Validate fields (Belirtilmişse 2026-01 ile 1 ay sonrası aralığı; belirtilmemişse otonom çıkarım için geçerli tarih holding değeri atanır)
        let now = Utc::now().date_naive();
        let max_date = now + chrono::Months::new(1);
        let max_year = max_date.year();
        let max_month = max_date.month() as i32;

        let effective_year = match input.year {
            Some(y) => {
                if y < 2026
                    || y > max_year
                    || (y == max_year && input.month.unwrap_or(1) > max_month)
                {
                    return Err(IngestionError::InvalidInput(format!(
                        "Menü tarihi 2026-01 ile {}-{:02} arasında olmalıdır",
                        max_year, max_month
                    )));
                }
                y
            }
            None => now.year(),
        };

        let effective_month = match input.month {
            Some(m) => {
                if !(1..=12).contains(&m) {
                    return Err(IngestionError::InvalidInput(
                        "Geçersiz ay (1-12 arasında olmalıdır)".to_string(),
                    ));
                }
                m
            }
            None => now.month() as i32,
        };
        if let Some(ref n) = input.notes
            && n.len() > 1000
        {
            return Err(IngestionError::InvalidInput(
                "Notlar en fazla 1000 karakter olabilir".to_string(),
            ));
        }

        // 2. Validate files
        if input.files.len() > MAX_FILES {
            return Err(IngestionError::TooManyFiles);
        }
        if input.files.is_empty() {
            return Err(IngestionError::InvalidInput(
                "En az bir dosya gönderilmelidir".to_string(),
            ));
        }

        let mut validated_files = Vec::new();

        for file in &input.files {
            if file.data.len() > MAX_FILE_SIZE {
                return Err(IngestionError::FileTooLarge);
            }
            let ext = file.name.rsplit('.').next().unwrap_or("").to_lowercase();
            if !ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
                return Err(IngestionError::InvalidFileType(file.name.clone()));
            }

            // MIME Type Check: İstemcinin ilettiği MIME tipi varsa ve parametrelerinden arındırılmışsa denetlenir
            if let Some(ref ct) = file.content_type {
                let ct_lower = ct.to_lowercase();
                let base_ct = ct_lower.split(';').next().unwrap_or("").trim();
                if !base_ct.is_empty() && !ALLOWED_MIME_TYPES.contains(&base_ct) {
                    return Err(IngestionError::InvalidFileType(format!(
                        "{}: Geçersiz MIME tipi ({})",
                        file.name, ct
                    )));
                }
            }

            // Magic Bytes verification
            if !verify_file_signature(&file.data, &ext) {
                return Err(IngestionError::InvalidFileType(format!(
                    "{}: Dosya içeriği doğrulaması başarısız (Magic Bytes uyuşmazlığı)",
                    file.name
                )));
            }

            // Sanitize: reject path traversal
            let basename = std::path::Path::new(&file.name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if basename.is_empty() || basename.contains("..") {
                return Err(IngestionError::InvalidFileType(file.name.clone()));
            }

            // Filename sanitization (ASCII alphanumeric, dots, hyphens, underscores only)
            let sanitized_name: String = basename
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();

            validated_files.push((sanitized_name, &file.data));
        }

        // 3. Verify city_slug
        let city_exists = Cities::find()
            .filter(cities::Column::Slug.eq(&input.city_slug))
            .one(db)
            .await?
            .is_some();

        if !city_exists {
            return Err(IngestionError::CityNotFound);
        }

        // 4. SHA-256 tekilleştirme: onaylı / aktif kayıtları ve spam/içerik kara listesini denetle.
        let mut hasher = Sha256::new();
        for (safe_name, data) in &validated_files {
            hasher.update(safe_name.as_bytes());
            hasher.update(data);
        }
        let file_sha256 = hex::encode(hasher.finalize());

        let existing_rows = MenuSubmissions::find()
            .filter(menu_submissions::Column::FileSha256.eq(&file_sha256))
            .order_by_desc(menu_submissions::Column::Id)
            .all(db)
            .await?;

        if let Some(active) = existing_rows.iter().find(|r| {
            matches!(
                r.status.as_str(),
                "approved" | "queued" | "processing" | "needs_review" | "queued_retry"
            )
        }) {
            if active.status == "approved" {
                return Err(IngestionError::InvalidInput(
                    "Bu dosya daha önce işlenip yayına alınmış.".to_string(),
                ));
            }
            return Ok(MenuSubmissionResponseDto {
                id: active.id,
                city_slug: active.city_slug.clone(),
                year: active.year,
                month: active.month,
                notes: active.notes.clone(),
                status: active.status.clone(),
                created_at: active.created_at.map(|t| t.into()),
            });
        }

        let rejected_kinds: Vec<Option<&str>> = existing_rows
            .iter()
            .filter(|r| r.status == "rejected")
            .map(|r| r.reject_kind.as_deref())
            .collect();
        if let Some(block_msg) = should_block_rejected_history(&rejected_kinds) {
            return Err(IngestionError::InvalidInput(block_msg.to_string()));
        }

        // Dosyalar sabit dizinde saklanır; yaşam döngüsü klasör taşımayla değil DB durumuyla yürür.
        let submission_id = Uuid::new_v4();
        let submissions_base = std::env::var("MENU_SUBMISSIONS_DIR")
            .or_else(|_| std::env::var("MENU_QUARANTINE_DIR"))
            .unwrap_or_else(|_| "uploads/submissions".to_string());
        let upload_dir = format!(
            "{}/{}/{}/{}",
            submissions_base, input.city_slug, effective_year, submission_id
        );
        tokio::fs::create_dir_all(&upload_dir).await?;

        let mut saved_names: Vec<String> = Vec::new();
        for (safe_name, data) in &validated_files {
            let ext = std::path::Path::new(safe_name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            let cleaned = strip_exif_and_normalize_image(data, &ext);
            let dest = format!("{}/{}", upload_dir, safe_name);
            tokio::fs::write(&dest, &cleaned).await?;
            saved_names.push(safe_name.to_string());
        }

        // 5. Build notes with file list
        let mut final_notes = input.notes.unwrap_or_default();
        let files_str = saved_names.join(", ");
        if final_notes.trim().is_empty() {
            final_notes = format!("Dosyalar: {}", files_str);
        } else {
            final_notes = format!("{}\nDosyalar: {}", final_notes, files_str);
        }

        // 6. Create database entry
        let sanitized_notes =
            shared::domain::quality::content_guard::ContentGuard::sanitize_html(&final_notes);
        let new_sub = menu_submissions::ActiveModel {
            user_id: Set(user_id),
            city_slug: Set(input.city_slug),
            year: Set(effective_year),
            month: Set(effective_month),
            notes: Set(Some(sanitized_notes)),
            storage_ref: Set(Some(submission_id.to_string())),
            status: Set("queued".to_string()),
            doc_type: Set("unknown".to_string()),
            file_sha256: Set(Some(file_sha256.clone())),
            attempt_count: Set(0),
            ..Default::default()
        };

        let inserted = match new_sub.insert(db).await {
            Ok(row) => row,
            Err(err) if is_unique_violation(&err) => {
                // Eşzamanlı aynı dosya yarışında kaybeden kopyanın geçici klasörünü sil
                // ve kazanan aktif kaydı idempotent biçimde döndür.
                let _ = tokio::fs::remove_dir_all(&upload_dir).await;
                if let Some(winner) = MenuSubmissions::find()
                    .filter(menu_submissions::Column::FileSha256.eq(&file_sha256))
                    .order_by_desc(menu_submissions::Column::Id)
                    .one(db)
                    .await?
                {
                    return Ok(MenuSubmissionResponseDto {
                        id: winner.id,
                        city_slug: winner.city_slug,
                        year: winner.year,
                        month: winner.month,
                        notes: winner.notes,
                        status: winner.status,
                        created_at: winner.created_at.map(|t| t.into()),
                    });
                }
                return Err(IngestionError::DatabaseError(err));
            }
            Err(err) => return Err(IngestionError::DatabaseError(err)),
        };

        Ok(MenuSubmissionResponseDto {
            id: inserted.id,
            city_slug: inserted.city_slug,
            year: inserted.year,
            month: inserted.month,
            notes: inserted.notes,
            status: inserted.status,
            created_at: inserted.created_at.map(|t| t.into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reject_kind_blacklist_policy() {
        assert!(should_block_rejected_history(&[Some("operator_spam")]).is_some());
        assert!(
            should_block_rejected_history(&[Some("visual_gate"), Some("visual_gate")]).is_none()
        );
        assert!(
            should_block_rejected_history(&[
                Some("visual_gate"),
                Some("operator_invalid"),
                Some("visual_gate")
            ])
            .is_some()
        );
        // Sistem hataları kaç kez tekrar ederse etsin kara listeye girmez.
        assert!(
            should_block_rejected_history(&[
                Some("system_error"),
                Some("system_error"),
                Some("system_error"),
                Some("system_error"),
            ])
            .is_none()
        );
    }

    #[test]
    fn test_verify_file_signature() {
        assert!(verify_file_signature(
            &[137, 80, 78, 71, 13, 10, 26, 10, 0, 1],
            "png"
        ));
        assert!(!verify_file_signature(&[0, 1, 2, 3], "png"));

        assert!(verify_file_signature(&[0xFF, 0xD8, 0xFF, 0xE0], "jpg"));
        assert!(verify_file_signature(&[0xFF, 0xD8, 0xFF, 0xE1], "jpeg"));
        assert!(!verify_file_signature(&[0xFF, 0x00], "jpg"));

        assert!(verify_file_signature(b"%PDF-1.4...", "pdf"));
        assert!(!verify_file_signature(b"NOTPDF", "pdf"));

        assert!(verify_file_signature(
            &[0x50, 0x4B, 0x03, 0x04, 0, 0],
            "xlsx"
        ));
        assert!(verify_file_signature(
            &[0xD0, 0xCF, 17, 224, 161, 177, 26, 225],
            "xls"
        ));

        // WebP: RIFF + 4 bytes size + WEBP
        let webp_header = b"RIFF\x20\x00\x00\x00WEBPVP8 ";
        assert!(verify_file_signature(webp_header, "webp"));
        assert!(!verify_file_signature(
            b"RIFF\x20\x00\x00\x00AVIFVP8 ",
            "webp"
        ));
    }

    #[test]
    fn test_allowed_extensions_and_mimes() {
        assert!(ALLOWED_EXTENSIONS.contains(&"webp"));
        assert!(ALLOWED_EXTENSIONS.contains(&"xlsx"));
        assert!(ALLOWED_MIME_TYPES.contains(&"image/webp"));
        assert!(ALLOWED_MIME_TYPES.contains(&"application/octet-stream"));
    }
}
