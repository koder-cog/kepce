//! Yönetici veritabanı inceleme ve kontrollü SQL konsolu yönlendiricisi.

mod query;
mod tables;

use crate::core::config::AppState;
use crate::core::error::AppError;
use axum::{
    Router,
    routing::{delete, get, post},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/tables", get(tables::get_tables))
        .route("/tables/:table", get(tables::get_table_data))
        .route(
            "/tables/:table/row",
            delete(tables::delete_row).put(tables::update_row),
        )
        .route("/query", post(query::execute_query))
}

pub(super) fn sanitize_ident(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 63 {
        return Err(AppError::BadRequest(
            "Geçersiz tablo veya sütun adı.".into(),
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(AppError::BadRequest(
            "Tanımlayıcı yalnızca harf, rakam ve alt çizgi içerebilir.".into(),
        ));
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::sanitize_ident;

    #[test]
    fn test_sanitize_ident_valid_and_invalid() {
        assert_eq!(sanitize_ident("menus").unwrap(), "menus");
        assert_eq!(
            sanitize_ident("contact_messages").unwrap(),
            "contact_messages"
        );
        assert!(sanitize_ident("users; DROP TABLE menus;").is_err());
        assert!(sanitize_ident("menus--").is_err());
        assert!(sanitize_ident("").is_err());
        assert!(sanitize_ident(&"a".repeat(70)).is_err());
    }
}
