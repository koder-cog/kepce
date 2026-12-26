//! Dijital PDF doğrudan metin ve koordinat tabanlı tablo çıkarıcı (L0 hızlı yol).
//!
//! Gömülü metin içeren vektörel PDF'leri LLM kullanmadan `Vec<SheetGrid>` yapısına
//! dönüştürür ve Excel ile aynı deterministik takvim/menü çözümleyicisine verir.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result};
use pdfium_render::prelude::*;
use regex::Regex;

use crate::domain::models::MenuDatabase;
use crate::pipeline::{
    DateOrderResolution, ParseDiagnostics, SheetGrid, parse_grid_with_order,
    resolve_file_date_order,
};

const MIN_MEANINGFUL_CHARS_PER_PAGE: usize = 80;
const ROW_MERGE_TOLERANCE_RATIO: f32 = 0.45;
const SAME_CELL_GAP_RATIO: f32 = 0.55;

#[derive(Debug, Clone)]
struct TextBox {
    left: f32,
    right: f32,
    mid_y: f32,
    height: f32,
    text: String,
}

#[derive(Debug, Clone)]
struct VisualRow {
    mid_y: f32,
    cells: Vec<TextBox>,
}

fn date_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b\d{1,2}[\./-]\d{1,2}[\./-]\d{4}\b").unwrap())
}

fn is_ebys_or_signature_line(text: &str) -> bool {
    let lower = text.to_lowercase();
    const PATTERNS: &[&str] = &[
        "e-imza",
        "e-imzalı",
        "elektronik imza",
        "ebys",
        "doğrulama kodu",
        "dogrulama kodu",
        "belge doğrulama",
        "belge dogrulama",
        "kep adresi",
        "yurt müdürü",
        "yurt muduru",
        "il müdürü",
        "il muduru",
        "müdür v.",
        "mudur v.",
        "imza",
        "onay",
        "5070 sayılı",
    ];
    PATTERNS.iter().any(|p| lower.contains(p))
}

fn detect_section_label(text: &str) -> Option<&'static str> {
    let upper = text.to_uppercase();
    let has_breakfast = upper.contains("KAHVALT");
    let has_dinner = upper.contains("AKŞAM") || upper.contains("AKSAM");
    let has_lunch = upper.contains("ÖĞLE") || upper.contains("OGLE");

    // Dosya veya başlıkta birden fazla öğün adı birlikte geçiyorsa tek öğüne kilitleme.
    let match_count = usize::from(has_breakfast) + usize::from(has_dinner) + usize::from(has_lunch);
    if match_count != 1 {
        return None;
    }

    let is_colyak =
        upper.contains("ÇÖLYAK") || upper.contains("COLYAK") || upper.contains("GLÜTENSİZ");
    if has_breakfast {
        return Some(if is_colyak {
            "Çölyak Kahvaltı"
        } else {
            "Kahvaltı"
        });
    }
    if has_dinner {
        return Some(if is_colyak {
            "Çölyak Akşam Yemeği"
        } else {
            "Akşam Yemeği"
        });
    }
    if has_lunch {
        return Some(if is_colyak {
            "Çölyak Öğle Yemeği"
        } else {
            "Öğle Yemeği"
        });
    }
    None
}

/// PDFium C kütüphanesi süreç başına tek kez bağlanır ve thread-safe değildir;
/// tek bir `OnceLock<Mutex<Pdfium>>` üzerinden serileştirilir.
pub(crate) fn pdfium_instance() -> Result<&'static Mutex<Pdfium>> {
    static INSTANCE: OnceLock<Mutex<Pdfium>> = OnceLock::new();
    if let Some(inst) = INSTANCE.get() {
        return Ok(inst);
    }

    let bindings = if let Ok(lib_path) = std::env::var("PDFIUM_LIB_PATH")
        && !lib_path.trim().is_empty()
    {
        Pdfium::bind_to_library(&lib_path)
            .with_context(|| format!("PDFIUM_LIB_PATH yüklenemedi: {lib_path}"))?
    } else {
        Pdfium::bind_to_system_library()
            .context("libpdfium.so yüklenemedi (PDFIUM_LIB_PATH veya sistem kütüphanesi eksik)")?
    };

    let _ = INSTANCE.set(Mutex::new(Pdfium::new(bindings)));
    Ok(INSTANCE.get().expect("pdfium initialized"))
}

fn group_into_visual_rows(mut boxes: Vec<TextBox>) -> Vec<VisualRow> {
    if boxes.is_empty() {
        return Vec::new();
    }

    let mut heights: Vec<f32> = boxes
        .iter()
        .map(|b| b.height)
        .filter(|h| *h > 1.0)
        .collect();
    heights.sort_by(|a, b| a.total_cmp(b));
    let median_h = heights
        .get(heights.len() / 2)
        .copied()
        .unwrap_or(10.0)
        .max(4.0);
    let y_tol = median_h * ROW_MERGE_TOLERANCE_RATIO;
    let x_gap_tol = median_h * SAME_CELL_GAP_RATIO;

    // PDFium y ekseni alttan yukarıya büyür; büyük mid_y sayfanın üstüdür.
    boxes.sort_by(|a, b| {
        b.mid_y
            .total_cmp(&a.mid_y)
            .then_with(|| a.left.total_cmp(&b.left))
    });

    let mut rows: Vec<VisualRow> = Vec::new();
    for item in boxes {
        if let Some(last) = rows.last_mut()
            && (last.mid_y - item.mid_y).abs() <= y_tol
        {
            let count = last.cells.len() as f32;
            last.mid_y = (last.mid_y * count + item.mid_y) / (count + 1.0);
            last.cells.push(item);
            continue;
        }
        rows.push(VisualRow {
            mid_y: item.mid_y,
            cells: vec![item],
        });
    }

    // Aynı satırda yatay olarak bitişik metin parçalarını tek hücre token'ında birleştir.
    for row in &mut rows {
        row.cells.sort_by(|a, b| a.left.total_cmp(&b.left));
        let mut merged: Vec<TextBox> = Vec::new();
        for cell in row.cells.drain(..) {
            if let Some(prev) = merged.last_mut()
                && cell.left - prev.right <= x_gap_tol
            {
                if !prev.text.ends_with(' ') && !cell.text.starts_with(' ') {
                    prev.text.push(' ');
                }
                prev.text.push_str(cell.text.trim());
                prev.right = prev.right.max(cell.right);
                continue;
            }
            merged.push(cell);
        }
        row.cells = merged;
    }

    rows
}

fn is_gramaj_header(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    t == "gramaj" || t == "gr" || t == "g" || t == "kalori" || t == "kcal"
}

fn infer_column_anchors(rows: &[VisualRow]) -> Vec<f32> {
    let mut anchor_xs: Vec<f32> = Vec::new();
    for row in rows {
        for cell in &row.cells {
            if date_regex().is_match(&cell.text) || is_gramaj_header(&cell.text) {
                anchor_xs.push((cell.left + cell.right) * 0.5);
            }
        }
    }

    let mut samples = if anchor_xs.len() >= 2 {
        anchor_xs
    } else {
        rows.iter()
            .flat_map(|r| r.cells.iter().map(|c| (c.left + c.right) * 0.5))
            .collect()
    };

    if samples.is_empty() {
        return Vec::new();
    }

    samples.sort_by(|a, b| a.total_cmp(b));
    let min_x = samples[0];
    let max_x = *samples.last().unwrap_or(&min_x);
    let cluster_tol = ((max_x - min_x) * 0.018).clamp(8.0, 20.0);

    let mut clusters: Vec<(f32, usize)> = Vec::new();
    for x in samples {
        if let Some((mean, count)) = clusters.last_mut()
            && (x - *mean).abs() <= cluster_tol
        {
            *mean = (*mean * (*count as f32) + x) / ((*count + 1) as f32);
            *count += 1;
            continue;
        }
        clusters.push((x, 1));
    }

    let mut anchors: Vec<f32> = clusters.into_iter().map(|(m, _)| m).collect();

    // Tarih sütunlarının solunda ayrı bir etiket sütunu (örn. 1.Yemek Çeşitleri) varsa ekle.
    if let Some(&first_anchor) = anchors.first() {
        let mut left_xs: Vec<f32> = rows
            .iter()
            .flat_map(|r| r.cells.iter())
            .filter(|c| c.right + cluster_tol * 0.5 < first_anchor)
            .map(|c| (c.left + c.right) * 0.5)
            .collect();
        if !left_xs.is_empty() {
            left_xs.sort_by(|a, b| a.total_cmp(b));
            anchors.insert(0, left_xs[left_xs.len() / 2]);
        }
    }

    anchors
}

fn rows_to_grid(name: String, rows: &[VisualRow]) -> SheetGrid {
    let anchors = infer_column_anchors(rows);
    if anchors.is_empty() {
        return SheetGrid {
            name,
            rows: Vec::new(),
        };
    }

    let col_count = anchors.len();
    // Hangi sütunların tarih/yemek sütunu, hangilerinin yardımcı (Gramaj/etiket) olduğunu işaretle.
    let mut is_date_col = vec![false; col_count];
    for row in rows {
        for cell in &row.cells {
            if date_regex().is_match(&cell.text) {
                let cx = (cell.left + cell.right) * 0.5;
                if let Some((idx, _)) = anchors
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| (cx - **a).abs().total_cmp(&(cx - **b).abs()))
                {
                    is_date_col[idx] = true;
                }
            }
        }
    }
    let has_any_date_col = is_date_col.iter().any(|&v| v);

    let mut grid_rows: Vec<Vec<String>> = Vec::with_capacity(rows.len());

    for row in rows {
        let full_line: String = row
            .cells
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if is_ebys_or_signature_line(&full_line) {
            continue;
        }

        let mut out = vec![String::new(); col_count];
        for cell in &row.cells {
            let cx = (cell.left + cell.right) * 0.5;
            let col_idx = anchors
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| (cx - **a).abs().total_cmp(&(cx - **b).abs()))
                .map(|(i, _)| i)
                .unwrap_or(0);

            let piece = cell.text.trim();
            if piece.is_empty() {
                continue;
            }
            if !out[col_idx].is_empty() {
                out[col_idx].push(' ');
            }
            out[col_idx].push_str(piece);
        }

        if !out.iter().any(|s| !s.is_empty()) {
            continue;
        }

        // Yalnızca Gramaj/etiket sütunlarında sarılmış devam metni varsa yeni boş satır açma;
        // yemek sütunlarında sahte boşluk oluşup `parse_grid_with_order` erken durmasın.
        let any_date_col_filled = !has_any_date_col
            || out
                .iter()
                .enumerate()
                .any(|(i, s)| is_date_col[i] && !s.is_empty());
        if !any_date_col_filled {
            if let Some(prev) = grid_rows.last_mut() {
                for (i, val) in out.into_iter().enumerate() {
                    if !val.is_empty() {
                        if !prev[i].is_empty() {
                            prev[i].push(' ');
                        }
                        prev[i].push_str(&val);
                    }
                }
            }
            continue;
        }

        grid_rows.push(out);
    }

    SheetGrid {
        name,
        rows: grid_rows,
    }
}

/// PDF'ten gömülü metin ve koordinatlara göre `SheetGrid` listesi çıkarır.
///
/// Sayfa başına anlamlı metin karakteri eşik altındaysa (`< 80`) taranmış belge
/// kabul edilir ve `Ok(None)` döner.
pub fn extract_grids_from_pdf(path: &Path) -> Result<Option<Vec<SheetGrid>>> {
    let pdfium = pdfium_instance()?
        .lock()
        .map_err(|_| anyhow::anyhow!("PDFium kilidi bozuldu"))?;
    let doc = pdfium
        .load_pdf_from_file(path, None)
        .with_context(|| format!("PDF açılamadı: {}", path.display()))?;

    let file_hint = path.file_name().unwrap_or_default().to_string_lossy();
    let mut last_section = detect_section_label(&file_hint).map(str::to_string);
    let mut grids: Vec<SheetGrid> = Vec::new();
    let mut has_digital_page = false;

    for (page_idx, page) in doc.pages().iter().enumerate() {
        let text_page = page
            .text()
            .with_context(|| format!("PDF metin katmanı okunamadı (sayfa {})", page_idx + 1))?;

        let mut boxes: Vec<TextBox> = Vec::new();
        let mut meaningful_chars = 0usize;

        for seg in text_page.segments().iter() {
            let raw = seg.text();
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            meaningful_chars += trimmed.chars().filter(|c| c.is_alphanumeric()).count();
            let bounds = seg.bounds();
            let top = bounds.top().value;
            let bottom = bounds.bottom().value;
            let left = bounds.left().value;
            let right = bounds.right().value;
            boxes.push(TextBox {
                left,
                right,
                mid_y: (top + bottom) * 0.5,
                height: (top - bottom).abs(),
                text: trimmed.to_string(),
            });
        }

        if meaningful_chars < MIN_MEANINGFUL_CHARS_PER_PAGE {
            continue;
        }
        has_digital_page = true;

        let visual_rows = group_into_visual_rows(boxes);

        // Yeni sayfa ayın ilk günleriyle (01..03) başlıyorsa önceki sayfanın devamı değil
        // yeni bir öğün tablosudur; önceki sayfanın başlığını miras almayıp içerikten tespit et.
        let starts_new_month_grid = visual_rows.iter().take(12).any(|r| {
            r.cells.iter().any(|c| {
                let t = c.text.trim();
                t.starts_with("01.") || t.starts_with("1.") || t.starts_with("01/")
            })
        });
        let page_has_explicit_label = visual_rows.iter().take(6).any(|r| {
            let line: String = r
                .cells
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            detect_section_label(&line).is_some()
        });
        if starts_new_month_grid && !page_has_explicit_label {
            last_section = None;
        }

        // Sayfa içinde farklı öğün başlığı (örn. Kahvaltı -> Akşam) geçişi varsa ayrı grid aç.
        let mut current_rows: Vec<VisualRow> = Vec::new();
        let mut current_label = last_section
            .clone()
            .unwrap_or_else(|| format!("Sayfa {}", page_idx + 1));

        for row in visual_rows {
            let line_text: String = row
                .cells
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");

            if let Some(new_label) = detect_section_label(&line_text)
                && !date_regex().is_match(&line_text)
            {
                let has_dates_so_far = current_rows
                    .iter()
                    .any(|r| r.cells.iter().any(|c| date_regex().is_match(&c.text)));
                if has_dates_so_far && current_label != new_label {
                    grids.push(rows_to_grid(current_label.clone(), &current_rows));
                    current_rows.clear();
                }
                current_label = new_label.to_string();
                last_section = Some(current_label.clone());
            }
            current_rows.push(row);
        }

        if !current_rows.is_empty() {
            grids.push(rows_to_grid(current_label, &current_rows));
        }
    }

    if !has_digital_page || grids.is_empty() {
        return Ok(None);
    }

    Ok(Some(grids))
}

/// Dijital PDF'i deterministik takvim/menü çözümleyicisinden geçirir.
///
/// Taranmış PDF veya menü üretmeyen PDF durumunda `Ok(None)` döner; çağıran
/// katman bu durumda L1/L2 görsel hattına geçer.
pub fn parse_digital_pdf_with_diagnostics(
    path: &Path,
    db: &mut MenuDatabase,
) -> Result<Option<ParseDiagnostics>> {
    let Some(grids) = extract_grids_from_pdf(path)? else {
        return Ok(None);
    };

    let file_name_hint = path.file_name().unwrap_or_default().to_string_lossy();
    let resolution = resolve_file_date_order(&grids, &file_name_hint);

    if matches!(resolution, DateOrderResolution::Conflict(_)) {
        tracing::warn!(
            "{}: dijital PDF tarih sırası çelişkisi: {:?}",
            file_name_hint,
            resolution
        );
    }

    let mut diag = ParseDiagnostics {
        date_order: Some(resolution.clone()),
        ..Default::default()
    };
    let date_order = resolution.order_or_default();

    let before_days = db.len();
    for grid in &grids {
        parse_grid_with_order(grid, db, &file_name_hint, date_order, &mut diag);
    }

    if db.len() == before_days {
        return Ok(None);
    }

    for day_data in db.values_mut() {
        crate::quality::cqs_validator::finalize_day_metadata(day_data);
    }

    Ok(Some(diag))
}

/// Geriye dönük kısa yardımcı: dijital PDF doğrudan çözüldüyse `true` döner.
pub fn extract_digital_pdf_text(path: &Path, db: &mut MenuDatabase) -> Result<bool> {
    Ok(parse_digital_pdf_with_diagnostics(path, db)?.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_ebys_and_signature_lines() {
        assert!(is_ebys_or_signature_line(
            "Bu belge 5070 sayılı Elektronik İmza Kanunu"
        ));
        assert!(is_ebys_or_signature_line("Doğrulama Kodu: ABCD-1234"));
        assert!(is_ebys_or_signature_line("Yurt Müdürü V. Ahmet Yılmaz"));
        assert!(!is_ebys_or_signature_line("Mercimek Çorbası / Ezogelin"));
        assert!(!is_ebys_or_signature_line("01.04.2026"));
    }

    #[test]
    fn clusters_rows_and_columns_from_coordinates() {
        let boxes = vec![
            TextBox {
                left: 50.0,
                right: 120.0,
                mid_y: 700.0,
                height: 12.0,
                text: "01.04.2026".into(),
            },
            TextBox {
                left: 200.0,
                right: 270.0,
                mid_y: 701.0,
                height: 12.0,
                text: "02.04.2026".into(),
            },
            TextBox {
                left: 50.0,
                right: 130.0,
                mid_y: 680.0,
                height: 12.0,
                text: "Mercimek Çorbası".into(),
            },
            TextBox {
                left: 200.0,
                right: 280.0,
                mid_y: 679.0,
                height: 12.0,
                text: "Tarhana Çorbası".into(),
            },
            TextBox {
                left: 50.0,
                right: 200.0,
                mid_y: 100.0,
                height: 10.0,
                text: "EBYS Doğrulama Kodu: XYZ".into(),
            },
        ];
        let vrows = group_into_visual_rows(boxes);
        let grid = rows_to_grid("Akşam Yemeği".into(), &vrows);
        assert_eq!(grid.rows.len(), 2);
        assert_eq!(grid.rows[0][0], "01.04.2026");
        assert_eq!(grid.rows[0][1], "02.04.2026");
        assert_eq!(grid.rows[1][0], "Mercimek Çorbası");
        assert_eq!(grid.rows[1][1], "Tarhana Çorbası");
    }
}
