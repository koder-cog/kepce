//! Veritabanı tablo tarama ve satır düzenleme işleyicileri.

use super::sanitize_ident;
use crate::{core::config::AppState, core::error::AppError, core::extractors::auth::AdminUser};
use axum::{
    Json,
    extract::{Path, Query, State},
};
use sea_orm::{ConnectionTrait, Statement};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct TableSummaryDto {
    pub name: String,
    pub estimated_rows: i64,
    pub column_count: i32,
}

#[derive(Deserialize)]
pub struct TableDataQuery {
    pub page: Option<u64>,
    pub limit: Option<u64>,
    pub search: Option<String>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
}

#[derive(Serialize)]
pub struct ColumnInfoDto {
    pub name: String,
    pub data_type: String,
    pub is_nullable: bool,
    pub column_default: Option<String>,
    pub is_primary_key: bool,
}

#[derive(Serialize)]
pub struct TableDataResponseDto {
    pub table_name: String,
    pub columns: Vec<ColumnInfoDto>,
    pub primary_keys: Vec<String>,
    pub total_rows: i64,
    pub page: u64,
    pub limit: u64,
    pub rows: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
pub struct DeleteRowDto {
    pub pk_column: String,
    pub pk_value: serde_json::Value,
}

#[derive(Deserialize)]
pub struct UpdateRowDto {
    pub pk_column: String,
    pub pk_value: serde_json::Value,
    pub update_column: String,
    pub new_value: serde_json::Value,
}

pub async fn get_tables(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<Vec<TableSummaryDto>>, AppError> {
    let sql = r#"
        SELECT
            t.table_name,
            COALESCE(c.reltuples::bigint, 0) AS estimated_rows,
            (
                SELECT count(*)
                FROM information_schema.columns col
                WHERE col.table_schema = 'public' AND col.table_name = t.table_name
            )::int AS column_count
        FROM information_schema.tables t
        LEFT JOIN pg_class c ON c.relname = t.table_name
        WHERE t.table_schema = 'public'
          AND t.table_type = 'BASE TABLE'
        ORDER BY t.table_name ASC;
    "#;

    let stmt = Statement::from_string(state.db.get_database_backend(), sql.to_string());
    let rows = state
        .db
        .query_all(stmt)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let result = rows
        .into_iter()
        .map(|row| TableSummaryDto {
            name: row.try_get("", "table_name").unwrap_or_default(),
            estimated_rows: row.try_get::<i64>("", "estimated_rows").unwrap_or(0).max(0),
            column_count: row.try_get("", "column_count").unwrap_or(0),
        })
        .collect();

    Ok(Json(result))
}

pub async fn get_table_data(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(table): Path<String>,
    Query(query): Query<TableDataQuery>,
) -> Result<Json<TableDataResponseDto>, AppError> {
    let clean_table = sanitize_ident(&table)?;

    let exists_sql = "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = 'public' AND table_name = $1);";
    let exists_stmt = Statement::from_sql_and_values(
        state.db.get_database_backend(),
        exists_sql,
        vec![clean_table.clone().into()],
    );
    let is_present = state
        .db
        .query_one(exists_stmt)
        .await
        .ok()
        .flatten()
        .and_then(|row| row.try_get_by_index::<bool>(0).ok())
        .unwrap_or(false);
    if !is_present {
        return Err(AppError::NotFound("Tablo bulunamadı.".into()));
    }

    let col_sql = r#"
        SELECT
            c.column_name,
            c.data_type,
            (c.is_nullable = 'YES') AS is_nullable,
            c.column_default,
            EXISTS (
                SELECT 1 FROM information_schema.table_constraints tc
                JOIN information_schema.key_column_usage kcu
                  ON tc.constraint_name = kcu.constraint_name
                  AND tc.table_schema = kcu.table_schema
                WHERE tc.constraint_type = 'PRIMARY KEY'
                  AND tc.table_schema = 'public'
                  AND tc.table_name = c.table_name
                  AND kcu.column_name = c.column_name
            ) AS is_primary_key
        FROM information_schema.columns c
        WHERE c.table_schema = 'public' AND c.table_name = $1
        ORDER BY c.ordinal_position ASC;
    "#;

    let col_stmt = Statement::from_sql_and_values(
        state.db.get_database_backend(),
        col_sql,
        vec![clean_table.clone().into()],
    );
    let col_rows = state
        .db
        .query_all(col_stmt)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let mut columns = Vec::with_capacity(col_rows.len());
    let mut primary_keys = Vec::new();
    for r in col_rows {
        let name: String = r.try_get("", "column_name").unwrap_or_default();
        let is_primary_key: bool = r.try_get("", "is_primary_key").unwrap_or(false);
        if is_primary_key {
            primary_keys.push(name.clone());
        }
        columns.push(ColumnInfoDto {
            name,
            data_type: r.try_get("", "data_type").unwrap_or_default(),
            is_nullable: r.try_get("", "is_nullable").unwrap_or(true),
            column_default: r.try_get("", "column_default").ok(),
            is_primary_key,
        });
    }

    let search_term = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let (where_clause, params): (String, Vec<sea_orm::Value>) = match search_term {
        Some(term) if !columns.is_empty() => {
            let predicates: Vec<String> = columns
                .iter()
                .map(|c| format!("COALESCE(\"{}\"::text, '') ILIKE $1", c.name))
                .collect();
            (
                format!(" WHERE ({})", predicates.join(" OR ")),
                vec![format!("%{term}%").into()],
            )
        }
        _ => (String::new(), Vec::new()),
    };

    let count_sql = format!("SELECT count(*)::bigint FROM \"{clean_table}\"{where_clause};");
    let count_stmt =
        Statement::from_sql_and_values(state.db.get_database_backend(), &count_sql, params.clone());
    let total_rows: i64 = state
        .db
        .query_one(count_stmt)
        .await
        .ok()
        .flatten()
        .and_then(|r| r.try_get_by_index::<i64>(0).ok())
        .unwrap_or(0);

    let page = query.page.unwrap_or(1).max(1);
    let limit = query.limit.unwrap_or(25).clamp(5, 100);
    let offset = (page - 1) * limit;

    let sort_col = query
        .sort_by
        .as_deref()
        .filter(|sc| columns.iter().any(|c| c.name == *sc))
        .and_then(|sc| sanitize_ident(sc).ok())
        .or_else(|| primary_keys.first().cloned());

    let dir = if query.sort_dir.as_deref() == Some("asc") {
        "ASC"
    } else {
        "DESC"
    };

    let order_clause = match sort_col {
        Some(col) => format!(" ORDER BY \"{col}\" {dir}"),
        None => String::new(),
    };

    let select_sql = format!(
        "SELECT to_jsonb(t) AS row_data FROM (SELECT * FROM \"{clean_table}\"{where_clause}{order_clause} LIMIT {limit} OFFSET {offset}) t;"
    );
    let select_stmt =
        Statement::from_sql_and_values(state.db.get_database_backend(), &select_sql, params);
    let rows_data = state
        .db
        .query_all(select_stmt)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let rows = rows_data
        .into_iter()
        .filter_map(|r| r.try_get::<serde_json::Value>("", "row_data").ok())
        .collect();

    Ok(Json(TableDataResponseDto {
        table_name: clean_table,
        columns,
        primary_keys,
        total_rows,
        page,
        limit,
        rows,
    }))
}

pub async fn delete_row(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(table): Path<String>,
    Json(payload): Json<DeleteRowDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let clean_table = sanitize_ident(&table)?;
    let clean_pk_col = sanitize_ident(&payload.pk_column)?;
    let val_str = pk_value_to_string(&payload.pk_value)?;

    let del_sql = format!("DELETE FROM \"{clean_table}\" WHERE \"{clean_pk_col}\"::text = $1;");
    let stmt = Statement::from_sql_and_values(
        state.db.get_database_backend(),
        &del_sql,
        vec![val_str.into()],
    );

    let res = state
        .db
        .execute(stmt)
        .await
        .map_err(|e| AppError::BadRequest(format!("Silme hatası: {e}")))?;

    Ok(Json(serde_json::json!({
        "message": "Satır silindi.",
        "affected_rows": res.rows_affected()
    })))
}

pub async fn update_row(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(table): Path<String>,
    Json(payload): Json<UpdateRowDto>,
) -> Result<Json<serde_json::Value>, AppError> {
    let clean_table = sanitize_ident(&table)?;
    let clean_pk_col = sanitize_ident(&payload.pk_column)?;
    let clean_update_col = sanitize_ident(&payload.update_column)?;
    let pk_val_str = pk_value_to_string(&payload.pk_value)?;

    let col_type_sql = "SELECT udt_name FROM information_schema.columns WHERE table_schema = 'public' AND table_name = $1 AND column_name = $2;";
    let col_type_stmt = Statement::from_sql_and_values(
        state.db.get_database_backend(),
        col_type_sql,
        vec![clean_table.clone().into(), clean_update_col.clone().into()],
    );
    let udt_name: String = state
        .db
        .query_one(col_type_stmt)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .and_then(|r| r.try_get::<String>("", "udt_name").ok())
        .ok_or_else(|| AppError::NotFound("Sütun bulunamadı.".into()))?;
    let clean_udt = sanitize_ident(&udt_name)?;

    let (update_sql, values) = if payload.new_value.is_null() {
        (
            format!(
                "UPDATE \"{clean_table}\" SET \"{clean_update_col}\" = NULL WHERE \"{clean_pk_col}\"::text = $1;"
            ),
            vec![pk_val_str.into()],
        )
    } else {
        let val_str = match &payload.new_value {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Bool(b) => b.to_string(),
            serde_json::Value::Number(n) => n.to_string(),
            other => other.to_string(),
        };
        (
            format!(
                "UPDATE \"{clean_table}\" SET \"{clean_update_col}\" = $1::\"{clean_udt}\" WHERE \"{clean_pk_col}\"::text = $2;"
            ),
            vec![val_str.into(), pk_val_str.into()],
        )
    };

    let stmt = Statement::from_sql_and_values(state.db.get_database_backend(), &update_sql, values);
    let res = state
        .db
        .execute(stmt)
        .await
        .map_err(|e| AppError::BadRequest(format!("Güncelleme hatası: {e}")))?;

    Ok(Json(serde_json::json!({
        "message": "Satır güncellendi.",
        "affected_rows": res.rows_affected()
    })))
}

fn pk_value_to_string(val: &serde_json::Value) -> Result<String, AppError> {
    match val {
        serde_json::Value::Number(n) => Ok(n.to_string()),
        serde_json::Value::String(s) => Ok(s.clone()),
        _ => Err(AppError::BadRequest(
            "Geçersiz birincil anahtar değeri.".into(),
        )),
    }
}
