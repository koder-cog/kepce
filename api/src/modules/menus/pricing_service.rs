use sea_orm::{DatabaseConnection, EntityTrait, ModelTrait};
use serde::Deserialize;
use shared::entities::prelude::*;
use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

#[derive(Debug, Deserialize, Clone)]
pub struct PriceInfo {
    pub amount: String,
    pub price: f32,
}

#[derive(Debug, Deserialize, Clone, Default)]
pub struct MealPricing {
    #[serde(default)]
    pub items: HashMap<String, PriceInfo>,
    #[serde(default)]
    pub categories: HashMap<String, PriceInfo>,
}

#[derive(Debug, Deserialize, Clone, Default)]
pub struct PeriodPricing {
    pub period_start: chrono::NaiveDate,
    pub period_end: chrono::NaiveDate,
    #[serde(default)]
    pub breakfast: Option<MealPricing>,
    #[serde(default)]
    pub lunch: Option<MealPricing>,
    #[serde(default)]
    pub dinner: Option<MealPricing>,
}

/// Şehir adı → o şehre ait tüm dönem fiyatlandırmaları (kronolojik sıralı).
/// `load_pricing_from_db()` çağrıldığında `pricing_periods` ve
/// `meal_category_prices` tablolarındaki tüm dönemler hafızaya alınır.
static PRICING_CACHE: LazyLock<RwLock<HashMap<String, Vec<PeriodPricing>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Veritabanındaki `pricing_periods` ve `meal_category_prices` tablolarındaki tüm fiyat dönemlerini yükler.
pub async fn load_pricing_from_db(db: &DatabaseConnection) -> Result<(), anyhow::Error> {
    tracing::info!("Tüm fiyat dönemleri veritabanından yükleniyor...");

    let periods = PricingPeriods::find().all(db).await?;
    let mut cache: HashMap<String, Vec<PeriodPricing>> = HashMap::new();

    for period in periods {
        let prices = period.find_related(MealCategoryPrices).all(db).await?;

        let mut breakfast = MealPricing::default();
        let mut lunch = MealPricing::default();
        let mut dinner = MealPricing::default();

        for p in prices {
            let parsed_price = p.price.to_string().parse::<f32>().unwrap_or(0.0);
            let info = PriceInfo {
                amount: p.portion_amount.unwrap_or_else(|| "-".to_string()),
                price: parsed_price,
            };

            let target_meal = match p.meal_type.as_str() {
                "breakfast" => &mut breakfast,
                "lunch" => &mut lunch,
                "dinner" => &mut dinner,
                _ => continue,
            };

            // Büyük harfli isim kategorilere/ögelere eklenir
            let key = p.category_name.to_uppercase();
            target_meal.categories.insert(key.clone(), info.clone());
            target_meal.items.insert(key, info);
        }

        let period_pricing = PeriodPricing {
            period_start: period.period_start,
            period_end: period.period_end,
            breakfast: Some(breakfast),
            lunch: Some(lunch),
            dinner: Some(dinner),
        };

        tracing::info!(
            "Fiyat dönemi yüklendi: {} ({} → {})",
            period.city_slug,
            period_pricing.period_start,
            period_pricing.period_end
        );

        cache
            .entry(period.city_slug)
            .or_default()
            .push(period_pricing);
    }

    // Dönemleri başlangıç tarihine göre sırala
    for period_list in cache.values_mut() {
        period_list.sort_by_key(|p| p.period_start);
    }

    if cache.is_empty() {
        tracing::warn!("Veritabanında herhangi bir fiyat dönemi bulunamadı.");
    }

    if let Ok(mut c) = PRICING_CACHE.write() {
        *c = cache;
    }

    Ok(())
}

/// Verilen tarihin nöbetçi yurt / tatil (off-season) dönemi olup olmadığını kontrol eder.
/// - Temmuz ve Ağustos ayları her yıl istisnasız off-season'dır.
/// - Eylül ayında GSB KYK standart açılış gününe kadar (15 Eylül'e en yakın Pazartesi) nöbetçi yurt düzeni sürer.
pub fn is_off_season_date(date: chrono::NaiveDate) -> bool {
    use chrono::Datelike;
    let month = date.month();
    if month == 7 || month == 8 {
        return true;
    }
    if month == 9 {
        let year = date.year();
        let open_day = match year {
            2024 => 16,
            2025 => 15,
            2026 => 14,
            2027 => 13,
            2028 => 11,
            2029 => 17,
            2030 => 16,
            _ => {
                if let Some(sept15) = chrono::NaiveDate::from_ymd_opt(year, 9, 15) {
                    let weekday = sept15.weekday().num_days_from_monday(); // 0=Pazartesi, 6=Pazar
                    let diff: i32 = match weekday {
                        0 => 0,
                        1 => -1,
                        2 => -2,
                        3 => -3,
                        4 => -4,
                        5 => 2,
                        6 => 1,
                        _ => 0,
                    };
                    (15 + diff) as u32
                } else {
                    15
                }
            }
        };
        return date.day() < open_day;
    }
    false
}

/// Belirtilen şehir, tarih ve öğün tipi için fiyat bilgisini döndürür.
/// Sezon dışı (off-season: Temmuz, Ağustos, Eylül açılış öncesi) veya tanımlı bir
/// fiyat dönemi dışındaki tarihlerde kesinlikle `None` döner.
pub fn get_pricing_info_for_city(
    city: &str,
    serve_date: Option<chrono::NaiveDate>,
    meal_type: &str,
    category: Option<&str>,
    name: &str,
) -> Option<PriceInfo> {
    let target_date = serve_date.unwrap_or_else(crate::core::utils::time::istanbul_today);

    // Sezon dışı / nöbetçi yurt döneminde fiyat gösterilmez
    if is_off_season_date(target_date) {
        return None;
    }

    if let Ok(cache) = PRICING_CACHE.read() {
        // İlgili şehri bul; fiyat tarifesi yalnızca o şehir için açıkça tanımlanmışsa geçerlidir (çapraz sızıntı engeli)
        let period_list = cache.get(city);

        if let Some(periods) = period_list {
            // Hedef tarihi kapsayan tam dönem aranır.
            // Süresi dolmuş veya henüz başlamamış dönemlerin fiyatları asla sızdırılmaz (periods.last fallback'i yoktur).
            let matched_pricing = periods
                .iter()
                .find(|p| target_date >= p.period_start && target_date <= p.period_end);

            if let Some(pricing) = matched_pricing {
                let meal_pricing = match meal_type {
                    "breakfast" => pricing.breakfast.as_ref(),
                    "lunch" => pricing.lunch.as_ref(),
                    "dinner" => pricing.dinner.as_ref(),
                    _ => None,
                };

                if let Some(mp) = meal_pricing {
                    let upper_name = name.to_uppercase();
                    // 1. Try exact item match
                    if let Some(info) = mp.items.get(&upper_name) {
                        return Some(info.clone());
                    }

                    // 2. Try explicit category match
                    if let Some(cat) = category {
                        let upper_cat = cat.to_uppercase();
                        if let Some(info) = mp.categories.get(&upper_cat) {
                            return Some(info.clone());
                        }
                    }

                    // 3. Fallback to dynamic rule-based categorizer
                    if let Some(detected_cat) =
                        shared::domain::menu::categorizer::categorize_dish(name)
                    {
                        let upper_detected = detected_cat.to_uppercase();
                        if let Some(info) = mp.categories.get(&upper_detected) {
                            return Some(info.clone());
                        }
                    }
                }
            }
        }
    }
    None
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct CategoryPriceItemDto {
    pub category_name: String,
    pub portion_amount: Option<String>,
    pub price: f32,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct CityPricingResponseDto {
    pub city_slug: String,
    pub period_start: chrono::NaiveDate,
    pub period_end: chrono::NaiveDate,
    pub is_off_season: bool,
    pub breakfast: Vec<CategoryPriceItemDto>,
    pub dinner: Vec<CategoryPriceItemDto>,
    pub lunch: Vec<CategoryPriceItemDto>,
}

/// Belirtilen şehre ait aktif dönem tavan fiyat tarifesini döndürür (`PRICING_CACHE` öncelikli).
pub async fn get_city_pricing(
    db: &DatabaseConnection,
    city_slug: &str,
    target_date: Option<chrono::NaiveDate>,
) -> Result<Option<CityPricingResponseDto>, anyhow::Error> {
    use sea_orm::{ColumnTrait, QueryFilter, QueryOrder};
    use shared::entities::pricing_periods;

    let date = target_date.unwrap_or_else(crate::core::utils::time::istanbul_today);
    let off_season = is_off_season_date(date);

    let map_meal = |meal_opt: &Option<MealPricing>| -> Vec<CategoryPriceItemDto> {
        let mut list: Vec<CategoryPriceItemDto> = meal_opt
            .as_ref()
            .map(|m| {
                m.categories
                    .iter()
                    .map(|(k, v)| CategoryPriceItemDto {
                        category_name: k.clone(),
                        portion_amount: if v.amount == "-" {
                            None
                        } else {
                            Some(v.amount.clone())
                        },
                        price: v.price,
                    })
                    .collect()
            })
            .unwrap_or_default();
        list.sort_by(|a, b| a.category_name.cmp(&b.category_name));
        list
    };

    if let Ok(cache) = PRICING_CACHE.read()
        && let Some(periods) = cache.get(city_slug)
        && !periods.is_empty()
    {
        let matched = periods
            .iter()
            .rev()
            .find(|p| date >= p.period_start && date <= p.period_end)
            .or_else(|| periods.last());

        if let Some(p) = matched {
            return Ok(Some(CityPricingResponseDto {
                city_slug: city_slug.to_string(),
                period_start: p.period_start,
                period_end: p.period_end,
                is_off_season: off_season,
                breakfast: map_meal(&p.breakfast),
                dinner: map_meal(&p.dinner),
                lunch: map_meal(&p.lunch),
            }));
        }
    }

    let periods = PricingPeriods::find()
        .filter(pricing_periods::Column::CitySlug.eq(city_slug))
        .order_by_asc(pricing_periods::Column::PeriodStart)
        .all(db)
        .await?;

    let matched_period = periods
        .iter()
        .rev()
        .find(|p| date >= p.period_start && date <= p.period_end)
        .or_else(|| periods.last());

    let period = match matched_period {
        Some(p) => p,
        None => return Ok(None),
    };

    let prices = period.find_related(MealCategoryPrices).all(db).await?;

    let mut breakfast = Vec::new();
    let mut dinner = Vec::new();
    let mut lunch = Vec::new();

    for p in prices {
        let price_f32 = p.price.to_string().parse::<f32>().unwrap_or(0.0);
        let item = CategoryPriceItemDto {
            category_name: p.category_name,
            portion_amount: p.portion_amount,
            price: price_f32,
        };
        match p.meal_type.as_str() {
            "breakfast" => breakfast.push(item),
            "dinner" => dinner.push(item),
            "lunch" => lunch.push(item),
            _ => dinner.push(item),
        }
    }

    breakfast.sort_by(|a, b| a.category_name.cmp(&b.category_name));
    dinner.sort_by(|a, b| a.category_name.cmp(&b.category_name));
    lunch.sort_by(|a, b| a.category_name.cmp(&b.category_name));

    Ok(Some(CityPricingResponseDto {
        city_slug: city_slug.to_string(),
        period_start: period.period_start,
        period_end: period.period_end,
        is_off_season: off_season,
        breakfast,
        dinner,
        lunch,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn test_is_off_season_date() {
        // Temmuz ve Ağustos her yıl off-season
        assert!(is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 7, 1).unwrap()
        ));
        assert!(is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 7, 31).unwrap()
        ));
        assert!(is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 8, 15).unwrap()
        ));
        assert!(is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 8, 31).unwrap()
        ));

        // 2026 Eylül: 14 Eylül Pazartesi açılış. Öncesi nöbetçi yurt (off-season), sonrası sezon içi
        assert!(is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()
        ));
        assert!(is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 9, 13).unwrap()
        ));
        assert!(!is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 9, 14).unwrap()
        ));
        assert!(!is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 9, 20).unwrap()
        ));

        // Normal sezon ayları
        assert!(!is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
        ));
        assert!(!is_off_season_date(
            NaiveDate::from_ymd_opt(2026, 5, 15).unwrap()
        ));
    }

    #[test]
    fn test_pricing_date_matching_and_off_season_exclusion() {
        let mut cache = HashMap::new();
        let mut dinner = MealPricing::default();
        dinner.categories.insert(
            "ANA YEMEK".to_string(),
            PriceInfo {
                amount: "200 g".to_string(),
                price: 50.0,
            },
        );

        // Yalnızca 2025-2026 tarifesi tanımlı
        let p1 = PeriodPricing {
            period_start: NaiveDate::from_ymd_opt(2025, 9, 1).unwrap(),
            period_end: NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
            dinner: Some(dinner.clone()),
            ..Default::default()
        };

        cache.insert("istanbul".to_string(), vec![p1]);

        if let Ok(mut c) = PRICING_CACHE.write() {
            *c = cache;
        }

        // 1. Mayıs 2026 -> 2025-2026 tarifesi (50.0 TL)
        let may_price = get_pricing_info_for_city(
            "istanbul",
            Some(NaiveDate::from_ymd_opt(2026, 5, 15).unwrap()),
            "dinner",
            Some("ANA YEMEK"),
            "TAVUK SOTE",
        );
        assert!(may_price.is_some());
        assert_eq!(may_price.unwrap().price, 50.0);

        // 2. Temmuz 2026 -> Nöbetçi yurt / off-season, gizli (None)
        let july_price = get_pricing_info_for_city(
            "istanbul",
            Some(NaiveDate::from_ymd_opt(2026, 7, 10).unwrap()),
            "dinner",
            Some("ANA YEMEK"),
            "TAVUK SOTE",
        );
        assert!(july_price.is_none());

        // 3. 10 Eylül 2026 -> Eylül başı nöbetçi yurt / off-season (None)
        let early_sept_price = get_pricing_info_for_city(
            "istanbul",
            Some(NaiveDate::from_ymd_opt(2026, 9, 10).unwrap()),
            "dinner",
            Some("ANA YEMEK"),
            "TAVUK SOTE",
        );
        assert!(early_sept_price.is_none());

        // 4. 15 Eylül 2026 -> Sezon başladı ancak 2026-2027 dönemi DB'de yok; eski 2025-2026 sızmamalı! (None)
        let new_season_unannounced = get_pricing_info_for_city(
            "istanbul",
            Some(NaiveDate::from_ymd_opt(2026, 9, 15).unwrap()),
            "dinner",
            Some("ANA YEMEK"),
            "TAVUK SOTE",
        );
        assert!(new_season_unannounced.is_none());

        // 5. Başka şehir (Ankara) -> Kendi fiyat dönemi tanımlı değilse asla İstanbul fiyatı sızdırılmaz! (None)
        let ankara_price = get_pricing_info_for_city(
            "ankara",
            Some(NaiveDate::from_ymd_opt(2026, 5, 15).unwrap()),
            "dinner",
            Some("ANA YEMEK"),
            "TAVUK SOTE",
        );
        assert!(ankara_price.is_none());
    }

    #[test]
    fn test_city_pricing_response_dto_serialization() {
        let dto = CityPricingResponseDto {
            city_slug: "istanbul".to_string(),
            period_start: NaiveDate::from_ymd_opt(2025, 9, 1).unwrap(),
            period_end: NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
            is_off_season: false,
            breakfast: vec![CategoryPriceItemDto {
                category_name: "TOST".to_string(),
                portion_amount: Some("1 adet".to_string()),
                price: 45.0,
            }],
            dinner: vec![CategoryPriceItemDto {
                category_name: "ÇORBA".to_string(),
                portion_amount: Some("250 ml".to_string()),
                price: 25.0,
            }],
            lunch: vec![],
        };

        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains("istanbul"));
        assert!(json.contains("TOST"));
        assert!(json.contains("45"));
        assert!(json.contains("ÇORBA"));
    }
}
