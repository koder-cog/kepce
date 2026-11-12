//! Izgara Matris ve Menü Sentezleyici Modülü
//!
//! Kırpılan hücrelerin OCR çıktılarından 2 boyutlu tablo matrisi kurar,
//! takvim kısıtlarıyla günleri ve yemekleri eşleştirerek nihai `ParsedDocumentPayload` üretir.

use anyhow::Result;
use chrono::{Datelike, Duration, NaiveDate};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::parser::models::{
    DayData, DayMetadata, MenuComponent, MenuDatabase, MenuItem, ParsedDocumentPayload,
};
use crate::pipeline::l2_vlm::strip_ocr::CellOcrResult;
use shared::domain::quality::normalizer::{expand_dish_shorthands, split_outside_parens};

/// Hücre metninde tarih ifadesi arar (örn: "21.09.2026", "21/09/2026", "21.09").
pub fn find_date_in_text(text: &str) -> Option<NaiveDate> {
    static RE_FULL_DATE: OnceLock<Regex> = OnceLock::new();
    let re_full =
        RE_FULL_DATE.get_or_init(|| Regex::new(r"(\d{1,2})[./](\d{1,2})[./](\d{4})").unwrap());

    if let Some(caps) = re_full.captures(text) {
        let day: u32 = caps.get(1)?.as_str().parse().ok()?;
        let month: u32 = caps.get(2)?.as_str().parse().ok()?;
        let year: i32 = caps.get(3)?.as_str().parse().ok()?;
        return NaiveDate::from_ymd_opt(year, month, day);
    }

    // Yıl yazılmamışsa (örn: "21.09")
    static RE_SHORT_DATE: OnceLock<Regex> = OnceLock::new();
    let re_short = RE_SHORT_DATE
        .get_or_init(|| Regex::new(r"(?i)(?:^|[^\d])(\d{1,2})[./](\d{1,2})(?:$|[^\d])").unwrap());

    if let Some(caps) = re_short.captures(text) {
        let day: u32 = caps.get(1)?.as_str().parse().ok()?;
        let month: u32 = caps.get(2)?.as_str().parse().ok()?;
        if (1..=31).contains(&day) && (1..=12).contains(&month) {
            // Varsayılan yıl 2026
            return NaiveDate::from_ymd_opt(2026, month, day);
        }
    }

    None
}

/// Satırın yemek ismi değil, tablo başlığı veya dipnot olup olmadığını denetler.
pub fn is_non_dish_header(line: &str) -> bool {
    let lower = line.to_lowercase();
    let trimmed = lower.trim().trim_matches(|c: char| {
        c == '|' || c == '-' || c == '=' || c == ':' || c == '*' || c == '_'
    });

    if trimmed.is_empty() {
        return true;
    }

    // Kısa tekil karakter veya anlamsız simgeler
    if trimmed.len() <= 2 && !trimmed.chars().all(|c| c.is_alphabetic()) {
        return true;
    }

    // Markdown ve tablo artıkları
    if trimmed.contains("---|") || trimmed.contains("| |") || trimmed == "|" {
        return true;
    }

    // Başlık etiketleri ve silik kenar kalıntıları
    if trimmed == "gramaj"
        || trimmed == "kalori"
        || trimmed == "enerji"
        || trimmed == "merji"
        || trimmed == "erji"
        || trimmed == "erj"
        || trimmed == "ser"
        || trimmed == "tarih"
        || trimmed == "gün"
        || trimmed == "gun"
        || trimmed == "öğün"
        || trimmed == "ogun"
        || trimmed == "yemek çeşitleri"
        || trimmed == "yemek cesitleri"
        || trimmed == "menu"
        || trimmed == "menü"
    {
        return true;
    }

    // Yönetim, unvan ve imza blokları
    if trimmed.starts_with("diyetisyen")
        || trimmed.starts_with("aşçı")
        || trimmed.starts_with("asci")
        || trimmed.starts_with("yurt müdürü")
        || trimmed.starts_with("yurt muduru")
        || trimmed.starts_with("onay")
        || trimmed.starts_with("imza")
        || trimmed.starts_with("komisyon")
        || trimmed.starts_with("başkan")
        || trimmed.starts_with("baskan")
        || trimmed.starts_with("müdür")
        || trimmed.starts_with("mudur")
        || trimmed.starts_with("uye")
        || trimmed.starts_with("üye")
    {
        return true;
    }

    // Gün başlıkları
    if trimmed.starts_with("pazartesi")
        || trimmed.starts_with("salı")
        || trimmed.starts_with("sali")
        || trimmed.starts_with("çarşamba")
        || trimmed.starts_with("carsamba")
        || trimmed.starts_with("perşembe")
        || trimmed.starts_with("persembe")
        || trimmed.starts_with("cuma")
        || trimmed.starts_with("cumartesi")
        || trimmed.starts_with("pazar")
    {
        return true;
    }

    // Al-götür ve paket yönergeleri (OCR varyasyonları)
    if trimmed.contains("götür")
        || trimmed.contains("gotur")
        || trimmed.contains("gator")
        || trimmed.contains("guter")
        || trimmed.contains("gout")
        || trimmed.contains("çatur")
        || trimmed.contains("catur")
        || trimmed.starts_with("al got")
        || trimmed.starts_with("al gat")
        || trimmed.starts_with("al gut")
        || trimmed.starts_with("al cat")
        || trimmed.starts_with("alcohol arayı")
        || (trimmed.starts_with("al ")
            && (trimmed.contains("ara")
                || trimmed.contains("öğün")
                || trimmed.contains("ogun")
                || trimmed.contains("menu")
                || trimmed.contains("menü")))
        || trimmed.contains("arayı")
    {
        return true;
    }

    // Açıklama / talimat cümleleri (dipnot sızıntıları)
    if trimmed.contains("öğrenci")
        || trimmed.contains("ogrenci")
        || trimmed.contains("çeşit")
        || trimmed.contains("cesit")
        || trimmed.contains("alacak")
        || trimmed.contains("bulun")
        || trimmed.contains("verilen gün")
        || trimmed.contains("verilen gun")
        || trimmed.contains("piknik ürün")
        || trimmed.contains("piknik urun")
        || trimmed.contains("durulacak")
        || trimmed.contains("caktır")
        || trimmed.contains("caktir")
        || trimmed.contains("içine yeni")
        || trimmed.contains("icine yeni")
        || trimmed.contains("istediği")
        || trimmed.contains("sadece birini")
        || trimmed.starts_with("not:")
    {
        return true;
    }

    // "1 ve 3", "1 ve 2", "2 ve 3", "1-2" gibi opsiyon numaraları
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if !words.is_empty()
        && words.iter().all(|w| {
            w.chars().all(|c| c.is_numeric())
                || *w == "ve"
                || *w == "ile"
                || *w == "/"
                || *w == "-"
                || *w == "nolu"
                || *w == "paket"
        })
    {
        return true;
    }

    false
}

/// Satırın bağımsız bir yemek değil, porsiyon/gramaj belirteci olup olmadığını kontrol eder.
pub fn is_pure_portion_or_specifier(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }

    // Parantez içi miktar/porsiyon ifadesi: örn. "(1 adet l Boy Yumurta)", "(120 g)"
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        let inner = trimmed[1..trimmed.len() - 1].to_lowercase();
        if inner.contains("adet")
            || inner.contains('g')
            || inner.contains("ml")
            || inner.contains("boy")
        {
            return true;
        }
    }

    // Saf gramaj / aralık: örn. "120 g-20 g", "25 g + 1 adet", "100 g", "L Boy (1 adet)"
    let lower = trimmed.to_lowercase();
    let tokens: Vec<&str> = lower
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| {
                c == '('
                    || c == ')'
                    || c == '['
                    || c == ']'
                    || c == '*'
                    || c == '•'
                    || c == ':'
                    || c == ','
            })
        })
        .filter(|w| !w.is_empty())
        .collect();

    let has_unit = tokens.iter().any(|w| {
        *w == "g"
            || *w == "gr"
            || *w == "gram"
            || *w == "ml"
            || *w == "adet"
            || *w == "boy"
            || *w == "lboy"
            || *w == "porsiyon"
    });

    if has_unit
        && tokens.iter().all(|w| {
            w.chars().any(|c| c.is_numeric())
                || *w == "g"
                || *w == "gr"
                || *w == "gram"
                || *w == "ml"
                || *w == "adet"
                || *w == "boy"
                || *w == "lboy"
                || *w == "l"
                || *w == "ı"
                || *w == "i"
                || *w == "yumurta"
                || *w == "porsiyon"
                || *w == "+"
                || *w == "-"
                || *w == "/"
        })
    {
        return true;
    }

    false
}

/// İki satırın bileşik bir yemek oluşturup oluşturmadığını denetler (örn: "Peynirli / Ispanaklı" + "Börek").
pub fn should_merge_with_next_line(current: &str) -> bool {
    let trimmed = current.trim();
    if trimmed.ends_with('/')
        || trimmed.ends_with('+')
        || trimmed.ends_with('-')
        || trimmed.ends_with(" veya")
        || trimmed.ends_with(" ve")
    {
        return true;
    }

    let lower = trimmed.to_lowercase();
    const INCOMPLETE_PREFIXES: &[&str] = &[
        "peynirli",
        "ispanaklı",
        "ispanakli",
        "patatesli",
        "kıymalı",
        "kiymali",
        "kaşarlı",
        "kasarli",
        "sucuklu",
        "tavuklu",
        "sebzeli",
        "meyveli",
        "zeytinli",
        "dereotlu",
        "kakaolu",
        "sade",
        "süzme",
        "suzme",
        "kremalı",
        "kremali",
        "haşlanmış",
        "haslanmis",
        "kızartılmış",
        "kizartilmis",
        "fırın",
        "firin",
        "soslu",
        "çikolatalı",
        "cikolatali",
        "milföy",
        "milfoy",
        "sürebilir",
        "surebilir",
        "karışık",
        "karisik",
        "salçalı",
        "salcali",
    ];

    let words: Vec<&str> = lower.split_whitespace().collect();
    if let Some(&last_word) = words.last() {
        let clean_last = last_word.trim_matches(|c: char| c == '/' || c == '+' || c == '-');
        if INCOMPLETE_PREFIXES.contains(&clean_last) {
            return true;
        }
    }

    false
}

/// Hücre satırlarını birleştirme ve temizleme ön işleminden geçirir.
pub fn prepare_cell_lines(lines: &[String]) -> Vec<String> {
    let mut cleaned: Vec<String> = Vec::new();

    for line in lines {
        let trimmed = line.trim();
        if is_non_dish_header(trimmed) {
            continue;
        }
        cleaned.push(trimmed.to_string());
    }

    if cleaned.is_empty() {
        return Vec::new();
    }

    let mut merged: Vec<String> = Vec::new();
    let mut idx = 0;

    while idx < cleaned.len() {
        let cur = &cleaned[idx];

        if idx + 1 < cleaned.len() && should_merge_with_next_line(cur) {
            let next = &cleaned[idx + 1];
            merged.push(format!("{} {}", cur, next));
            idx += 2;
        } else {
            merged.push(cur.clone());
            idx += 1;
        }
    }

    merged
}

/// Menü türünü tespit eder (varsayılan: dinner).
pub fn infer_meal_type(file_name_hint: &str, matrix_text: &str) -> &'static str {
    let combined = format!("{} {}", file_name_hint, matrix_text).to_lowercase();

    if combined.contains("kahvalti") || combined.contains("kahvaltı") {
        return "breakfast";
    }
    if combined.contains("öğle") || combined.contains("ogle") {
        return "lunch";
    }
    if combined.contains("akşam") || combined.contains("aksam") {
        return "dinner";
    }

    // Yemek türü ipuçları
    if combined.contains("yumurta")
        || combined.contains("reçel")
        || combined.contains("zeytin")
        || combined.contains("poğaça")
    {
        "breakfast"
    } else {
        "dinner"
    }
}

/// Hücre OCR çıktılarından 2 boyutlu matris ve nihai `ParsedDocumentPayload` üretir.
pub fn assemble_grid_matrix_to_payload(
    cells: &[CellOcrResult],
    row_count: usize,
    col_count: usize,
    file_name_hint: &str,
) -> Result<ParsedDocumentPayload> {
    if cells.is_empty() || row_count == 0 || col_count == 0 {
        anyhow::bail!("Izgara matrisi boş, menü sentezlenemez.");
    }

    // 1. Matrisi oluştur
    let mut grid = vec![vec![CellOcrResult::default(); col_count]; row_count];
    let mut all_text = String::new();

    for cell in cells {
        if cell.row_idx < row_count && cell.col_idx < col_count {
            all_text.push_str(&cell.raw_text);
            all_text.push('\n');
            grid[cell.row_idx][cell.col_idx] = cell.clone();
        }
    }

    let meal_type = infer_meal_type(file_name_hint, &all_text);

    // 2. Hafta bloklarını ve satır tiplerini tara
    let mut row_dates: Vec<Option<Vec<Option<NaiveDate>>>> = vec![None; row_count];

    for r in 0..row_count {
        let mut dates_in_row = vec![None; col_count];
        let mut found_any = false;

        for c in 0..col_count {
            if let Some(date) = find_date_in_text(&grid[r][c].raw_text) {
                dates_in_row[c] = Some(date);
                found_any = true;
            }
        }

        if found_any {
            // 7 sütunlu standart takvimse ve satırda en az bir tarih varsa diğer günleri doldur
            if col_count == 7 {
                for c in 0..col_count {
                    if let Some(known_date) = dates_in_row[c] {
                        let known_weekday = (known_date.weekday().number_from_monday() - 1) as i64;
                        let monday = known_date - Duration::days(known_weekday);
                        for (target_c, slot) in dates_in_row.iter_mut().enumerate().take(7) {
                            if slot.is_none() {
                                *slot = Some(monday + Duration::days(target_c as i64));
                            }
                        }
                        break;
                    }
                }
            }
            row_dates[r] = Some(dates_in_row);
        }
    }

    // 3. Tarih satırları arasındaki yemek satırlarını günlere bağla
    let mut menu_db: MenuDatabase = HashMap::new();
    let mut current_dates: Option<Vec<Option<NaiveDate>>> = None;

    for r in 0..row_count {
        if let Some(ref d_row) = row_dates[r] {
            current_dates = Some(d_row.clone());
        }

        let dates = match current_dates {
            Some(ref d) => d,
            None => continue, // Henüz ilk tarih satırına ulaşılmadı
        };

        for (c, cell) in grid[r].iter().enumerate().take(col_count) {
            let target_date = match dates.get(c).and_then(|opt| *opt) {
                Some(d) => d,
                None => continue,
            };

            let date_key = target_date.format("%Y-%m-%d").to_string();

            if cell.is_empty || cell.lines.is_empty() {
                continue;
            }

            let prepared_lines = prepare_cell_lines(&cell.lines);

            for line in &prepared_lines {
                let trimmed = line.trim();
                if is_non_dish_header(trimmed) {
                    continue;
                }

                // Eğer satır sadece tarih ve başlık kelimeleri (enerji, gramaj vb.) içeriyorsa atla
                let mut candidate_dish = trimmed.to_string();
                if let Some(date) = find_date_in_text(trimmed) {
                    let lower_line = trimmed.to_lowercase();
                    let remaining: String = lower_line
                        .replace("enerji", "")
                        .replace("gramaj", "")
                        .replace("kalori", "")
                        .replace("tarih", "")
                        .chars()
                        .filter(|ch| ch.is_alphabetic())
                        .collect();

                    if remaining.is_empty() {
                        continue;
                    }

                    // Tarih önekini satırdan temizleyip kalan yemek ismini al
                    let date_dot = date.format("%d.%m.%Y").to_string();
                    let date_slash = date.format("%d/%m/%Y").to_string();
                    if let Some(pos) = trimmed
                        .find(&date_dot)
                        .or_else(|| trimmed.find(&date_slash))
                    {
                        let after = &trimmed[pos + 10..];
                        let cleaned_words: Vec<&str> = after
                            .split_whitespace()
                            .filter(|w| {
                                let wl = w.to_lowercase();
                                wl != "gramaj" && wl != "enerji" && wl != "kalori" && wl != "tarih"
                            })
                            .collect();
                        if cleaned_words.is_empty() {
                            continue;
                        }
                        candidate_dish = cleaned_words.join(" ");
                    }
                }

                let day_data = menu_db.entry(date_key.clone()).or_insert_with(|| DayData {
                    metadata: Some(DayMetadata {
                        trust_score: 100,
                        status: "approved".to_string(),
                        anomaly_score: Some(0.0),
                        source_file: Some(file_name_hint.to_string()),
                    }),
                    ..Default::default()
                });

                // Satır bağımsız yemek değil de gramaj veya porsiyon eki ise önceki yemeğe bağla
                if is_pure_portion_or_specifier(&candidate_dish) {
                    let list = match meal_type {
                        "breakfast" => &mut day_data.normal.breakfast,
                        "lunch" => &mut day_data.normal.lunch,
                        _ => &mut day_data.normal.dinner,
                    };
                    if let Some(last_alt) = list
                        .last_mut()
                        .and_then(|item| item.alternatives.first_mut())
                    {
                        let norm_portion =
                            crate::parser::normalizer::normalize_food_item(&candidate_dish);
                        if let Some(amt) = norm_portion.amount {
                            if last_alt.amount.is_none() {
                                last_alt.amount = Some(amt);
                            } else if let Some(ref existing) = last_alt.amount {
                                last_alt.amount = Some(format!("{} ({})", existing, amt));
                            }
                        } else if last_alt.amount.is_none() {
                            let cleaned_amt = candidate_dish
                                .trim_matches(|ch: char| ch == '(' || ch == ')')
                                .trim();
                            if !cleaned_amt.is_empty() {
                                last_alt.amount = Some(cleaned_amt.to_string());
                            }
                        }
                    }
                    continue;
                }

                // Yemek ve alternatifleri ayrıştır
                let dish_expanded = expand_dish_shorthands(candidate_dish.clone());
                let alt_parts = split_outside_parens(&dish_expanded, '/');

                let mut alternatives: Vec<MenuComponent> = Vec::new();

                for part in alt_parts {
                    let p_trim = part.trim();
                    if is_non_dish_header(p_trim) {
                        continue;
                    }

                    // Parçanın içine sızan dipnot cümlelerini temizle
                    let mut cleaned_part = p_trim.to_string();
                    let lower_p = p_trim.to_lowercase();
                    for kw in &["verilen gün", "öğrenci", "alacak", "bulun"] {
                        if let Some(pos) = lower_p.find(kw) {
                            cleaned_part = p_trim[..pos].trim().to_string();
                            break;
                        }
                    }

                    if cleaned_part.is_empty() || is_non_dish_header(&cleaned_part) {
                        continue;
                    }

                    let norm = crate::parser::normalizer::normalize_food_item(&cleaned_part);
                    if !norm.name.trim().is_empty() {
                        alternatives.push(MenuComponent {
                            name: norm.name,
                            amount: norm.amount,
                            calories: None,
                            category: None,
                        });
                    }
                }

                if alternatives.is_empty() {
                    continue;
                }

                // Alternatif grubunun sonundaki ortak gramajı diğer alternatiflere de yay
                let maybe_shared_amount = alternatives.last().and_then(|a| a.amount.clone());
                if let Some(ref amt) = maybe_shared_amount {
                    for a in &mut alternatives {
                        if a.amount.is_none() {
                            a.amount = Some(amt.clone());
                        }
                    }
                }

                let list = match meal_type {
                    "breakfast" => &mut day_data.normal.breakfast,
                    "lunch" => &mut day_data.normal.lunch,
                    _ => &mut day_data.normal.dinner,
                };

                // Eğer önceki yemeğin ismi tamamlanmamış bir sıfat ise (örn: "Peynirli / Ispanaklı")
                // ve yeni gelen tekil alternatif (örn: "Börek (120 g)") ise, önceki yemeği güncelle
                let merged_with_prev = if let Some(last_item) = list.last_mut() {
                    let prev_name = last_item
                        .alternatives
                        .iter()
                        .map(|a| a.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" / ");
                    if should_merge_with_next_line(&prev_name) && alternatives.len() == 1 {
                        let combined_raw = format!("{} {}", prev_name, candidate_dish);
                        let expanded = expand_dish_shorthands(combined_raw);
                        let parts = split_outside_parens(&expanded, '/');
                        let mut new_alts = Vec::new();
                        for part in parts {
                            let norm = crate::parser::normalizer::normalize_food_item(part.trim());
                            if !norm.name.trim().is_empty() {
                                new_alts.push(MenuComponent {
                                    name: norm.name,
                                    amount: norm.amount,
                                    calories: None,
                                    category: None,
                                });
                            }
                        }
                        if !new_alts.is_empty() {
                            let maybe_shared = new_alts.last().and_then(|a| a.amount.clone());
                            if let Some(ref amt) = maybe_shared {
                                for a in &mut new_alts {
                                    if a.amount.is_none() {
                                        a.amount = Some(amt.clone());
                                    }
                                }
                            }
                            last_item.alternatives = new_alts;
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };

                if !merged_with_prev {
                    list.push(MenuItem {
                        takeaway_id: None,
                        alternatives,
                    });
                }
            }
        }
    }

    // 4. Hayalet ve takvim dolgu günlerini ayıkla
    let mut month_counts: HashMap<u32, usize> = HashMap::new();
    for date_str in menu_db.keys() {
        if let Ok(d) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
            *month_counts.entry(d.month()).or_insert(0) += 1;
        }
    }
    let dominant_month = month_counts
        .into_iter()
        .max_by_key(|&(_, count)| count)
        .map(|(m, _)| m);

    menu_db.retain(|date_str, day_data| {
        let total_items = day_data.normal.breakfast.len()
            + day_data.normal.lunch.len()
            + day_data.normal.dinner.len();

        if total_items < 2 {
            return false;
        }

        let is_padding_month = dominant_month
            .and_then(|dom| {
                NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                    .ok()
                    .map(|d| d.month() != dom)
            })
            .unwrap_or(false);
        if is_padding_month && total_items < 3 {
            return false;
        }

        true
    });

    if menu_db.is_empty() {
        anyhow::bail!("Izgara matrisinden geçerli bir menü kaydı çıkarılamadı.");
    }

    Ok(ParsedDocumentPayload::DailyMenu(menu_db))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_date_in_text() {
        assert_eq!(
            find_date_in_text("21.09.2026 Gramaj"),
            Some(NaiveDate::from_ymd_opt(2026, 9, 21).unwrap())
        );
        assert_eq!(
            find_date_in_text("Pazartesi 01.10.2026"),
            Some(NaiveDate::from_ymd_opt(2026, 10, 1).unwrap())
        );
        assert_eq!(find_date_in_text("Mercimek Çorbası"), None);
    }

    #[test]
    fn test_is_non_dish_header() {
        assert!(is_non_dish_header("Gramaj"));
        assert!(is_non_dish_header("PAZARTESİ"));
        assert!(is_non_dish_header("AL GÖTÜR MENÜ"));
        assert!(is_non_dish_header("Al Gator Menu"));
        assert!(is_non_dish_header("1 ve 2"));
        assert!(is_non_dish_header("1 ve 3"));
        assert!(is_non_dish_header("Merji"));
        assert!(!is_non_dish_header("Ezogelin Çorbası"));
        assert!(!is_non_dish_header("Patates Kroket 60g"));
        assert!(!is_non_dish_header("Beyaz Peynir"));
    }

    #[test]
    fn test_is_pure_portion_or_specifier() {
        assert!(is_pure_portion_or_specifier("(1 adet l Boy Yumurta)"));
        assert!(is_pure_portion_or_specifier("L Boy (1 adet)"));
        assert!(is_pure_portion_or_specifier("120 g-20 g"));
        assert!(is_pure_portion_or_specifier("25 g + 1 adet"));
        assert!(!is_pure_portion_or_specifier("Patates Kroket 60g"));
        assert!(!is_pure_portion_or_specifier("Kaşarlı Omlet"));
    }

    #[test]
    fn test_should_merge_with_next_line() {
        assert!(should_merge_with_next_line("Peynirli / Ispanaklı"));
        assert!(should_merge_with_next_line("Çikolatalı Milföy"));
        assert!(should_merge_with_next_line("Pişi +"));
        assert!(!should_merge_with_next_line("Beyaz Peynir 40 g"));
    }

    #[test]
    fn test_assemble_grid_matrix_synthetic() {
        let cells = vec![
            CellOcrResult {
                row_idx: 0,
                col_idx: 0,
                raw_text: "21.09.2026".to_string(),
                lines: vec!["21.09.2026".to_string()],
                is_empty: false,
            },
            CellOcrResult {
                row_idx: 1,
                col_idx: 0,
                raw_text: "Haşlanmış Yumurta\nL Boy (1 adet)\nPatates Kroket 60g".to_string(),
                lines: vec![
                    "Haşlanmış Yumurta".to_string(),
                    "L Boy (1 adet)".to_string(),
                    "Patates Kroket 60g".to_string(),
                ],
                is_empty: false,
            },
            CellOcrResult {
                row_idx: 1,
                col_idx: 1,
                raw_text: "Menemen\nBeyaz Peynir".to_string(),
                lines: vec!["Menemen".to_string(), "Beyaz Peynir".to_string()],
                is_empty: false,
            },
        ];

        let payload = assemble_grid_matrix_to_payload(&cells, 2, 7, "corum_kahvalti.jpg").unwrap();
        match payload {
            ParsedDocumentPayload::DailyMenu(db) => {
                assert!(db.contains_key("2026-09-21"));
                let day21 = db.get("2026-09-21").unwrap();
                // "L Boy (1 adet)" portion Haşlanmış Yumurta'ya amount olarak bağlandı, bağımsız yemek olmadı!
                assert_eq!(day21.normal.breakfast.len(), 2);
                assert_eq!(
                    day21.normal.breakfast[0].alternatives[0].name,
                    "Haşlanmış Yumurta"
                );
                assert!(day21.normal.breakfast[0].alternatives[0].amount.is_some());

                // Salı (2026-09-22) takvim kuralıyla otomatik türetildi
                assert!(db.contains_key("2026-09-22"));
                let day22 = db.get("2026-09-22").unwrap();
                assert_eq!(day22.normal.breakfast.len(), 2);
                assert_eq!(day22.normal.breakfast[0].alternatives[0].name, "Menemen");
            }
            _ => panic!("DailyMenu bekleniyordu"),
        }
    }

    #[test]
    fn test_assemble_grid_matrix_cross_cell_merge() {
        let cells = vec![
            CellOcrResult {
                row_idx: 0,
                col_idx: 0,
                raw_text: "21.09.2026".to_string(),
                lines: vec!["21.09.2026".to_string()],
                is_empty: false,
            },
            CellOcrResult {
                row_idx: 1,
                col_idx: 0,
                raw_text: "Peynirli / Ispanaklı".to_string(),
                lines: vec!["Peynirli / Ispanaklı".to_string()],
                is_empty: false,
            },
            CellOcrResult {
                row_idx: 2,
                col_idx: 0,
                raw_text: "Börek (120 g)".to_string(),
                lines: vec!["Börek (120 g)".to_string()],
                is_empty: false,
            },
            CellOcrResult {
                row_idx: 3,
                col_idx: 0,
                raw_text: "Beyaz Peynir (40 g)".to_string(),
                lines: vec!["Beyaz Peynir (40 g)".to_string()],
                is_empty: false,
            },
        ];

        let payload = assemble_grid_matrix_to_payload(&cells, 4, 7, "corum_kahvalti.jpg").unwrap();
        match payload {
            ParsedDocumentPayload::DailyMenu(db) => {
                let day21 = db.get("2026-09-21").unwrap();
                // 3 yemek: Peynirli Börek / Ispanaklı Börek birleşmeli, Beyaz Peynir 2. yemek olmalı!
                assert_eq!(day21.normal.breakfast.len(), 2);
                let borek_item = &day21.normal.breakfast[0];
                assert_eq!(borek_item.alternatives.len(), 2);
                assert_eq!(borek_item.alternatives[0].name, "Peynirli Börek");
                assert_eq!(borek_item.alternatives[1].name, "Ispanaklı Börek");
                assert_eq!(borek_item.alternatives[0].amount.as_deref(), Some("120 g"));
            }
            _ => panic!("DailyMenu bekleniyordu"),
        }
    }
}
