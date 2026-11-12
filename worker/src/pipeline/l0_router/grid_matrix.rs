//! Tablo ızgara matrisi birleştirici ve menü sentez modülü.
//!
//! Atomik OCR aşamasından dönen `(row, col)` hücre metinlerini 2 boyutlu matris
//! koordinatlarına yerleştirir. Takvim ve gün sütunlarını kural tabanlı olarak
//! eşleştirir, yemekleri ilgili gün ve öğünlere bağlayarak nihai `ParsedDocumentPayload`
//! nesnesini üretir.

use anyhow::Result;
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::HashMap;

use crate::parser::core::{parse_date_string, split_outside_parens};
use crate::parser::models::{
    DayData, DayMetadata, MenuComponent, MenuDatabase, MenuItem, ParsedDocumentPayload,
};
use crate::pipeline::l2_vlm::strip_ocr::CellOcrResult;

/// Hücre içerisindeki tarih ifadesini tespit eder.
pub fn find_date_in_text(text: &str) -> Option<NaiveDate> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // 1. Doğrudan parse_date_string dene
        if let Some(d) =
            parse_date_string(trimmed).and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok())
        {
            return Some(d);
        }

        // 2. Satır içindeki DD.MM.YYYY veya DD/MM/YYYY parçasını ara
        for part in trimmed.split_whitespace() {
            let clean =
                part.trim_matches(|c: char| !c.is_numeric() && c != '.' && c != '/' && c != '-');
            if let Some(d) = parse_date_string(clean)
                .and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok())
            {
                return Some(d);
            }
        }
    }
    None
}

/// Satırın yemek ismi değil, tablo başlığı veya dipnot olup olmadığını denetler.
pub fn is_non_dish_header(line: &str) -> bool {
    let lower = line.to_lowercase();
    let trimmed = lower.trim();

    if trimmed.is_empty()
        || trimmed == "gramaj"
        || trimmed == "kalori"
        || trimmed == "enerji"
        || trimmed == "tarih"
        || trimmed == "gün"
        || trimmed == "gun"
        || trimmed == "öğün"
        || trimmed == "ogun"
        || trimmed == "yemek çeşitleri"
        || trimmed == "yemek cesitleri"
        || trimmed.starts_with("al götür")
        || trimmed.starts_with("al gotur")
        || trimmed.starts_with("diyetisyen")
        || trimmed.starts_with("aşçı")
        || trimmed.starts_with("yurt müdürü")
        || trimmed.starts_with("onay")
        || trimmed.starts_with("imza")
        || trimmed.starts_with("pazartesi")
        || trimmed.starts_with("salı")
        || trimmed.starts_with("sali")
        || trimmed.starts_with("çarşamba")
        || trimmed.starts_with("carsamba")
        || trimmed.starts_with("perşembe")
        || trimmed.starts_with("persembe")
        || trimmed.starts_with("cuma")
        || trimmed.starts_with("cumartesi")
        || trimmed.starts_with("pazar")
        || trimmed.contains("günlerde")
        || trimmed.contains("verilen gün")
        || trimmed.starts_with("not:")
    {
        return true;
    }

    // "1 ve 3", "1 ve 2" gibi al-götür paket veya opsiyon numaralarını filtrele
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if !words.is_empty()
        && words
            .iter()
            .all(|w| w.chars().all(|c| c.is_numeric()) || *w == "ve" || *w == "/" || *w == "-")
    {
        return true;
    }

    false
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
    // Her satırın tarih içerip içermediğini ve hangi tarihlere karşılık geldiğini tespit et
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
            // Eğer 7 sütunlu standart takvimse ve satırda en az bir tarih varsa,
            // haftanın diğer günlerini bu tarihe göre matematiksel olarak doldur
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

            for line in &cell.lines {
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
                        .filter(|c| c.is_alphabetic())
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

                // Yemek ve alternatifleri ayrıştır
                let dish_expanded = crate::parser::kykyemek::expand_dish_shorthands(candidate_dish);
                let alt_parts = split_outside_parens(&dish_expanded, '/');

                let alternatives: Vec<MenuComponent> = if alt_parts.len() > 1
                    && !trimmed.starts_with("500 ml")
                {
                    alt_parts
                        .into_iter()
                        .map(|part| {
                            let norm = crate::parser::normalizer::normalize_food_item(part.trim());
                            MenuComponent {
                                name: norm.name,
                                amount: norm.amount,
                                calories: None,
                                category: None,
                            }
                        })
                        .collect()
                } else {
                    let norm = crate::parser::normalizer::normalize_food_item(&dish_expanded);
                    vec![MenuComponent {
                        name: norm.name,
                        amount: norm.amount,
                        calories: None,
                        category: None,
                    }]
                };

                let day_data = menu_db.entry(date_key.clone()).or_insert_with(|| DayData {
                    metadata: Some(DayMetadata {
                        trust_score: 100,
                        status: "approved".to_string(),
                        anomaly_score: Some(0.0),
                        source_file: Some(file_name_hint.to_string()),
                    }),
                    ..Default::default()
                });

                // Eğer isim boşsa ve sadece miktar varsa, önceki yemeğin miktarına bağla
                if alternatives.iter().all(|a| a.name.trim().is_empty()) {
                    let maybe_amt = alternatives.first().and_then(|a| a.amount.clone());
                    if let Some(amt) = maybe_amt {
                        let list = match meal_type {
                            "breakfast" => &mut day_data.normal.breakfast,
                            "lunch" => &mut day_data.normal.lunch,
                            _ => &mut day_data.normal.dinner,
                        };
                        if let Some(last_alt) = list
                            .last_mut()
                            .and_then(|item| item.alternatives.first_mut())
                            .filter(|a| a.amount.is_none())
                        {
                            last_alt.amount = Some(amt);
                        }
                    }
                    continue;
                }

                let menu_item = MenuItem {
                    takeaway_id: None,
                    alternatives,
                };

                match meal_type {
                    "breakfast" => day_data.normal.breakfast.push(menu_item),
                    "lunch" => day_data.normal.lunch.push(menu_item),
                    _ => day_data.normal.dinner.push(menu_item),
                }
            }
        }
    }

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
        assert!(!is_non_dish_header("Ezogelin Çorbası"));
        assert!(!is_non_dish_header("Patates Kroket 60g"));
    }

    #[test]
    fn test_assemble_grid_matrix_synthetic() {
        let cells = vec![
            // Row 0: Date row
            CellOcrResult {
                row_idx: 0,
                col_idx: 0,
                raw_text: "21.09.2026".to_string(),
                lines: vec!["21.09.2026".to_string()],
                is_empty: false,
            },
            // Row 1: Dishes
            CellOcrResult {
                row_idx: 1,
                col_idx: 0,
                raw_text: "Haşlanmış Yumurta\nPatates Kroket 60g".to_string(),
                lines: vec![
                    "Haşlanmış Yumurta".to_string(),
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
                assert_eq!(day21.normal.breakfast.len(), 2);
                assert_eq!(
                    day21.normal.breakfast[0].alternatives[0].name,
                    "Haşlanmış Yumurta"
                );

                // Tuesday (2026-09-22) should be automatically inferred!
                assert!(db.contains_key("2026-09-22"));
                let day22 = db.get("2026-09-22").unwrap();
                assert_eq!(day22.normal.breakfast.len(), 2);
                assert_eq!(day22.normal.breakfast[0].alternatives[0].name, "Menemen");
            }
            _ => panic!("DailyMenu bekleniyordu"),
        }
    }
}
