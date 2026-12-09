//! Kepçe Bot manuel yorum üretimi, aylık dışa aktarım ve içe aktarım rotaları.

use super::error::ModerationError;
use super::menu_ops::meal_type_str;
use crate::core::config::Config;
use crate::core::error::AppError;
use crate::core::extractors::auth::AdminUser;
use crate::core::extractors::validated::ValidatedJson;
use crate::modules::ingestion::bot_service::{BotError, BotService};
use crate::modules::moderation::dto::moderation::{
    BotExportMonthlyQuery, BotExportMonthlyResponseDto, BotGenerateRequestDto,
    BotGenerateResponseDto, InjectBotCommentEntryDto, InjectBotCommentsDto,
    InjectBotCommentsResponseDto,
};
use axum::{
    Json, Router,
    extract::{Query, State},
    routing::{get, post},
};
use chrono::NaiveDate;
use sea_orm::*;
use serde_json::json;
use shared::entities::{
    cities, dish_aliases, menu_dishes, menus, prelude::*, sea_orm_active_enums::MenuStatusEnum,
};
use std::collections::BTreeMap;
use std::sync::Arc;

pub fn router() -> Router<crate::core::config::AppState> {
    Router::new()
        .route("/bot/generate", post(generate_bot_comment))
        .route("/bot/export-monthly", get(export_monthly_menu_for_bot))
        .route("/bot/inject", post(inject_bot_comments))
}

impl From<BotError> for AppError {
    fn from(err: BotError) -> Self {
        match err {
            BotError::NetworkError(e) => {
                tracing::error!("Bot ağ hatası: {}", e);
                AppError::Internal("AI yorum üretilemedi".to_string())
            }
            BotError::ApiError(e) => {
                tracing::error!("Bot API hatası: {}", e);
                AppError::Internal("AI yorum üretilemedi".to_string())
            }
        }
    }
}

async fn generate_bot_comment(
    State(config): State<Arc<Config>>,
    _admin: AdminUser,
    ValidatedJson(payload): ValidatedJson<BotGenerateRequestDto>,
) -> Result<Json<BotGenerateResponseDto>, AppError> {
    let api_key = config
        .gemini_api_key
        .as_deref()
        .ok_or_else(|| AppError::Internal("AI servisi yapılandırılmamış".to_string()))?;

    let client = reqwest::Client::new();
    let context = format!(
        "Yemek: {}\nSentiment: {}",
        payload.dish_name, payload.sentiment
    );
    let generated = BotService::generate_ai_comment(
        &client,
        api_key,
        &config.gemini_model,
        &config.bot_directive,
        &context,
    )
    .await?;

    Ok(Json(BotGenerateResponseDto {
        generated_comment: generated,
    }))
}

async fn export_monthly_menu_for_bot(
    State(db): State<DatabaseConnection>,
    State(config): State<Arc<Config>>,
    _admin: AdminUser,
    Query(query): Query<BotExportMonthlyQuery>,
) -> Result<Json<BotExportMonthlyResponseDto>, AppError> {
    let menu_text = export_monthly_menu_op(&db, &query.city_slug, &query.month).await?;
    let schema: serde_json::Value = serde_json::from_str(BotService::BOT_OUTPUT_SCHEMA)
        .map_err(|e| AppError::Internal(format!("Bot şeması çözümlenemedi: {}", e)))?;

    let directive = config.bot_directive.clone();
    let menu_data = menu_text.trim().to_string();
    let prompt = format!("{directive}\n\n{menu_data}");

    Ok(Json(BotExportMonthlyResponseDto {
        directive,
        menu_data,
        prompt,
        schema,
    }))
}

async fn inject_bot_comments(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    ValidatedJson(payload): ValidatedJson<InjectBotCommentsDto>,
) -> Result<Json<InjectBotCommentsResponseDto>, AppError> {
    let updated = inject_bot_comments_op(&db, &payload.city_slug, &payload.comments).await?;
    Ok(Json(InjectBotCommentsResponseDto {
        updated_count: updated,
    }))
}

fn parse_month_range(month: &str) -> Result<(NaiveDate, NaiveDate), ModerationError> {
    let parts: Vec<&str> = month.split('-').collect();
    if parts.len() != 2 {
        return Err(ModerationError::InvalidMonth(month.to_string()));
    }
    let year: i32 = parts[0]
        .parse()
        .map_err(|_| ModerationError::InvalidMonth(month.to_string()))?;
    let mon: u32 = parts[1]
        .parse()
        .map_err(|_| ModerationError::InvalidMonth(month.to_string()))?;
    let start = NaiveDate::from_ymd_opt(year, mon, 1)
        .ok_or_else(|| ModerationError::InvalidMonth(month.to_string()))?;
    let (next_y, next_m) = if mon == 12 {
        (year + 1, 1)
    } else {
        (year, mon + 1)
    };
    let end = NaiveDate::from_ymd_opt(next_y, next_m, 1)
        .ok_or_else(|| ModerationError::InvalidMonth(month.to_string()))?;
    Ok((start, end))
}

fn parse_bot_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(d);
    }
    const TR_MONTHS: [&str; 12] = [
        "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
        "Kasım", "Aralık",
    ];
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() == 3 {
        let day: u32 = parts[0].parse().ok()?;
        let month_idx = TR_MONTHS
            .iter()
            .position(|m| m.eq_ignore_ascii_case(parts[1]))?;
        let year: i32 = parts[2].parse().ok()?;
        return NaiveDate::from_ymd_opt(year, (month_idx + 1) as u32, day);
    }
    None
}

async fn export_monthly_menu_op(
    db: &DatabaseConnection,
    city_slug: &str,
    month: &str,
) -> Result<String, ModerationError> {
    let city = Cities::find()
        .filter(cities::Column::Slug.eq(city_slug))
        .one(db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::CityNotFound)?;

    let (start, end) = parse_month_range(month)?;

    let menus_list = Menus::find()
        .filter(menus::Column::CityId.eq(city.id))
        .filter(menus::Column::ServeDate.gte(start))
        .filter(menus::Column::ServeDate.lt(end))
        .filter(menus::Column::Status.eq(MenuStatusEnum::Approved))
        .order_by_asc(menus::Column::ServeDate)
        .order_by_asc(menus::Column::MealType)
        .all(db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    if menus_list.is_empty() {
        return Err(ModerationError::NoMenusForMonth);
    }

    let menu_dishes_groups = menus_list
        .load_many(
            menu_dishes::Entity::find().order_by_asc(menu_dishes::Column::OrderIndex),
            db,
        )
        .await
        .map_err(ModerationError::DatabaseError)?;

    let flat_menu_dishes: Vec<menu_dishes::Model> =
        menu_dishes_groups.iter().flatten().cloned().collect();
    let dish_aliases_opts = flat_menu_dishes
        .load_one(dish_aliases::Entity, db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    let mut text = format!("Şehir: {}\n", city.name);
    let mut alias_idx = 0usize;
    let mut last_date: Option<NaiveDate> = None;

    for (i, menu) in menus_list.iter().enumerate() {
        let mut slot_dishes: BTreeMap<i32, Vec<String>> = BTreeMap::new();

        for md in &menu_dishes_groups[i] {
            let alias_opt = &dish_aliases_opts[alias_idx];
            alias_idx += 1;
            if !md.package_name.is_empty() && md.package_name != "NORMAL" {
                continue;
            }
            if let Some(alias) = alias_opt {
                if shared::domain::quality::content_guard::ContentGuard::is_junk_dish_text(
                    &alias.name,
                ) {
                    continue;
                }
                slot_dishes
                    .entry(md.order_index)
                    .or_default()
                    .push(alias.name.clone());
            }
        }

        let meal_lines: Vec<String> = slot_dishes
            .into_values()
            .filter(|names| !names.is_empty())
            .map(|names| format!("- {}\n", names.join(" ya da ")))
            .collect();

        if !meal_lines.is_empty() {
            if last_date != Some(menu.serve_date) {
                let header =
                    shared::domain::calendar::format_bot_day_header(menu.serve_date, city_slug);
                text.push_str(&format!("\n{header}\n"));
                last_date = Some(menu.serve_date);
            }
            let label = match meal_type_str(&menu.meal_type) {
                "breakfast" => "Kahvaltı",
                "lunch" => "Öğle Yemeği",
                _ => "Akşam Yemeği",
            };
            text.push_str(&format!("{label}:\n"));
            for line in meal_lines {
                text.push_str(&line);
            }
        }
    }

    Ok(text)
}

async fn inject_bot_comments_op(
    db: &DatabaseConnection,
    city_slug: &str,
    comments: &[InjectBotCommentEntryDto],
) -> Result<usize, ModerationError> {
    let city = Cities::find()
        .filter(cities::Column::Slug.eq(city_slug))
        .one(db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::CityNotFound)?;

    let txn = db.begin().await.map_err(ModerationError::DatabaseError)?;
    let mut updated: usize = 0;

    for c in comments {
        let date = parse_bot_date(&c.date)
            .ok_or_else(|| ModerationError::DateParseError(c.date.clone()))?;

        let day_menus = Menus::find()
            .filter(menus::Column::CityId.eq(city.id))
            .filter(menus::Column::ServeDate.eq(date))
            .all(&txn)
            .await
            .map_err(ModerationError::DatabaseError)?;

        for m in day_menus {
            let commentary_json = json!({ "yorum": c.commentary }).to_string();
            let active = menus::ActiveModel {
                id: Set(m.id),
                bot_commentary: Set(Some(commentary_json)),
                ..Default::default()
            };
            active
                .update(&txn)
                .await
                .map_err(ModerationError::DatabaseError)?;
            updated += 1;
        }
    }

    txn.commit().await.map_err(ModerationError::DatabaseError)?;
    Ok(updated)
}
