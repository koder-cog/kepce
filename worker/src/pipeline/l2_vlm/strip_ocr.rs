//! Atomik şerit ve hücre OCR çıkarım modülü.
//!
//! Tespit edilen tablo ızgarasındaki hücre görsellerini minimal bir istem ile
//! yerel VLM'e (`llama-server`) iletir. Boş veya metinsiz hücreleri hızlı görsel varyans
//! denetimiyle tespit ederek gereksiz çıkarım maliyetini önler.

use anyhow::Result;
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use reqwest::Client;
use std::sync::Arc;
use tokio::sync::Semaphore;

use super::{LlmRequest, llama_local};
use crate::pipeline::l1_vision::grid_detector::GridCellCrop;

/// Tek bir hücre için OCR sonucu.
#[derive(Debug, Clone, Default)]
pub struct CellOcrResult {
    pub row_idx: usize,
    pub col_idx: usize,
    pub raw_text: String,
    pub lines: Vec<String>,
    pub is_empty: bool,
}

/// Hücre görselinin boş (düz renk, metinsiz arka plan veya çerçeve) olup olmadığını denetler.
///
/// Gri tonlama varyansı çok düşükse (< 3.5) veya piksel parlaklığı homojense
/// VLM çağrısına girmeden doğrudan boş olarak işaretler.
pub fn is_cell_visually_blank(bytes: &[u8]) -> bool {
    let img = match image::load_from_memory(bytes) {
        Ok(im) => im.to_luma8(),
        Err(_) => return true,
    };

    let (w, h) = img.dimensions();
    let total = (w * h) as f64;
    if total < 64.0 {
        return true;
    }

    // Ortalama parlaklık
    let mut sum = 0.0f64;
    for p in img.pixels() {
        sum += p[0] as f64;
    }
    let mean = sum / total;

    // Standart sapma / varyans
    let mut variance_sum = 0.0f64;
    for p in img.pixels() {
        let diff = p[0] as f64 - mean;
        variance_sum += diff * diff;
    }
    let std_dev = (variance_sum / total).sqrt();

    // Çok düzgün arka plan (neredeyse tek renk) veya tamamen beyaz/siyah
    std_dev < 3.2
}

/// Modelden dönen yanıttaki şablonik dolguları ve hata metinlerini temizler.
pub fn clean_ocr_text(raw: &str) -> String {
    let raw_trimmed = raw.trim();
    if raw_trimmed.is_empty() {
        return String::new();
    }

    let lower = raw_trimmed.to_lowercase();
    if lower == "yok" || lower == "yok." {
        return String::new();
    }

    let mut cleaned_lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let trimmed_lower = trimmed.to_lowercase();

        if trimmed.is_empty()
            || trimmed_lower.starts_with("görseldeki yazıyı")
            || trimmed_lower.contains("metin bulunmamaktadır")
            || trimmed_lower.contains("yazı bulunmamaktadır")
            || trimmed_lower.contains("yazı yok")
            || trimmed_lower.contains("görselde metin yok")
            || trimmed_lower == "yok"
            || trimmed_lower == "yok."
            || trimmed.starts_with("```")
        {
            continue;
        }

        let dish_line = trimmed
            .trim_start_matches('*')
            .trim_start_matches('-')
            .trim_start_matches('•')
            .trim_start_matches('⁃')
            .trim();

        if !dish_line.is_empty() {
            cleaned_lines.push(dish_line.to_string());
        }
    }

    cleaned_lines.join("\n")
}

/// Tek bir hücre için atomik OCR çağrısı yürütür.
pub async fn ocr_single_cell(client: &Client, cell: &GridCellCrop) -> Result<CellOcrResult> {
    if is_cell_visually_blank(&cell.image_bytes) {
        return Ok(CellOcrResult {
            row_idx: cell.row_idx,
            col_idx: cell.col_idx,
            raw_text: String::new(),
            lines: Vec::new(),
            is_empty: true,
        });
    }

    let base64_data = BASE64.encode(&cell.image_bytes);
    let prompt = "Bu görsel parçasındaki tüm metinleri satır satır yaz.\n\
                  Yemek isimlerini ve varsa gramaj veya kalori sayılarını olduğu gibi aktar.\n\
                  Görselde yazı yoksa sadece \"YOK\" yaz.\n\
                  Yorum yapma, sadece metni ver.";

    let req = LlmRequest {
        prompt,
        mime_type: &cell.mime_type,
        base64_data: &base64_data,
        input_type: "image",
        schema: None,
    };

    let raw = llama_local::call_llama_server(client, &req).await?;
    let cleaned = clean_ocr_text(&raw);
    let lines: Vec<String> = cleaned
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();

    let is_empty = lines.is_empty();

    Ok(CellOcrResult {
        row_idx: cell.row_idx,
        col_idx: cell.col_idx,
        raw_text: cleaned,
        lines,
        is_empty,
    })
}

/// Tüm ızgara hücrelerini eşzamanlılık sınırı dahilinde işler.
pub async fn ocr_grid_cells(
    client: &Client,
    cells: &[GridCellCrop],
    concurrency: usize,
) -> Vec<CellOcrResult> {
    let client = Arc::new(client.clone());
    let sem = Arc::new(Semaphore::new(concurrency.max(1)));
    let mut handles = Vec::with_capacity(cells.len());

    for cell in cells {
        let cell = cell.clone();
        let client = Arc::clone(&client);
        let sem = Arc::clone(&sem);

        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire().await;
            match ocr_single_cell(&client, &cell).await {
                Ok(res) => res,
                Err(e) => {
                    tracing::warn!(
                        "Hücre (r{}, c{}) OCR hatası: {}",
                        cell.row_idx,
                        cell.col_idx,
                        e
                    );
                    CellOcrResult {
                        row_idx: cell.row_idx,
                        col_idx: cell.col_idx,
                        raw_text: String::new(),
                        lines: Vec::new(),
                        is_empty: true,
                    }
                }
            }
        }));
    }

    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        if let Ok(res) = handle.await {
            results.push(res);
        }
    }

    // Koordinatlara göre sırala (row_idx, col_idx)
    results.sort_by_key(|c| (c.row_idx, c.col_idx));
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_ocr_text_removes_slop_and_boilerplate() {
        let input = "Görseldeki yazıyı aynen aktar. Sadece metni ver.\n\
                     Mercimek Çorbası\n\
                     *Orman Kebabı\n\
                     Pirinç Pilavı\n\
                     Ayran\n\
                     **Görselde herhangi bir metin bulunmamaktadır.**";

        let cleaned = clean_ocr_text(input);
        let lines: Vec<&str> = cleaned.lines().collect();
        assert_eq!(
            lines,
            vec!["Mercimek Çorbası", "Orman Kebabı", "Pirinç Pilavı", "Ayran"]
        );
    }

    #[test]
    fn test_clean_ocr_text_empty_when_no_text() {
        let input =
            "Bu görselde herhangi bir yazı bulunmamaktadır. Görsel sadece çerçeve göstermektedir.";
        assert_eq!(clean_ocr_text(input), "");

        let input_yok = "YOK.";
        assert_eq!(clean_ocr_text(input_yok), "");
    }
}
