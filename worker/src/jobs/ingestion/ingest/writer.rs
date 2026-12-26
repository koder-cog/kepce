//! Onaylı belgeleri (aylık menü, al-götür, fiyat listesi) canlı PostgreSQL
//! tablolarına yazan tek yazıcı katmanı.

use std::collections::HashSet;

use anyhow::{Context, Result};
use chrono::{Datelike, Local, NaiveDate};
use sea_orm::*;
use shared::entities::{
    cities, dishes, meal_category_prices, pricing_periods, takeaway_packages, takeaway_slot_items,
    takeaway_slots,
};

use crate::domain::models::{
    MenuDatabase, OfficialPricingData, ParsedDocumentPayload, TakeawayData,
};
use crate::jobs::ingestion::ingest::decision::ApproveTarget;

fn build_keep_set(db: &MenuDatabase) -> HashSet<(NaiveDate, String)> {
    let mut keep = HashSet::new();
    for (date_str, day) in db {
        let Ok(date) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") else {
            continue;
        };
        if !day.normal.breakfast.is_empty() || !day.colyak.breakfast.is_empty() {
            keep.insert((date, "breakfast".to_string()));
        }
        if !day.normal.lunch.is_empty() || !day.colyak.lunch.is_empty() {
            keep.insert((date, "lunch".to_string()));
        }
        if !day.normal.dinner.is_empty() || !day.colyak.dinner.is_empty() {
            keep.insert((date, "dinner".to_string()));
        }
    }
    keep
}

pub fn filter_to_scope(db: MenuDatabase, scope_month: (i32, u32)) -> (MenuDatabase, Vec<String>) {
    let mut kept = MenuDatabase::new();
    let mut dropped = Vec::new();
    for (date_str, day) in db {
        match NaiveDate::parse_from_str(&date_str, "%Y-%m-%d") {
            Ok(d) if (d.year(), d.month()) == scope_month => {
                kept.insert(date_str, day);
            }
            _ => dropped.push(date_str),
        }
    }
    (kept, dropped)
}

async fn resolve_city_id(db: &DatabaseConnection, city_slug: &str) -> Result<i32> {
    let city = cities::Entity::find()
        .filter(cities::Column::Slug.eq(city_slug))
        .one(db)
        .await?
        .with_context(|| format!("Şehir bulunamadı: {city_slug}"))?;
    Ok(city.id)
}

/// Kapsam içi aylık menüyü `menus` ve `menu_dishes` tablolarına yazar.
pub async fn write_scoped_menu(
    db: &DatabaseConnection,
    city_slug: &str,
    source_type: &str,
    file_db: MenuDatabase,
    scope_month: Option<(i32, u32)>,
    filename: &str,
) -> Result<usize> {
    let city_id = resolve_city_id(db, city_slug).await?;
    let (filtered, dropped) = match scope_month {
        Some(sm) => filter_to_scope(file_db, sm),
        None => (file_db, Vec::new()),
    };
    if !dropped.is_empty() {
        tracing::warn!(
            "{filename}: kapsam dışı {} tarih yazılmadan düşürüldü",
            dropped.len()
        );
    }

    let keep = build_keep_set(&filtered);
    let written_days = filtered.len();
    crate::pipeline::save_menu_database(db, city_id, source_type, filtered, city_slug).await?;

    if let Some((y, m)) = scope_month
        && let Some(month_start) = NaiveDate::from_ymd_opt(y, m, 1)
    {
        let scoped_meal_types: HashSet<String> = keep.iter().map(|(_, mt)| mt.clone()).collect();
        if let Err(e) = crate::jobs::ingestion::scraper::delete_out_of_scope_menus(
            db,
            city_id,
            "kepce-",
            month_start,
            &keep,
            Some(&scoped_meal_types),
        )
        .await
        {
            tracing::error!("{filename}: ay atomikliği temizliği başarısız: {e:?}");
        }
    }

    Ok(written_days)
}

/// Resmi kantin fiyat listesini `pricing_periods` ve `meal_category_prices` tablolarına yazar.
pub async fn write_official_pricing(
    db: &DatabaseConnection,
    city_slug: &str,
    pricing_data: &OfficialPricingData,
) -> Result<usize> {
    let now = Local::now().naive_local().date();
    let academic_year = if now.month() >= 9 {
        now.year()
    } else {
        now.year() - 1
    };

    let start_date = pricing_data
        .period_start
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(academic_year, 9, 1).unwrap_or(now));
    let end_date = pricing_data
        .period_end
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(academic_year + 1, 8, 31).unwrap_or(now));

    let period = match pricing_periods::Entity::find()
        .filter(pricing_periods::Column::CitySlug.eq(city_slug))
        .filter(pricing_periods::Column::PeriodStart.eq(start_date))
        .filter(pricing_periods::Column::PeriodEnd.eq(end_date))
        .one(db)
        .await?
    {
        Some(p) => p,
        None => {
            pricing_periods::ActiveModel {
                city_slug: Set(city_slug.to_string()),
                period_start: Set(start_date),
                period_end: Set(end_date),
                ..Default::default()
            }
            .insert(db)
            .await?
        }
    };

    let mut count = 0;
    for item in &pricing_data.items {
        let existing = meal_category_prices::Entity::find()
            .filter(meal_category_prices::Column::PricingPeriodId.eq(period.id))
            .filter(meal_category_prices::Column::MealType.eq(&item.meal_type))
            .filter(meal_category_prices::Column::CategoryName.eq(&item.category_name))
            .one(db)
            .await?;

        if let Some(mut active) = existing.map(|m| m.into_active_model()) {
            active.price = Set(item.price);
            active.portion_amount = Set(item.portion_amount.clone());
            active.update(db).await?;
        } else {
            meal_category_prices::ActiveModel {
                pricing_period_id: Set(period.id),
                meal_type: Set(item.meal_type.clone()),
                category_name: Set(item.category_name.clone()),
                portion_amount: Set(item.portion_amount.clone()),
                price: Set(item.price),
                ..Default::default()
            }
            .insert(db)
            .await?;
        }
        count += 1;
    }

    Ok(count)
}

/// Al-Götür paketlerini, slotlarını ve seçenek yemeklerini yazar.
pub async fn write_takeaway_data(
    db: &DatabaseConnection,
    city_slug: &str,
    takeaway_data: &TakeawayData,
) -> Result<usize> {
    let now = Local::now().naive_local().date();
    let default_year = if now.month() >= 9 {
        format!("{}-{}", now.year(), now.year() + 1)
    } else {
        format!("{}-{}", now.year() - 1, now.year())
    };
    let academic_year = takeaway_data
        .academic_year
        .as_deref()
        .unwrap_or(&default_year);

    let mut total_items = 0;
    for pkg_data in &takeaway_data.packages {
        let package = match takeaway_packages::Entity::find()
            .filter(takeaway_packages::Column::CitySlug.eq(city_slug))
            .filter(takeaway_packages::Column::PackageName.eq(&pkg_data.package_name))
            .filter(takeaway_packages::Column::AcademicYear.eq(academic_year))
            .one(db)
            .await?
        {
            Some(p) => p,
            None => {
                takeaway_packages::ActiveModel {
                    city_slug: Set(city_slug.to_string()),
                    package_name: Set(pkg_data.package_name.clone()),
                    academic_year: Set(academic_year.to_string()),
                    is_active: Set(true),
                    ..Default::default()
                }
                .insert(db)
                .await?
            }
        };

        for slot_data in &pkg_data.slots {
            let slot = match takeaway_slots::Entity::find()
                .filter(takeaway_slots::Column::PackageId.eq(package.id))
                .filter(takeaway_slots::Column::SlotIndex.eq(slot_data.slot_index))
                .one(db)
                .await?
            {
                Some(s) => s,
                None => {
                    takeaway_slots::ActiveModel {
                        package_id: Set(package.id),
                        slot_index: Set(slot_data.slot_index),
                        slot_title: Set(slot_data.slot_title.clone()),
                        is_required: Set(slot_data.is_required),
                        ..Default::default()
                    }
                    .insert(db)
                    .await?
                }
            };

            for item_data in &slot_data.items {
                let clean_name = item_data.dish_name.trim();
                if clean_name.is_empty() {
                    continue;
                }
                let dish = match dishes::Entity::find()
                    .filter(dishes::Column::Name.eq(clean_name))
                    .one(db)
                    .await?
                {
                    Some(d) => d,
                    None => {
                        dishes::ActiveModel {
                            name: Set(clean_name.to_string()),
                            ..Default::default()
                        }
                        .insert(db)
                        .await?
                    }
                };

                let exists = takeaway_slot_items::Entity::find()
                    .filter(takeaway_slot_items::Column::SlotId.eq(slot.id))
                    .filter(takeaway_slot_items::Column::DishId.eq(dish.id))
                    .one(db)
                    .await?;
                if exists.is_none() {
                    takeaway_slot_items::ActiveModel {
                        slot_id: Set(slot.id),
                        dish_id: Set(dish.id),
                        portion_override: Set(item_data.portion.clone()),
                        ..Default::default()
                    }
                    .insert(db)
                    .await?;
                }
                total_items += 1;
            }
        }
    }

    Ok(total_items)
}

/// Polimorfik belgeyi türüne ve hedef zorlamasına göre canlı tablolara yazar.
pub async fn write_payload(
    db: &DatabaseConnection,
    city_slug: &str,
    source_type: &str,
    payload: ParsedDocumentPayload,
    scope_month: Option<(i32, u32)>,
    target: ApproveTarget,
    filename: &str,
) -> Result<String> {
    match payload {
        ParsedDocumentPayload::DailyMenu(menu_db) => {
            let days =
                write_scoped_menu(db, city_slug, source_type, menu_db, scope_month, filename)
                    .await?;
            Ok(format!("{city_slug}: {days} günlük menü yayına alındı."))
        }
        ParsedDocumentPayload::OfficialPricing(pricing) => {
            let n = write_official_pricing(db, city_slug, &pricing).await?;
            Ok(format!("{city_slug}: {n} fiyat kalemi yayına alındı."))
        }
        ParsedDocumentPayload::Takeaway(takeaway) => {
            let n = write_takeaway_data(db, city_slug, &takeaway).await?;
            Ok(format!("{city_slug}: {n} al-götür ürünü yayına alındı."))
        }
        ParsedDocumentPayload::Compound {
            menu,
            takeaway,
            pricing,
        } => {
            let mut summary = Vec::new();
            if let Some(menu_db) = menu
                && matches!(target, ApproveTarget::Auto | ApproveTarget::Menu)
            {
                let days =
                    write_scoped_menu(db, city_slug, source_type, menu_db, scope_month, filename)
                        .await?;
                summary.push(format!("{days} gün menü"));
            }
            if let Some(tw) = takeaway
                && matches!(target, ApproveTarget::Auto | ApproveTarget::Takeaway)
            {
                let n = write_takeaway_data(db, city_slug, &tw).await?;
                summary.push(format!("{n} al-götür ürünü"));
            }
            if let Some(pr) = pricing
                && matches!(target, ApproveTarget::Auto | ApproveTarget::Pricing)
            {
                let n = write_official_pricing(db, city_slug, &pr).await?;
                summary.push(format!("{n} fiyat kalemi"));
            }
            Ok(format!(
                "{city_slug}: {} yayına alındı.",
                summary.join(", ")
            ))
        }
    }
}
