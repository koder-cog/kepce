//! Moderasyon hata türleri ve HTTP durum eşlemeleri.

use crate::core::error::AppError;
use sea_orm::DbErr;

#[derive(Debug)]
pub enum ModerationError {
    CommentNotFound,
    ReportNotFound,
    IncidentNotFound,
    UserNotFound,
    MenuNotFound,
    MenuAlreadyExists,
    DatabaseError(DbErr),
    CityNotFound,
    SubmissionNotFound,
    NoMenusForMonth,
    InvalidMonth(String),
    DateParseError(String),
    FileReleaseError(String),
    InvalidSubmissionStatus(String),
    InvalidStatus(String),
    InvalidMealType(String),
}

impl From<ModerationError> for AppError {
    fn from(err: ModerationError) -> Self {
        match err {
            ModerationError::UserNotFound => {
                AppError::NotFound("Kullanıcı bulunamadı.".to_string())
            }
            ModerationError::CommentNotFound => AppError::NotFound("Yorum bulunamadı.".to_string()),
            ModerationError::ReportNotFound => AppError::NotFound("Rapor bulunamadı.".to_string()),
            ModerationError::IncidentNotFound => {
                AppError::NotFound("Sistem olayı bulunamadı.".to_string())
            }
            ModerationError::MenuNotFound => AppError::NotFound("Menü bulunamadı.".to_string()),
            ModerationError::DatabaseError(e) => {
                tracing::error!("Moderasyon veritabanı hatası: {}", e);
                AppError::Internal("Veritabanı hatası.".to_string())
            }
            ModerationError::CityNotFound => AppError::NotFound("Şehir bulunamadı.".to_string()),
            ModerationError::NoMenusForMonth => {
                AppError::NotFound("Bu ay için onaylı menü bulunamadı.".to_string())
            }
            ModerationError::InvalidMonth(m) => {
                AppError::BadRequest(format!("Geçersiz ay formatı: {}", m))
            }
            ModerationError::DateParseError(d) => {
                AppError::BadRequest(format!("Tarih çözümlenemedi: {}", d))
            }
            ModerationError::MenuAlreadyExists => {
                AppError::Conflict("Bu tarihte bu şehir ve öğün için menü zaten var.".to_string())
            }
            ModerationError::SubmissionNotFound => {
                AppError::NotFound("Menü gönderimi bulunamadı.".to_string())
            }
            ModerationError::FileReleaseError(msg) => {
                tracing::error!("Menü gönderimi dosya işlemi hatası: {}", msg);
                AppError::Internal(format!("Menü dosyaları işlenemedi: {}", msg))
            }
            ModerationError::InvalidSubmissionStatus(s) => {
                AppError::BadRequest(format!("Geçersiz gönderim durumu: {}", s))
            }
            ModerationError::InvalidStatus(s) => {
                AppError::BadRequest(format!("Geçersiz durum değeri: {}", s))
            }
            ModerationError::InvalidMealType(m) => {
                AppError::BadRequest(format!("Geçersiz öğün türü: {}", m))
            }
        }
    }
}
