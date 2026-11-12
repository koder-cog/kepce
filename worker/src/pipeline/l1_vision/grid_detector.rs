//! Tablo ızgarası ve hücre sınırları tespit modülü.
//!
//! Pano ve taranmış belgelerdeki yatay/dikey çizgileri adaptif ikileme ve
//! morfolojik 1D filtreleme ile tespit eder, satır ve sütun izdüşümlerini
//! hesaplayarak tabloyu hücrelere veya şeritlere böler.

use anyhow::{Context, Result};
use image::{DynamicImage, GenericImageView, GrayImage, ImageFormat, Rgb, RgbImage};
use std::io::Cursor;

/// Tablodaki tek bir hücrenin koordinatları ve görsel kırpımı.
#[derive(Debug, Clone)]
pub struct GridCellCrop {
    pub row_idx: usize,
    pub col_idx: usize,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub image_bytes: Vec<u8>,
    pub mime_type: String,
}

/// Tablo üzerinde tespit edilen ızgara yapısı ve tüm hücre kırpımları.
#[derive(Debug, Clone)]
pub struct DetectedTableGrid {
    pub rows: Vec<u32>,
    pub cols: Vec<u32>,
    pub cells: Vec<GridCellCrop>,
}

/// İntegral görüntü (Summed-Area Table) kullanarak hızlı adaptif eşikleme yapar.
///
/// Her piksel için `block_size x block_size` penceresindeki yerel ortalamayı O(1) sürede
/// hesaplar. Eğer `pixel < local_mean - c_offset` ise piksel 255 (çizgi/mürekkep), aksi halde 0 olur.
pub fn adaptive_threshold(gray: &GrayImage, block_size: u32, c_offset: i32) -> GrayImage {
    let (w, h) = gray.dimensions();
    if w == 0 || h == 0 {
        return GrayImage::new(0, 0);
    }

    // (w + 1) x (h + 1) boyutunda integral görüntü oluştur
    let stride = (w + 1) as usize;
    let mut integral = vec![0u64; stride * (h + 1) as usize];

    for y in 0..h {
        let mut row_sum = 0u64;
        let y_idx = (y + 1) as usize;
        let prev_y_idx = y as usize;
        for x in 0..w {
            let x_idx = (x + 1) as usize;
            row_sum += gray.get_pixel(x, y)[0] as u64;
            integral[y_idx * stride + x_idx] = integral[prev_y_idx * stride + x_idx] + row_sum;
        }
    }

    let mut out = GrayImage::new(w, h);
    let r = (block_size / 2) as i32;

    for y in 0..h {
        let y_i = y as i32;
        let y1 = (y_i - r).max(0) as usize;
        let y2 = (y_i + r + 1).min(h as i32) as usize;

        for x in 0..w {
            let x_i = x as i32;
            let x1 = (x_i - r).max(0) as usize;
            let x2 = (x_i + r + 1).min(w as i32) as usize;

            let count = ((x2 - x1) * (y2 - y1)) as u64;
            let sum = integral[y2 * stride + x2] + integral[y1 * stride + x1]
                - integral[y1 * stride + x2]
                - integral[y2 * stride + x1];

            let mean = (sum / count) as i32;
            let val = gray.get_pixel(x, y)[0] as i32;

            if val < mean - c_offset {
                out.put_pixel(x, y, image::Luma([255]));
            } else {
                out.put_pixel(x, y, image::Luma([0]));
            }
        }
    }

    out
}

/// 1D Yatay Morfolojik Açma (Opening = Erosion + Dilation).
///
/// Satır bazında `kernel_len` uzunluğundan kısa beyaz piksel dizilerini siler,
/// yalnızca uzun yatay çizgileri korur.
pub fn morphology_horizontal_open(bin: &GrayImage, kernel_len: u32) -> GrayImage {
    let (w, h) = bin.dimensions();
    let mut out = GrayImage::new(w, h);
    let k_len = kernel_len as usize;

    for y in 0..h {
        let mut x = 0;
        while x < w as usize {
            if bin.get_pixel(x as u32, y)[0] > 0 {
                let start = x;
                while x < w as usize && bin.get_pixel(x as u32, y)[0] > 0 {
                    x += 1;
                }
                let len = x - start;
                if len >= k_len {
                    for fill_x in start..x {
                        out.put_pixel(fill_x as u32, y, image::Luma([255]));
                    }
                }
            } else {
                x += 1;
            }
        }
    }

    out
}

/// 1D Dikey Morfolojik Açma (Opening = Erosion + Dilation).
///
/// Sütun bazında `kernel_len` uzunluğundan kısa beyaz piksel dizilerini siler,
/// yalnızca uzun dikey çizgileri korur.
pub fn morphology_vertical_open(bin: &GrayImage, kernel_len: u32) -> GrayImage {
    let (w, h) = bin.dimensions();
    let mut out = GrayImage::new(w, h);
    let k_len = kernel_len as usize;

    for x in 0..w {
        let mut y = 0;
        while y < h as usize {
            if bin.get_pixel(x, y as u32)[0] > 0 {
                let start = y;
                while y < h as usize && bin.get_pixel(x, y as u32)[0] > 0 {
                    y += 1;
                }
                let len = y - start;
                if len >= k_len {
                    for fill_y in start..y {
                        out.put_pixel(x, fill_y as u32, image::Luma([255]));
                    }
                }
            } else {
                y += 1;
            }
        }
    }

    out
}

/// İzdüşüm dizisindeki tepeleri bulur ve birbirine yakın indeksleri kümeleyerek tekil çizgiye indirir.
pub fn find_projection_peaks(proj: &[u32], min_val: u32, min_gap: usize) -> Vec<u32> {
    let mut peaks = Vec::new();
    for (i, &val) in proj.iter().enumerate() {
        if val >= min_val {
            peaks.push(i as u32);
        }
    }

    if peaks.is_empty() {
        return Vec::new();
    }

    let mut clusters = Vec::new();
    let mut curr_cluster = vec![peaks[0]];

    for &p in &peaks[1..] {
        if (p - curr_cluster.last().copied().unwrap_or(0)) as usize <= min_gap {
            curr_cluster.push(p);
        } else {
            let center = (curr_cluster.iter().map(|&v| v as u64).sum::<u64>()
                / curr_cluster.len() as u64) as u32;
            clusters.push(center);
            curr_cluster.clear();
            curr_cluster.push(p);
        }
    }

    if !curr_cluster.is_empty() {
        let center = (curr_cluster.iter().map(|&v| v as u64).sum::<u64>()
            / curr_cluster.len() as u64) as u32;
        clusters.push(center);
    }

    clusters
}

/// Verilen görsel üzerinde tablo ızgarasını (satır ve sütun çizgilerini) tespit eder ve hücreleri kırpar.
pub fn detect_table_grid(img: &DynamicImage) -> Result<DetectedTableGrid> {
    let (w, h) = img.dimensions();
    if w < 50 || h < 50 {
        anyhow::bail!("Görsel boyutları tablo tespiti için çok küçük: {}x{}", w, h);
    }

    let gray = img.to_luma8();
    let scale = (w.max(h) as f32) / 2048.0;

    // 1. Adaptif ikileme
    let block_size = ((31.0 * scale).round() as u32).max(15) | 1;
    let binary = adaptive_threshold(&gray, block_size, 6);

    // 2. Yönlü morfolojik çizgiler
    let h_len = ((26.0 * scale).round() as u32).max(16);
    let v_len = ((22.0 * scale).round() as u32).max(14);
    let horiz_lines = morphology_horizontal_open(&binary, h_len);
    let vert_lines = morphology_vertical_open(&binary, v_len);

    // 3. Yatay ve dikey izdüşümler
    let mut h_proj = vec![0u32; h as usize];
    for y in 0..h {
        let mut count = 0u32;
        for x in 0..w {
            if horiz_lines.get_pixel(x, y)[0] > 0 {
                count += 1;
            }
        }
        h_proj[y as usize] = count;
    }

    let mut v_proj = vec![0u32; w as usize];
    for x in 0..w {
        let mut count = 0u32;
        for y in 0..h {
            if vert_lines.get_pixel(x, y)[0] > 0 {
                count += 1;
            }
        }
        v_proj[x as usize] = count;
    }

    // 4. Tepe noktalarını ve çizgi koordinatlarını kümele
    let min_h_line_w = (w as f32 * 0.12).max(40.0) as u32;
    let min_v_line_h = (h as f32 * 0.10).max(30.0) as u32;

    let row_gap = ((15.0 * scale).round() as usize).max(8);
    let col_gap = ((20.0 * scale).round() as usize).max(10);

    let mut rows = find_projection_peaks(&h_proj, min_h_line_w, row_gap);
    let mut cols = find_projection_peaks(&v_proj, min_v_line_h, col_gap);

    // Tablonun başladığı ve bittiği sol ve sağ X sınırlarını yatay çizgilerden bul
    let mut table_left = 0u32;
    let mut table_right = w.saturating_sub(1);
    if rows.len() >= 2 {
        let table_top = rows[0] as usize;
        let table_bottom = (*rows.last().unwrap()) as usize;
        let mut min_x = w;
        let mut max_x = 0;
        for y in table_top..=table_bottom {
            for x in 0..w {
                if horiz_lines.get_pixel(x, y as u32)[0] > 0 {
                    if x < min_x {
                        min_x = x;
                    }
                    if x > max_x {
                        max_x = x;
                    }
                }
            }
        }
        if max_x > min_x && (max_x - min_x) > (w / 3) {
            table_left = min_x;
            table_right = max_x;
        }
    }

    // Eğer dikey sütun çizgisi az tespit edildiyse (kesikli/silik sütun çizgileri),
    // tablo genişliğini haftalık 7 gün sütununa matematiksel olarak dilimle
    if cols.len() < 4 && table_right > table_left {
        let table_w = (table_right - table_left) as f32;
        let day_w = table_w / 7.0;
        cols = (0..=7)
            .map(|i| (table_left as f32 + i as f32 * day_w).round() as u32)
            .collect();
    } else {
        if cols.len() < 2 {
            cols = vec![table_left, table_right];
        }
    }

    if rows.len() < 2 {
        rows = vec![0, h.saturating_sub(1)];
    }

    // 5. Hücreleri kırp
    let mut cells = Vec::new();
    for i in 0..(rows.len().saturating_sub(1)) {
        let y1 = rows[i];
        let y2 = rows[i + 1];
        let cell_h = y2.saturating_sub(y1);
        if cell_h < 12 {
            continue;
        }

        for j in 0..(cols.len().saturating_sub(1)) {
            let x1 = cols[j];
            let x2 = cols[j + 1];
            let cell_w = x2.saturating_sub(x1);
            if cell_w < 16 {
                continue;
            }

            let crop = img.crop_imm(x1, y1, cell_w, cell_h);
            let mut buf = Vec::new();
            crop.write_to(&mut Cursor::new(&mut buf), ImageFormat::Jpeg)
                .context("Hücre görseli JPEG olarak kodlanamadı")?;

            cells.push(GridCellCrop {
                row_idx: i,
                col_idx: j,
                x: x1,
                y: y1,
                width: cell_w,
                height: cell_h,
                image_bytes: buf,
                mime_type: "image/jpeg".to_string(),
            });
        }
    }

    Ok(DetectedTableGrid { rows, cols, cells })
}

/// Tespit edilen satır ve sütun çizgilerini görsel üzerinde renkli olarak çizer.
/// Kırmızı çizgiler sütunları, mavi çizgiler satırları gösterir.
pub fn generate_debug_grid_overlay(img: &DynamicImage, grid: &DetectedTableGrid) -> RgbImage {
    let mut rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();

    // Sütunlar (Kırmızı)
    let red = Rgb([255, 0, 0]);
    for &col_x in &grid.cols {
        if col_x < w {
            for y in 0..h {
                rgb.put_pixel(col_x, y, red);
                if col_x + 1 < w {
                    rgb.put_pixel(col_x + 1, y, red);
                }
            }
        }
    }

    // Satırlar (Mavi)
    let blue = Rgb([0, 80, 255]);
    for &row_y in &grid.rows {
        if row_y < h {
            for x in 0..w {
                rgb.put_pixel(x, row_y, blue);
                if row_y + 1 < h {
                    rgb.put_pixel(x, row_y + 1, blue);
                }
            }
        }
    }

    rgb
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn test_adaptive_threshold_synthetic() {
        let mut gray = GrayImage::new(100, 100);
        // Beyaz arka plan
        for p in gray.pixels_mut() {
            *p = Luma([240]);
        }
        // Siyah yatay çizgi
        for x in 20..80 {
            gray.put_pixel(x, 50, Luma([20]));
        }

        let bin = adaptive_threshold(&gray, 15, 6);
        assert_eq!(bin.get_pixel(50, 50)[0], 255);
        assert_eq!(bin.get_pixel(50, 20)[0], 0);
    }

    #[test]
    fn test_horizontal_and_vertical_morphology() {
        let mut bin = GrayImage::new(100, 100);
        // 40 piksel uzunluğunda yatay çizgi
        for x in 10..50 {
            bin.put_pixel(x, 20, Luma([255]));
        }
        // 5 piksel uzunluğunda küçük gürültü noktası
        for x in 60..65 {
            bin.put_pixel(x, 20, Luma([255]));
        }

        let opened = morphology_horizontal_open(&bin, 20);
        assert_eq!(opened.get_pixel(30, 20)[0], 255); // Uzun çizgi korundu
        assert_eq!(opened.get_pixel(62, 20)[0], 0); // Kısa gürültü silindi
    }

    #[test]
    fn test_find_projection_peaks_clustering() {
        let mut proj = vec![0u32; 100];
        // 20 etrafında tepe (19, 20, 21)
        proj[19] = 100;
        proj[20] = 150;
        proj[21] = 100;
        // 60 etrafında tepe (59, 60)
        proj[59] = 120;
        proj[60] = 130;

        let peaks = find_projection_peaks(&proj, 50, 5);
        assert_eq!(peaks.len(), 2);
        assert_eq!(peaks[0], 20);
        assert_eq!(peaks[1], 59); // veya 60
    }

    #[test]
    fn test_detect_grid_on_real_corum_board() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = manifest_dir.parent().unwrap_or(manifest_dir);
        let path = root.join(".scratch/parsing-test-20261031/inputs/corum_0deg_corrected.jpg");
        if !path.exists() {
            eprintln!("Test görseli bulunamadı, test atlanıyor: {:?}", path);
            return;
        }

        let img = image::open(&path).expect("Görsel açılamadı");
        let grid = detect_table_grid(&img).expect("Izgara tespiti başarısız");

        eprintln!("ÇORUM IZGARA ANALİZİ:");
        eprintln!("  Görsel boyutları: {}x{}", img.width(), img.height());
        eprintln!(
            "  Tespit edilen satır çizgisi sayısı: {} adet {:?}",
            grid.rows.len(),
            grid.rows
        );
        eprintln!(
            "  Tespit edilen sütun çizgisi sayısı: {} adet {:?}",
            grid.cols.len(),
            grid.cols
        );
        eprintln!("  Kırpılan toplam hücre sayısı: {}", grid.cells.len());

        assert!(grid.rows.len() >= 2, "En az 2 satır çizgisi bulunmalı");
        assert!(grid.cols.len() >= 2, "En az 2 sütun çizgisi bulunmalı");
        assert!(!grid.cells.is_empty(), "En az 1 hücre kırpılmalı");

        // Hata ayıklama görselleştirmesini kaydet
        let staging_dir = root.join("target/staging/debug");
        let _ = std::fs::create_dir_all(&staging_dir);
        let overlay = generate_debug_grid_overlay(&img, &grid);
        let overlay_path = staging_dir.join("corum_grid_overlay.jpg");
        overlay.save(&overlay_path).expect("Overlay kaydedilemedi");
        eprintln!("  Overlay kaydedildi: {:?}", overlay_path);

        // İlk birkaç hücre kırpımını kaydet
        for (idx, cell) in grid.cells.iter().take(3).enumerate() {
            let cell_path =
                staging_dir.join(format!("cell_r{}_c{}.jpg", cell.row_idx, cell.col_idx));
            std::fs::write(&cell_path, &cell.image_bytes).expect("Hücre kaydedilemedi");
            eprintln!(
                "  Hücre {} kaydedildi ({}x{} px): {:?}",
                idx, cell.width, cell.height, cell_path
            );
        }
    }

    #[test]
    fn test_detect_grid_on_afyon_and_mart() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = manifest_dir.parent().unwrap_or(manifest_dir);
        for name in &["afyon_0deg_corrected.jpg", "mart_aksam_rendered.png"] {
            let path = root
                .join(".scratch/parsing-test-20261031/inputs")
                .join(name);
            if !path.exists() {
                continue;
            }
            let img = image::open(&path).expect("Görsel açılamadı");
            let grid = detect_table_grid(&img).expect("Izgara tespiti başarısız");
            eprintln!("TEST {}: {}x{}", name, img.width(), img.height());
            eprintln!("  Satır çizgisi sayısı: {} adet", grid.rows.len());
            eprintln!("  Sütun çizgisi sayısı: {} adet", grid.cols.len());
            eprintln!("  Kırpılan toplam hücre sayısı: {}", grid.cells.len());
            assert!(grid.rows.len() >= 2);
            assert!(grid.cols.len() >= 2);
        }
    }
}
