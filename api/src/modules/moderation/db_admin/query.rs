//! Kontrollü SQL konsolu yürütücüsü.

use crate::{core::config::AppState, core::error::AppError, core::extractors::auth::AdminUser};
use axum::{Json, extract::State};
use sea_orm::{ConnectionTrait, Statement, TransactionTrait};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Deserialize)]
pub struct DatabaseQueryRequestDto {
    pub query: String,
    pub write_mode: Option<bool>,
}

#[derive(Serialize)]
pub struct QueryResultDto {
    pub columns: Vec<String>,
    pub rows: Vec<serde_json::Value>,
    pub affected_rows: u64,
    pub duration_ms: u128,
}

const READ_ONLY_FORBIDDEN_KEYWORDS: &[&str] = &[
    "INSERT",
    "UPDATE",
    "DELETE",
    "DROP",
    "ALTER",
    "TRUNCATE",
    "CREATE",
    "GRANT",
    "REVOKE",
    "COPY",
    "DO",
    "CALL",
    "SET",
    "VACUUM",
    "LOCK",
    "MERGE",
    "PG_TERMINATE_BACKEND",
    "PG_CANCEL_BACKEND",
    "SETVAL",
    "PG_RELOAD_CONF",
    "PG_ROTATE_LOGFILE",
    "LO_IMPORT",
    "LO_EXPORT",
];

pub(crate) fn validate_read_only_sql(trimmed: &str) -> Result<(), String> {
    let body = trimmed.trim_end_matches(';').trim();
    if body.contains(';') {
        return Err("Salt okunur modda birden fazla SQL ifadesi çalıştırılamaz.".into());
    }

    let upper = body.to_uppercase();
    for kw in READ_ONLY_FORBIDDEN_KEYWORDS {
        let pattern = format!(r"\b{kw}\b");
        if regex::Regex::new(&pattern)
            .map(|r| r.is_match(&upper))
            .unwrap_or(false)
        {
            return Err(format!(
                "Salt okunur mod devrede. '{kw}' içeren sorguları çalıştırmak için 'Yazma İzni' anahtarını açınız."
            ));
        }
    }
    Ok(())
}

pub async fn execute_query(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(payload): Json<DatabaseQueryRequestDto>,
) -> Result<Json<QueryResultDto>, AppError> {
    let trimmed = payload.query.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("Sorgu boş olamaz.".into()));
    }

    let write_mode = payload.write_mode.unwrap_or(false);
    if !write_mode {
        validate_read_only_sql(trimmed).map_err(AppError::BadRequest)?;
    }

    let start = Instant::now();
    let upper = trimmed.to_uppercase();
    let is_explain = upper.starts_with("EXPLAIN");
    let is_select = upper.starts_with("SELECT") || upper.starts_with("WITH");

    let txn = state
        .db
        .begin()
        .await
        .map_err(|e| AppError::Internal(format!("Transaction başlatılamadı: {e}")))?;

    let timeout_stmt = Statement::from_string(
        state.db.get_database_backend(),
        "SET LOCAL statement_timeout = 5000;".to_string(),
    );
    txn.execute(timeout_stmt)
        .await
        .map_err(|e| AppError::Internal(format!("Zaman aşımı ayarlanamadı: {e}")))?;

    if is_explain {
        let stmt = Statement::from_string(state.db.get_database_backend(), trimmed.to_string());
        let plan_rows = txn
            .query_all(stmt)
            .await
            .map_err(|e| AppError::BadRequest(format!("SQL Yürütme Hatası: {e}")))?;
        let duration_ms = start.elapsed().as_millis();

        let rows: Vec<serde_json::Value> = plan_rows
            .into_iter()
            .map(|r| {
                let line: String = r.try_get_by_index(0).unwrap_or_default();
                serde_json::json!({ "QUERY PLAN": line })
            })
            .collect();
        let count = rows.len() as u64;
        txn.commit()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        return Ok(Json(QueryResultDto {
            columns: vec!["QUERY PLAN".to_string()],
            rows,
            affected_rows: count,
            duration_ms,
        }));
    }

    if is_select {
        let wrapped_sql = format!(
            "SELECT to_jsonb(t) AS row_data FROM ({}) t LIMIT 500;",
            trimmed.trim_end_matches(';')
        );
        let stmt = Statement::from_string(state.db.get_database_backend(), wrapped_sql);
        let rows_data = txn
            .query_all(stmt)
            .await
            .map_err(|e| AppError::BadRequest(format!("SQL Yürütme Hatası: {e}")))?;
        let duration_ms = start.elapsed().as_millis();

        let mut rows = Vec::with_capacity(rows_data.len());
        let mut columns = Vec::new();
        for (i, r) in rows_data.into_iter().enumerate() {
            if let Ok(val) = r.try_get::<serde_json::Value>("", "row_data") {
                if i == 0
                    && let Some(obj) = val.as_object()
                {
                    columns = obj.keys().cloned().collect();
                }
                rows.push(val);
            }
        }
        let total_count = rows.len() as u64;
        txn.commit()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        return Ok(Json(QueryResultDto {
            columns,
            rows,
            affected_rows: total_count,
            duration_ms,
        }));
    }

    let stmt = Statement::from_string(state.db.get_database_backend(), trimmed.to_string());
    let res = txn
        .execute(stmt)
        .await
        .map_err(|e| AppError::BadRequest(format!("SQL Yürütme Hatası: {e}")))?;
    let duration_ms = start.elapsed().as_millis();
    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(Json(QueryResultDto {
        columns: vec!["affected_rows".to_string()],
        rows: vec![serde_json::json!({ "affected_rows": res.rows_affected() })],
        affected_rows: res.rows_affected(),
        duration_ms,
    }))
}

#[cfg(test)]
mod tests {
    use super::validate_read_only_sql;

    #[test]
    fn test_read_only_keyword_and_function_blocking() {
        assert!(validate_read_only_sql("SELECT * FROM users WHERE status = 'active'").is_ok());
        assert!(validate_read_only_sql("EXPLAIN SELECT id FROM menus").is_ok());
        assert!(validate_read_only_sql("DELETE FROM users WHERE id = 1").is_err());
        assert!(validate_read_only_sql("COPY users TO '/tmp/x'").is_err());
        assert!(validate_read_only_sql("SELECT pg_terminate_backend(123)").is_err());
        assert!(validate_read_only_sql("SELECT setval('menus_id_seq', 1)").is_err());
        assert!(validate_read_only_sql("SELECT 1; DROP TABLE users").is_err());
    }
}
