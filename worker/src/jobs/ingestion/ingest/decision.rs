//! Saf alım karar motoru (I/O ve veritabanından bağımsız).
//!
//! Ayrıştırılan belge türüne, çıkarılan gün oranına ve doğrulama sinyallerine
//! göre `AutoApprove`, `NeedsReview`, `QueuedRetry` veya `Reject` kararı üretir.

use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};

use crate::domain::models::{MenuDatabase, ParsedDocumentPayload};
use crate::pipeline::{DateOrderResolution, ParseDiagnostics};
use crate::quality::{anomaly, cqs_validator};

/// Onay sırasında hedef belge türü zorlaması.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ApproveTarget {
    #[default]
    Auto,
    Menu,
    Pricing,
    Takeaway,
}

impl ApproveTarget {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "menu" | "menü" => Some(Self::Menu),
            "fiyat" | "pricing" => Some(Self::Pricing),
            "al_gotur" | "al-gotur" | "algotur" | "takeaway" => Some(Self::Takeaway),
            "auto" | "otomatik" => Some(Self::Auto),
            _ => None,
        }
    }
}

/// Alım karar motorunun girdisi.
pub struct GateInput<'a> {
    pub city_slug: &'a str,
    pub file_name: &'a str,
    pub is_deterministic_l0: bool,
    pub payload: &'a ParsedDocumentPayload,
    pub diag: &'a ParseDiagnostics,
}

/// Karar kapısı sonucu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionOutcome {
    AutoApprove {
        doc_type: &'static str,
        scope_month: Option<(i32, u32)>,
        summary: String,
    },
    NeedsReview {
        doc_type: &'static str,
        scope_month: Option<(i32, u32)>,
        summary: String,
    },
}

/// Ağ, oran sınırı veya geçici sağlayıcı hatalarını ayırt eder.
pub fn is_transient_error(err_msg: &str) -> bool {
    let lower = err_msg.to_lowercase();
    const PATTERNS: &[&str] = &[
        "429",
        "500",
        "502",
        "503",
        "504",
        "timeout",
        "timed out",
        "connection refused",
        "connection reset",
        "rate limit",
        "resource_exhausted",
        "quota",
        "temporarily unavailable",
        "overloaded",
    ];
    PATTERNS.iter().any(|p| lower.contains(p))
}

fn calendar_days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return 30;
    };
    let Some(next) = NaiveDate::from_ymd_opt(ny, nm, 1) else {
        return 30;
    };
    (next - first).num_days().max(28) as u32
}

fn pick_dominant_month(db: &MenuDatabase) -> Option<((i32, u32), usize)> {
    let mut counts: std::collections::HashMap<(i32, u32), usize> = std::collections::HashMap::new();
    for date_str in db.keys() {
        if let Ok(d) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
            *counts.entry((d.year(), d.month())).or_insert(0) += 1;
        }
    }
    counts.into_iter().max_by_key(|(_, c)| *c)
}

fn collect_valid_days_in_month(db: &MenuDatabase, scope: (i32, u32)) -> BTreeSet<NaiveDate> {
    let mut days = BTreeSet::new();
    for (date_str, day) in db {
        if let Ok(d) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
            && (d.year(), d.month()) == scope
        {
            let has_meal = !day.normal.breakfast.is_empty()
                || !day.normal.lunch.is_empty()
                || !day.normal.dinner.is_empty()
                || !day.colyak.breakfast.is_empty()
                || !day.colyak.lunch.is_empty()
                || !day.colyak.dinner.is_empty();
            if has_meal {
                days.insert(d);
            }
        }
    }
    days
}

pub fn format_month_tr(scope: (i32, u32)) -> String {
    let name = match scope.1 {
        1 => "Ocak",
        2 => "Şubat",
        3 => "Mart",
        4 => "Nisan",
        5 => "Mayıs",
        6 => "Haziran",
        7 => "Temmuz",
        8 => "Ağustos",
        9 => "Eylül",
        10 => "Ekim",
        11 => "Kasım",
        12 => "Aralık",
        _ => "Bilinmeyen",
    };
    format!("{name} {}", scope.0)
}

fn has_diag_anomalies(diag: &ParseDiagnostics) -> bool {
    matches!(diag.date_order, Some(DateOrderResolution::Conflict(_)))
        || !diag.date_raw_mismatches.is_empty()
        || diag.orientation_uncertain
}

fn evaluate_daily_menu(
    city_slug: &str,
    is_deterministic_l0: bool,
    db: &MenuDatabase,
    diag: &ParseDiagnostics,
) -> DecisionOutcome {
    let Some((scope, _)) = pick_dominant_month(db) else {
        return DecisionOutcome::NeedsReview {
            doc_type: "daily_menu",
            scope_month: None,
            summary: format!("{city_slug} belgesinde geçerli menü günü bulunamadı."),
        };
    };

    let expected_days = calendar_days_in_month(scope.0, scope.1) as usize;
    let valid_days = collect_valid_days_in_month(db, scope);
    let found_days = valid_days.len();
    let ratio = if expected_days == 0 {
        0.0
    } else {
        found_days as f64 / expected_days as f64
    };
    let month_label = format_month_tr(scope);

    let span_gaps = match (valid_days.first(), valid_days.last()) {
        (Some(first), Some(last)) => {
            let span = (*last - *first).num_days().max(0) as usize + 1;
            span.saturating_sub(found_days)
        }
        _ => expected_days,
    };

    let has_date_conflict = matches!(diag.date_order, Some(DateOrderResolution::Conflict(_)));
    let has_anomalies = has_diag_anomalies(diag);

    let mut low_dict_days = 0usize;
    let mut anomalous_days = 0usize;
    let mut shifted_or_empty_items = 0usize;
    let mut excessive_meal_items = 0usize;
    let mut invalid_dates = 0usize;

    for (date_str, day) in db {
        if !cqs_validator::validate_date_range(date_str) {
            invalid_dates += 1;
        }
        let trust = cqs_validator::calculate_trust_score(day);
        if trust.trust_score < 30 {
            low_dict_days += 1;
        }
        let mut day_texts: Vec<&str> = Vec::new();
        for meal in [
            &day.normal.breakfast,
            &day.normal.lunch,
            &day.normal.dinner,
            &day.colyak.breakfast,
            &day.colyak.lunch,
            &day.colyak.dinner,
        ] {
            if !cqs_validator::validate_meal_item_count(meal.len()) {
                excessive_meal_items += 1;
            }
            for item in meal {
                for alt in &item.alternatives {
                    if cqs_validator::validate_item_name(&alt.name).is_none() {
                        shifted_or_empty_items += 1;
                    }
                    day_texts.push(alt.name.as_str());
                }
            }
        }
        if !day_texts.is_empty() {
            let combined = day_texts.join(" ");
            if matches!(anomaly::evaluate_menu_anomaly(&combined), Some(check) if check.is_anomalous)
            {
                anomalous_days += 1;
            }
        }
    }

    let menu_anomalous = anomalous_days > 0;

    let too_many_low_dict = low_dict_days > (db.len() / 5).max(1);
    let has_content_issues = too_many_low_dict
        || menu_anomalous
        || shifted_or_empty_items > 0
        || excessive_meal_items > 0
        || invalid_dates > 0;

    // L0 deterministik (Excel / Dijital PDF) için >=%85, L2 görsel için >=%90
    // veya yurt açılış / yarı aylık dönemler için kopuksuz ardışık >=14 gün + 0 anomali.
    let auto_threshold = if is_deterministic_l0 { 0.85 } else { 0.90 };
    let clean_contiguous_period = found_days >= 14 && span_gaps == 0;

    if !has_anomalies && !has_content_issues && (ratio >= auto_threshold || clean_contiguous_period)
    {
        return DecisionOutcome::AutoApprove {
            doc_type: "daily_menu",
            scope_month: Some(scope),
            summary: format!(
                "{city_slug} {month_label} menüsünde {found_days}/{expected_days} gün temiz okundu ve yayına alındı."
            ),
        };
    }

    let mut reason_parts = Vec::new();
    if span_gaps > 0 {
        reason_parts.push(format!("tarih aralığında {span_gaps} gün eksik veya kopuk"));
    } else if found_days < 14 {
        reason_parts.push(format!("yalnızca {found_days} gün okunabildi"));
    }
    if invalid_dates > 0 {
        reason_parts.push(format!("{invalid_dates} geçersiz tarih var"));
    }
    if has_date_conflict {
        reason_parts.push("tarih sırası çelişkili görünüyor".to_string());
    }
    if !diag.date_raw_mismatches.is_empty() {
        reason_parts.push(format!(
            "{} tarihte gün/ay uyuşmazlığı var",
            diag.date_raw_mismatches.len()
        ));
    }
    if too_many_low_dict {
        reason_parts.push(format!(
            "{low_dict_days} günde yemek adları bilinen yemeklerle zayıf eşleşiyor"
        ));
    }
    if menu_anomalous {
        reason_parts.push(format!(
            "{anomalous_days} günde yemek metni alışılmış menülerden sapıyor"
        ));
    }
    if shifted_or_empty_items > 0 {
        reason_parts.push(format!(
            "{shifted_or_empty_items} hücrede kaymış veya bozuk yemek adı var"
        ));
    }
    if excessive_meal_items > 0 {
        reason_parts.push(format!(
            "{excessive_meal_items} öğünde olağandışı sayıda kalem birikmiş"
        ));
    }
    if diag.orientation_uncertain {
        reason_parts.push("sayfa yönü kesin doğrulanamadı".to_string());
    }

    let detail = if reason_parts.is_empty() {
        "onay gerekiyor".to_string()
    } else {
        reason_parts.join(", ")
    };

    DecisionOutcome::NeedsReview {
        doc_type: "daily_menu",
        scope_month: Some(scope),
        summary: format!(
            "{city_slug} {month_label} menüsünde {found_days}/{expected_days} gün okundu ({detail})."
        ),
    }
}

/// Ayrıştırılmış belge için sade Türkçe teşhisle karar üretir.
///
/// Sıkıntı (anomali, eksik/boş veri veya kopuk tarih aralığı) yoksa tüm belge
/// türleri (günlük menü, al-götür, fiyat panosu, karma) doğrudan yayına alınır.
pub fn evaluate_submission(input: &GateInput<'_>) -> DecisionOutcome {
    let has_anomalies = has_diag_anomalies(input.diag);

    match input.payload {
        ParsedDocumentPayload::DailyMenu(db) => {
            evaluate_daily_menu(input.city_slug, input.is_deterministic_l0, db, input.diag)
        }
        ParsedDocumentPayload::Takeaway(data) => {
            let pkg_count = data.packages.len();
            let slot_count: usize = data.packages.iter().map(|p| p.slots.len()).sum();
            let valid = pkg_count > 0 && slot_count > 0 && !has_anomalies;
            if valid {
                DecisionOutcome::AutoApprove {
                    doc_type: "takeaway",
                    scope_month: None,
                    summary: format!(
                        "{} Al-Götür belgesinden {pkg_count} paket ve {slot_count} seçim grubu temiz okundu ve yayına alındı.",
                        input.city_slug
                    ),
                }
            } else {
                DecisionOutcome::NeedsReview {
                    doc_type: "takeaway",
                    scope_month: None,
                    summary: format!(
                        "{} Al-Götür belgesi eksik veya hatalı görünüyor ({pkg_count} paket, {slot_count} seçim grubu).",
                        input.city_slug
                    ),
                }
            }
        }
        ParsedDocumentPayload::OfficialPricing(data) => {
            let item_count = data.items.len();
            let max_reasonable = sea_orm::prelude::Decimal::from(2000);
            let bad_price_count = data
                .items
                .iter()
                .filter(|it| {
                    it.category_name.trim().is_empty()
                        || it.price <= sea_orm::prelude::Decimal::ZERO
                        || it.price > max_reasonable
                })
                .count();
            if item_count > 0 && bad_price_count == 0 && !has_anomalies {
                DecisionOutcome::AutoApprove {
                    doc_type: "pricing",
                    scope_month: None,
                    summary: format!(
                        "{} fiyat listesi belgesinden {item_count} kalem temiz okundu ve yayına alındı.",
                        input.city_slug
                    ),
                }
            } else {
                DecisionOutcome::NeedsReview {
                    doc_type: "pricing",
                    scope_month: None,
                    summary: format!(
                        "{} fiyat listesinde inceleme gerekiyor ({item_count} kalem, {bad_price_count} geçersiz veya olağandışı fiyat).",
                        input.city_slug
                    ),
                }
            }
        }
        ParsedDocumentPayload::Compound {
            menu,
            takeaway,
            pricing,
        } => {
            let mut parts = Vec::new();
            let mut scope_month = None;
            let mut issues = Vec::new();

            if let Some(db) = menu {
                match evaluate_daily_menu(
                    input.city_slug,
                    input.is_deterministic_l0,
                    db,
                    input.diag,
                ) {
                    DecisionOutcome::AutoApprove {
                        scope_month: sm, ..
                    } => {
                        scope_month = sm;
                        parts.push(format!("{} gün menü", db.len()));
                    }
                    DecisionOutcome::NeedsReview {
                        scope_month: sm,
                        summary,
                        ..
                    } => {
                        scope_month = sm;
                        parts.push(format!("{} gün menü", db.len()));
                        issues.push(summary);
                    }
                }
            }
            if let Some(tw) = takeaway {
                let slots: usize = tw.packages.iter().map(|p| p.slots.len()).sum();
                parts.push(format!("{} al-götür paketi", tw.packages.len()));
                if tw.packages.is_empty() || slots == 0 {
                    issues.push("al-götür paket içeriği boş".to_string());
                }
            }
            if let Some(pr) = pricing {
                parts.push(format!("{} fiyat kalemi", pr.items.len()));
                if pr.items.is_empty()
                    || pr
                        .items
                        .iter()
                        .any(|it| it.price <= sea_orm::prelude::Decimal::ZERO)
                {
                    issues.push("fiyat kalemleri eksik veya sıfır".to_string());
                }
            }

            if !has_anomalies && !parts.is_empty() && issues.is_empty() {
                DecisionOutcome::AutoApprove {
                    doc_type: "compound",
                    scope_month,
                    summary: format!(
                        "{} ({}) karma belgesinden {} temiz okundu ve yayına alındı.",
                        input.city_slug,
                        input.file_name,
                        parts.join(", ")
                    ),
                }
            } else {
                let detail = if issues.is_empty() {
                    "anomali tespit edildi".to_string()
                } else {
                    issues.join("; ")
                };
                DecisionOutcome::NeedsReview {
                    doc_type: "compound",
                    scope_month,
                    summary: format!(
                        "{} ({}) karma belgesinde inceleme gerekiyor ({detail}).",
                        input.city_slug, input.file_name
                    ),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::{
        DailyMenu, DayData, MenuComponent, MenuItem, OfficialPricingData, PricingCategoryItem,
    };

    fn make_day(dish: &str) -> DayData {
        let items = [dish, "Beyaz Peynir", "Siyah Zeytin", "Çeyrek Ekmek", "Çay"];
        DayData {
            normal: DailyMenu {
                breakfast: items
                    .into_iter()
                    .map(|name| MenuItem {
                        takeaway_id: None,
                        alternatives: vec![MenuComponent {
                            name: name.to_string(),
                            amount: Some("100 g".to_string()),
                            calories: None,
                            category: None,
                        }],
                    })
                    .collect(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn make_single_item_day(text: &str) -> DayData {
        DayData {
            normal: DailyMenu {
                breakfast: vec![MenuItem {
                    takeaway_id: None,
                    alternatives: vec![MenuComponent {
                        name: text.to_string(),
                        amount: None,
                        calories: None,
                        category: None,
                    }],
                }],
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn auto_approves_clean_l0_menu_above_85_percent() {
        let mut db = MenuDatabase::new();
        for day in 1..=27 {
            db.insert(format!("2026-06-{day:02}"), make_day("Peynir"));
        }
        let payload = ParsedDocumentPayload::DailyMenu(db);
        let diag = ParseDiagnostics::default();
        let out = evaluate_submission(&GateInput {
            city_slug: "istanbul",
            file_name: "haziran.xlsx",
            is_deterministic_l0: true,
            payload: &payload,
            diag: &diag,
        });
        assert!(matches!(out, DecisionOutcome::AutoApprove { .. }));
    }

    #[test]
    fn auto_approves_clean_contiguous_half_month_menu() {
        let mut db = MenuDatabase::new();
        for day in 17..=30 {
            db.insert(format!("2026-09-{day:02}"), make_day("Mercimek Çorbası"));
        }
        let payload = ParsedDocumentPayload::DailyMenu(db);
        let diag = ParseDiagnostics::default();
        let out = evaluate_submission(&GateInput {
            city_slug: "bursa",
            file_name: "menu_bursa.pdf",
            is_deterministic_l0: false,
            payload: &payload,
            diag: &diag,
        });
        assert!(matches!(out, DecisionOutcome::AutoApprove { .. }));
    }

    #[test]
    fn sends_gapped_l2_menu_to_needs_review_in_plain_turkish() {
        let mut db = MenuDatabase::new();
        for day in 1..=10 {
            db.insert(format!("2026-04-{day:02}"), make_day("Mercimek Çorbası"));
        }
        for day in 14..=20 {
            db.insert(format!("2026-04-{day:02}"), make_day("Mercimek Çorbası"));
        }
        let payload = ParsedDocumentPayload::DailyMenu(db);
        let diag = ParseDiagnostics::default();
        let out = evaluate_submission(&GateInput {
            city_slug: "ankara",
            file_name: "nisan.jpg",
            is_deterministic_l0: false,
            payload: &payload,
            diag: &diag,
        });
        match out {
            DecisionOutcome::NeedsReview { summary, .. } => {
                assert!(summary.contains("17/30"));
                assert!(summary.contains("3 gün eksik"));
                assert!(!summary.contains("cosine") && !summary.contains("0."));
            }
            other => panic!("Beklenen NeedsReview, çıkan: {other:?}"),
        }
    }

    #[test]
    fn sends_single_line_announcement_day_to_needs_review() {
        let mut db = MenuDatabase::new();
        for day in 1..=27 {
            db.insert(format!("2026-06-{day:02}"), make_day("Mercimek Çorbası"));
        }
        db.insert(
            "2026-06-28".to_string(),
            make_single_item_day("Yemekhane saat 18:00'de kapanacaktır"),
        );
        let payload = ParsedDocumentPayload::DailyMenu(db);
        let diag = ParseDiagnostics::default();
        let out = evaluate_submission(&GateInput {
            city_slug: "ankara",
            file_name: "haziran.pdf",
            is_deterministic_l0: false,
            payload: &payload,
            diag: &diag,
        });
        match out {
            DecisionOutcome::NeedsReview { summary, .. } => {
                assert!(summary.contains("alışılmış menülerden sapıyor"));
            }
            other => panic!("Tek satırlık duyuru NeedsReview olmalıydı, çıkan: {other:?}"),
        }
    }

    #[test]
    fn clean_pricing_auto_approves() {
        let payload = ParsedDocumentPayload::OfficialPricing(OfficialPricingData {
            city_slug: Some("izmir".to_string()),
            academic_year: None,
            period_start: None,
            period_end: None,
            items: vec![PricingCategoryItem {
                meal_type: "breakfast".to_string(),
                category_name: "Çay".to_string(),
                portion_amount: Some("1 bardak".to_string()),
                price: sea_orm::prelude::Decimal::from(5),
            }],
        });
        let diag = ParseDiagnostics::default();
        let out = evaluate_submission(&GateInput {
            city_slug: "izmir",
            file_name: "fiyat.jpg",
            is_deterministic_l0: false,
            payload: &payload,
            diag: &diag,
        });
        assert!(matches!(
            out,
            DecisionOutcome::AutoApprove {
                doc_type: "pricing",
                ..
            }
        ));
    }
}
