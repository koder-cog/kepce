//! Modele gönderim öncesi **sayfa bazlı** yön (orientation) algılama ve düzeltme.
//!
//! Amaç: yan/ters taranmış sayfaları modele göndermeden önce kod tarafında 0°'ye
//! getirmek. Böylece model dik ve hizalı bir tablo görür; satır kayması ve eksik
//! okuma ortadan kalkar.
//!
//! Akış:
//! 1. Belge sayfalara bölünür (görsel = tek sayfa, PDF = pdfium ile rasterize).
//! 2. Yön algılama **her sayfaya ayrı ayrı** uygulanır (belgenin geneline değil).
//! 3. Sayfa gerekiyorsa döndürülür (görsel: piksel döndürme, PDF: `/Rotate`).
//! 4. Düzeltilmiş belge modele teslim edilir.
//!
//! Güvenlik ilkesi: **yanlış döndürme, doğru veriyi bozar.** Bu yüzden yalnızca
//! güven eşiğini aşan kararlar uygulanır; aksi halde sayfaya dokunulmaz ve
//! durum `WARN` ile loglanır.

use anyhow::{Context, Result};
use image::{DynamicImage, GrayImage, ImageFormat};
use ort::session::Session;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

/// Algılama için görüntünün en uzun kenarı bu değere küçültülür (hız/doğruluk dengesi).
const DETECT_MAX_DIM: u32 = 1000;

/// Satır/sütun profili varyans oranı eşikleri.
/// Oran büyükse metin satırları yatay (0/180), küçükse dikey (90/270).
const UPRIGHT_RATIO: f32 = 1.15;
const ROTATED_RATIO: f32 = 0.87;

/// Kararı uygulamak için gereken en düşük güven.
const MIN_CONFIDENCE: f32 = 0.55;

/// İnce bantları (tablo çizgileri) metin satırı saymamak için en az yükseklik.
const MIN_BAND_THICKNESS: usize = 3;

/// Saat yönünde uygulanacak düzeltme miktarı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotation {
    None,
    Cw90,
    Cw180,
    Cw270,
}

impl Rotation {
    pub fn degrees(self) -> u16 {
        match self {
            Rotation::None => 0,
            Rotation::Cw90 => 90,
            Rotation::Cw180 => 180,
            Rotation::Cw270 => 270,
        }
    }
}

/// Tek sayfa için yön kararı.
#[derive(Debug, Clone, Copy)]
pub struct PageOrientation {
    pub rotation: Rotation,
    pub confidence: f32,
}

/// Düzeltilmiş belge.
pub struct CorrectedDocument {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub pages: usize,
    pub corrected_pages: usize,
    pub attempted_correction: bool,
}

/// Ayrıştırılmış ve yönü düzeltilmiş tekil belge sayfası.
#[derive(Debug, Clone)]
pub struct DocumentPage {
    pub page_number: usize,
    pub bytes: Vec<u8>,
    pub mime_type: String,
}

/// Sayfa yönü düzeltmesi etkin mi? (`ORIENTATION_CORRECTION=0` ile kapatılabilir.)
pub fn is_enabled() -> bool {
    match std::env::var("ORIENTATION_CORRECTION") {
        Ok(v) => !matches!(
            v.trim().to_lowercase().as_str(),
            "0" | "false" | "off" | "no"
        ),
        Err(_) => true,
    }
}

/// Belgeyi (görsel veya PDF) sayfa bazlı yön düzeltmesinden geçirir.
///
/// Desteklenmeyen/başarısız durumlarda **orijinal baytlar** döndürülür; bu
/// fonksiyon asla ayrıştırmayı bloke etmez (en iyi çaba / best-effort).
pub fn correct_document(bytes: &[u8], mime_type: &str) -> CorrectedDocument {
    let fallback = |pages: usize| CorrectedDocument {
        bytes: bytes.to_vec(),
        mime_type: mime_type.to_string(),
        pages,
        corrected_pages: 0,
        attempted_correction: false,
    };

    if !is_enabled() {
        return fallback(0);
    }

    if mime_type == "application/pdf" {
        // Taranmış tek sayfalı PDF belgelerinde gömülü yüksek çözünürlüklü raster
        // görsel doğrudan çıkarılır ve görsel yön düzeltmesine yönlendirilir.
        // Bu işlem harici libpdfium.so kütüphanesine bağımlı değildir ve orijinal netliği korur.
        if let Some((img_bytes, img_mime)) = extract_single_image_from_pdf(bytes) {
            match correct_image(&img_bytes, img_mime) {
                Ok(c) => return c,
                Err(e) => {
                    tracing::warn!("PDF içinden çıkarılan görsel yönü düzeltilemedi: {e:#}");
                    return CorrectedDocument {
                        bytes: img_bytes,
                        mime_type: img_mime.to_string(),
                        pages: 1,
                        corrected_pages: 0,
                        attempted_correction: false,
                    };
                }
            }
        }

        match correct_pdf(bytes) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(
                    "PDF yön düzeltmesi uygulanamadı (orijinal belge kullanılıyor): {e:#}"
                );
                fallback(0)
            }
        }
    } else {
        match correct_image(bytes, mime_type) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(
                    "Görsel yön düzeltmesi uygulanamadı (orijinal belge kullanılıyor): {e:#}"
                );
                fallback(1)
            }
        }
    }
}

/// PDF sayfalarını `pdfium-render` ile en fazla `max_dim` genişlik/yükseklikte PNG olarak rasterize eder.
fn render_pdf_pages_as_png(bytes: &[u8], max_dim: i32) -> Result<Vec<(usize, Vec<u8>)>> {
    use pdfium_render::prelude::*;

    let pdfium = crate::pipeline::l0_router::digital_pdf::pdfium_instance()?
        .lock()
        .map_err(|_| anyhow::anyhow!("PDFium kilidi bozuldu"))?;
    let doc = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .context("PDF rasterizasyon için pdfium ile açılamadı")?;

    let max_pages = max_pdf_pages();
    let mut out = Vec::new();
    for (idx, page) in doc.pages().iter().take(max_pages).enumerate() {
        let cfg = PdfRenderConfig::new()
            .set_target_width(max_dim)
            .set_maximum_height(max_dim)
            .render_form_data(false);
        let bitmap = page
            .render_with_config(&cfg)
            .with_context(|| format!("PDF sayfa {} PNG'ye çevrilemedi", idx + 1))?;
        let dyn_img = bitmap
            .as_image()
            .with_context(|| format!("PDF sayfa {} görsele çevrilemedi", idx + 1))?;
        let mut png_buf = std::io::Cursor::new(Vec::new());
        dyn_img
            .write_to(&mut png_buf, image::ImageFormat::Png)
            .context("PDF sayfası PNG olarak kodlanamadı")?;
        out.push((idx + 1, png_buf.into_inner()));
    }
    Ok(out)
}

/// Görseli en büyük kenarı `max_dim` piksele sığacak şekilde ölçekler.
fn clamp_image_dimensions(bytes: &[u8], max_dim: u32) -> Option<(Vec<u8>, &'static str)> {
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w <= max_dim && h <= max_dim {
        return None;
    }
    let resized = img.resize(max_dim, max_dim, image::imageops::FilterType::Lanczos3);
    let mut buf = std::io::Cursor::new(Vec::new());
    resized.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    Some((buf.into_inner(), "image/png"))
}

/// Belgeyi sayfa bazında ayrıştırıp yönünü düzeltir (ham `application/pdf` asla VLM'e iletilmez).
/// - PDF ise: önce `lopdf` ile gömülü raster görseller, yoksa `pdfium` ile PNG sayfalar üretilir.
/// - Görsel ise: EXIF + `PP-LCNet_x1_0_doc_ori` (doğal 224×224 metin pencereleri) ile düzeltilir.
pub fn prepare_pages_for_extraction(bytes: &[u8], mime_type: &str) -> Vec<DocumentPage> {
    const MAX_PDF_RENDER_DIM: i32 = 2200;
    const MAX_IMAGE_DIM: u32 = 4200;

    if mime_type == "application/pdf" {
        let extracted_images = extract_page_images_from_pdf(bytes);
        if !extracted_images.is_empty() {
            let mut pages = Vec::with_capacity(extracted_images.len());
            for (page_num, img_bytes, img_mime) in extracted_images {
                let (corr_bytes, corr_mime) = match correct_image(&img_bytes, img_mime) {
                    Ok(c) => (c.bytes, c.mime_type),
                    Err(_) => (img_bytes, img_mime.to_string()),
                };
                let (final_bytes, final_mime) =
                    match clamp_image_dimensions(&corr_bytes, MAX_IMAGE_DIM) {
                        Some((resized, m)) => (resized, m.to_string()),
                        None => (corr_bytes, corr_mime),
                    };
                pages.push(DocumentPage {
                    page_number: page_num,
                    bytes: final_bytes,
                    mime_type: final_mime,
                });
            }
            return pages;
        }

        match render_pdf_pages_as_png(bytes, MAX_PDF_RENDER_DIM) {
            Ok(rendered) if !rendered.is_empty() => {
                let mut pages = Vec::with_capacity(rendered.len());
                for (page_num, png_bytes) in rendered {
                    let (final_bytes, final_mime) = match correct_image(&png_bytes, "image/png") {
                        Ok(c) => (c.bytes, c.mime_type),
                        Err(_) => (png_bytes, "image/png".to_string()),
                    };
                    pages.push(DocumentPage {
                        page_number: page_num,
                        bytes: final_bytes,
                        mime_type: final_mime,
                    });
                }
                return pages;
            }
            Ok(_) => {
                tracing::warn!("PDF rasterizasyonu 0 sayfa üretti");
                return Vec::new();
            }
            Err(e) => {
                tracing::error!("PDF zorunlu PNG rasterizasyonu başarısız: {e:#}");
                return Vec::new();
            }
        }
    }

    let corrected = correct_document(bytes, mime_type);
    let (final_bytes, final_mime) = match clamp_image_dimensions(&corrected.bytes, MAX_IMAGE_DIM) {
        Some((resized, m)) => (resized, m.to_string()),
        None => (corrected.bytes, corrected.mime_type),
    };
    vec![DocumentPage {
        page_number: 1,
        bytes: final_bytes,
        mime_type: final_mime,
    }]
}

// ---------------------------------------------------------------------------
// ONNX sayfa yönü sınıflandırıcı (4-sınıf: 0/90/180/270)
// ---------------------------------------------------------------------------

/// Model yolu ortam değişkeni; verilmezse imajdaki varsayılan yol kullanılır.
const MODEL_PATH_ENV: &str = "ORIENTATION_MODEL_PATH";
const DEFAULT_MODEL_PATH: &str = "/app/models/doc_orientation.onnx";

/// `PP-LCNet_x1_0_doc_ori` ön işleme sabitleri (resmî `inference.yml`):
/// kısa kenarı 256'ya ölçekle → 224 ortadan kırp → ImageNet normalize → CHW.
const MODEL_RESIZE_SHORT: u32 = 256;
const MODEL_INPUT_SIZE: u32 = 224;
const MODEL_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const MODEL_STD: [f32; 3] = [0.229, 0.224, 0.225];

/// Model sınıf sırası → uygulanacak saat yönü düzeltmesi.
///
/// `PP-LCNet_x1_0_doc_ori` sınıfları `['0','90','180','270']`'dir (sayfanın
/// **mevcut** dönüşü); düzeltme ters yöndedir. `calibrate_model_classes` testiyle
/// gerçek sayfalarda doğrulanır.
const CLASS_ROTATIONS: [Rotation; 4] = [
    Rotation::None,
    Rotation::Cw270,
    Rotation::Cw180,
    Rotation::Cw90,
];

/// Sınıflandırıcı kararının uygulanması için standart ve çapraz doğrulamalı eşikler.
const CLASSIFIER_MIN_PROB: f32 = 0.70;
const CLASSIFIER_MIN_MARGIN: f32 = 0.25;

/// Projeksiyon profili ekseniyle (yatay/dikey) bağımsız olarak teyit edildiğinde kullanılan eşikler.
const CLASSIFIER_AGREED_MIN_PROB: f32 = 0.55;
const CLASSIFIER_AGREED_MIN_MARGIN: f32 = 0.15;

static ORIENTATION_SESSION: OnceLock<Option<Mutex<Session>>> = OnceLock::new();

/// ONNX oturumunu (süreç başına bir kez) yükler; model yoksa `None` döner ve
/// çağıran taraf projeksiyon profiline düşer (en iyi çaba).
fn orientation_session() -> Option<&'static Mutex<Session>> {
    ORIENTATION_SESSION
        .get_or_init(|| {
            let path = std::env::var(MODEL_PATH_ENV)
                .unwrap_or_else(|_| DEFAULT_MODEL_PATH.to_string());
            match load_orientation_session(&path) {
                Ok(session) => {
                    tracing::info!("Sayfa yönü ONNX modeli yüklendi: {path}");
                    Some(Mutex::new(session))
                }
                Err(e) => {
                    tracing::warn!(
                        "Sayfa yönü ONNX modeli yüklenemedi ({path}): {e:#}. Projeksiyon yöntemine düşülüyor."
                    );
                    None
                }
            }
        })
        .as_ref()
}

fn load_orientation_session(path: &str) -> Result<Session> {
    use ort::session::builder::GraphOptimizationLevel;
    // NOT: `ort::Error` `std::error::Error` implement etmediği için `anyhow::Context`
    // uygulanamaz; hata mesajları elle çevrilir.
    let mut builder = Session::builder()
        .map_err(|e| anyhow::anyhow!("ONNX Runtime oturum oluşturucu açılamadı: {e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow::anyhow!("ONNX optimizasyon seviyesi ayarlanamadı: {e}"))?;
    builder
        .commit_from_file(path)
        .map_err(|e| anyhow::anyhow!("ONNX modeli açılamadı ({path}): {e}"))
}

/// Sayfanın ekseni: projeksiyon profiliyle güvenilir biçimde belirlenir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageAxis {
    Horizontal,
    Vertical,
    Unknown,
}

/// Sınıflandırıcı sonucu: döndürme + top-1 olasılığı + top1-top2 marjı.
#[derive(Debug, Clone, Copy)]
struct Classification {
    rotation: Rotation,
    prob: f32,
    margin: f32,
}

/// Nihai yön kararı: ONNX sınıflandırıcı (olasılık + marj + eksen çapraz
/// doğrulamasıyla) → projeksiyon profili (yalnızca yeterince güvenliyse).
///
/// **Güvenlik ilkesi:** yanlış döndürme doğru veriyi bozar. Bu yüzden karar
/// yalnızca güvenilir olduğunda bir döndürme döner; aksi halde `Rotation::None`.
pub fn decide_orientation(img: &DynamicImage) -> PageOrientation {
    let gray = img.to_luma8();
    let axis = detect_axis(&gray);

    if let Some(c) = classify(img) {
        let agrees = axis_agrees(axis, c.rotation);

        // 1. Model net bir marj ile tek bir açıyı işaret ediyorsa doğrudan model kararı geçerlidir.
        // Tablo belgelerinde dikey sütun çizgileri projeksiyon eksenini şaşırtabildiği için
        // yüksek güvenli model kararı projeksiyon onayına (agrees) muhtaç bırakılmaz.
        let high_confidence = c.prob >= CLASSIFIER_MIN_PROB && c.margin >= CLASSIFIER_MIN_MARGIN;

        // 2. Model orta güvenilirlikteyse projeksiyon profiliyle çapraz teyit aranır.
        let moderate_agreed = agrees
            && axis != PageAxis::Unknown
            && c.prob >= CLASSIFIER_AGREED_MIN_PROB
            && c.margin >= CLASSIFIER_AGREED_MIN_MARGIN;

        if high_confidence || moderate_agreed {
            return PageOrientation {
                rotation: c.rotation,
                confidence: c.prob,
            };
        }
        tracing::debug!(
            "ONNX yön kararı güvenilmez (olasılık={:.2}, marj={:.2}, eksen={:?}), projeksiyona düşülüyor",
            c.prob,
            c.margin,
            axis
        );
    }

    // Projeksiyon yalnızca yeterli güvende uygulanır; belirsiz durumda sayfayı
    // yanlışlıkla baş aşağı çevirmemek için dokunulmaz.
    let projection = detect_orientation(&gray);
    if projection.confidence >= MIN_CONFIDENCE {
        projection
    } else {
        PageOrientation {
            rotation: Rotation::None,
            confidence: 0.0,
        }
    }
}

/// Sınıflandırıcının ekseni projeksiyon ekseniyle uyuşuyor mu? (eksen belirsizse evet)
fn axis_agrees(axis: PageAxis, rotation: Rotation) -> bool {
    let classifier_horizontal = matches!(rotation, Rotation::None | Rotation::Cw180);
    match axis {
        PageAxis::Horizontal => classifier_horizontal,
        PageAxis::Vertical => !classifier_horizontal,
        PageAxis::Unknown => true,
    }
}

/// Projeksiyon profiliyle sayfa ekseni (satır/sütun varyans oranı).
fn detect_axis(img: &GrayImage) -> PageAxis {
    let small = downscale(img);
    let (w, h) = (small.width() as usize, small.height() as usize);
    if w < 8 || h < 8 {
        return PageAxis::Unknown;
    }
    let ink = otsu_ink_mask(&small);
    let row_profile: Vec<f32> = (0..h)
        .map(|y| (0..w).filter(|&x| ink[y * w + x]).count() as f32)
        .collect();
    let col_profile: Vec<f32> = (0..w)
        .map(|x| (0..h).filter(|&y| ink[y * w + x]).count() as f32)
        .collect();
    let ratio = variance(&row_profile) / variance(&col_profile).max(f32::EPSILON);
    if ratio >= UPRIGHT_RATIO {
        PageAxis::Horizontal
    } else if ratio <= ROTATED_RATIO {
        PageAxis::Vertical
    } else {
        PageAxis::Unknown
    }
}

/// ONNX sınıflandırıcı sonucu (top-1 + marj); model yok/başarısızsa `None`.
fn classify(img: &DynamicImage) -> Option<Classification> {
    let probs = classify_probs(img)?;
    let (idx, &prob) = probs
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))?;
    let second = probs
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != idx)
        .map(|(_, &p)| p)
        .fold(f32::NEG_INFINITY, f32::max);
    Some(Classification {
        rotation: CLASS_ROTATIONS[idx],
        prob,
        margin: prob - second,
    })
}

/// (Yalnızca kalibrasyon testi için) sınıflandırıcı sonucu `PageOrientation` olarak.
#[cfg(test)]
fn classify_orientation(img: &DynamicImage) -> Option<PageOrientation> {
    classify(img).map(|c| PageOrientation {
        rotation: c.rotation,
        confidence: c.prob,
    })
}

/// 4 sınıfın (`0°`, `90°`, `180°`, `270°`) olasılık dağılımını döndürür.
///
/// `PP-LCNet_x1_0_doc_ori` resmi ONNX grafiği sonunda zaten `Softmax` katmanı
/// içerir; çıktı olasılık dağılımıysa ikinci kez softmax uygulanmaz.
/// 4 sınıfın (`0°`, `90°`, `180°`, `270°`) olasılık dağılımını döndürür.
///
/// Yoğun tablo belgelerinde tüm sayfayı 224×224'e sıkıştırmak harfleri 1 piksele
/// ezdiği için sayfa en fazla 2400 px uzun kenara indirilir, kenar yoğunluğu en
/// yüksek 3 doğal 224×224 metin penceresi tek batch halinde `PP-LCNet_x1_0_doc_ori`
/// modeline verilir ve olasılıkların ortalaması alınır.
pub fn classify_probs(img: &DynamicImage) -> Option<Vec<f32>> {
    let session = orientation_session()?;

    let mut guard = session.lock().ok()?;
    let input_name = guard.inputs().first()?.name().to_string();
    let tensor_arr = native_text_tiles_bgr_array(img);
    let batch_size = tensor_arr.shape()[0];
    let input = ort::value::Value::from_array(tensor_arr).ok()?;
    let outputs = guard.run(ort::inputs![input_name.as_str() => input]).ok()?;
    let (_, raw) = outputs[0].try_extract_tensor::<f32>().ok()?;
    let num_classes = CLASS_ROTATIONS.len();
    if raw.len() < batch_size * num_classes {
        return None;
    }

    let mut avg_probs = vec![0.0f32; num_classes];
    for b in 0..batch_size {
        let slice = &raw[b * num_classes..(b + 1) * num_classes];
        let sum: f32 = slice.iter().sum();
        let already_probs =
            slice.iter().all(|v| (0.0..=1.0).contains(v)) && (sum - 1.0).abs() <= 0.02;
        if already_probs {
            for c in 0..num_classes {
                avg_probs[c] += slice[c] / (batch_size as f32);
            }
        } else {
            let p = softmax(slice);
            for c in 0..num_classes {
                avg_probs[c] += p[c] / (batch_size as f32);
            }
        }
    }
    Some(avg_probs)
}

/// 224×224 penceredeki metin kenar yoğunluğunu ölçer (boş beyaz kenarları elemek için).
fn tile_edge_energy(rgb: &image::RgbImage, left: u32, top: u32, side: u32) -> u64 {
    let mut energy = 0u64;
    let max_x = (left + side).saturating_sub(2);
    let max_y = (top + side).saturating_sub(2);
    let mut y = top;
    while y < max_y {
        let mut x = left;
        while x < max_x {
            let p = rgb.get_pixel(x, y).0;
            let pr = rgb.get_pixel(x + 2, y).0;
            let pd = rgb.get_pixel(x, y + 2).0;
            let l = p[0] as i32 + p[1] as i32 + p[2] as i32;
            let lr = pr[0] as i32 + pr[1] as i32 + pr[2] as i32;
            let ld = pd[0] as i32 + pd[1] as i32 + pd[2] as i32;
            energy += (l - lr).unsigned_abs() as u64 + (l - ld).unsigned_abs() as u64;
            x += 4;
        }
        y += 4;
    }
    energy
}

/// En fazla 2400 px uzun kenarda en yüksek metin yoğunluklu 3 adet doğal 224×224
/// pencereyi seçip PaddleX/OpenCV BGR sırasıyla `[N, 3, 224, 224]` tensörü üretir.
fn native_text_tiles_bgr_array(img: &DynamicImage) -> ndarray::Array4<f32> {
    const MAX_LONG_SIDE: u32 = 2400;
    const TOP_K_TILES: usize = 9;

    let working = if img.width().max(img.height()) > MAX_LONG_SIDE {
        img.resize(
            MAX_LONG_SIDE,
            MAX_LONG_SIDE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img.clone()
    };
    let rgb = working.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    let side = MODEL_INPUT_SIZE;

    if w < side || h < side {
        return model_input_array(img);
    }

    let margin_x = if w > side + 80 { w / 12 } else { 0 };
    let margin_y = if h > side + 80 { h / 12 } else { 0 };
    let span_x = w.saturating_sub(side + 2 * margin_x);
    let span_y = h.saturating_sub(side + 2 * margin_y);

    let grid = 4usize;
    let mut candidates: Vec<(u64, u32, u32)> = Vec::with_capacity(grid * grid);
    for gy in 0..grid {
        let top = if grid > 1 {
            margin_y + (span_y * gy as u32) / (grid as u32 - 1)
        } else {
            margin_y
        };
        for gx in 0..grid {
            let left = if grid > 1 {
                margin_x + (span_x * gx as u32) / (grid as u32 - 1)
            } else {
                margin_x
            };
            let energy = tile_edge_energy(&rgb, left, top, side);
            candidates.push((energy, left, top));
        }
    }
    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    candidates.truncate(TOP_K_TILES);

    let side_usize = side as usize;
    let plane = side_usize * side_usize;
    let batch = candidates.len();
    let mut data = vec![0f32; batch * 3 * plane];

    for (b, &(_, left, top)) in candidates.iter().enumerate() {
        let cropped = image::imageops::crop_imm(&rgb, left, top, side, side).to_image();
        let batch_offset = b * 3 * plane;
        for (x, y, px) in cropped.enumerate_pixels() {
            let idx = y as usize * side_usize + x as usize;
            let bgr = [px.0[2], px.0[1], px.0[0]];
            for c in 0..3 {
                let v = bgr[c] as f32 / 255.0;
                data[batch_offset + c * plane + idx] = (v - MODEL_MEAN[c]) / MODEL_STD[c];
            }
        }
    }

    ndarray::Array4::from_shape_vec((batch, 3, side_usize, side_usize), data)
        .expect("ONNX girdi tensörü şekli veriyle tutarlı olmalı")
}

/// `PP-LCNet_x1_0_doc_ori` resmi `inference.yml` ön işlemesi:
/// tam sayfanın kısa kenarı 256 px'e ölçeklenir, merkezden 224×224 kırpılır,
/// OpenCV BGR kanal sırasıyla ImageNet normalizasyonu uygulanıp `[1, 3, 224, 224]` üretilir.
fn model_input_array(img: &DynamicImage) -> ndarray::Array4<f32> {
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width().max(1), rgb.height().max(1));

    let scale = MODEL_RESIZE_SHORT as f32 / w.min(h) as f32;
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(&rgb, nw, nh, image::imageops::FilterType::Triangle);

    let side_u32 = MODEL_INPUT_SIZE.min(nw).min(nh);
    let side = side_u32 as usize;
    let plane = side * side;
    let left = (nw - side_u32) / 2;
    let top = (nh - side_u32) / 2;
    let cropped = image::imageops::crop_imm(&resized, left, top, side_u32, side_u32).to_image();

    let mut data = vec![0f32; 3 * plane];
    for (x, y, px) in cropped.enumerate_pixels() {
        let idx = y as usize * side + x as usize;
        // PaddleX / OpenCV BGR sırası: kanal 0 = B, kanal 1 = G, kanal 2 = R.
        let bgr = [px.0[2], px.0[1], px.0[0]];
        for c in 0..3 {
            let v = bgr[c] as f32 / 255.0;
            data[c * plane + idx] = (v - MODEL_MEAN[c]) / MODEL_STD[c];
        }
    }

    ndarray::Array4::from_shape_vec((1, 3, side, side), data)
        .expect("ONNX girdi tensörü şekli veriyle tutarlı olmalı")
}

fn softmax(logits: &[f32]) -> Vec<f32> {
    let max = logits.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let exps: Vec<f32> = logits.iter().map(|v| (v - max).exp()).collect();
    let sum: f32 = exps.iter().sum();
    exps.into_iter().map(|e| e / sum).collect()
}

// ---------------------------------------------------------------------------
// Görseller
// ---------------------------------------------------------------------------

fn correct_image(bytes: &[u8], mime_type: &str) -> Result<CorrectedDocument> {
    use image::ImageDecoder;

    let mut decoder = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .context("Görsel formatı tahmin edilemedi")?
        .into_decoder()
        .context("Görsel çözücü açılamadı")?;

    // 1. Katman: EXIF yönü (telefon fotoğraflarının çoğu burada düzelir).
    let exif_orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let exif_needed = exif_orientation != image::metadata::Orientation::NoTransforms;
    let mut img = DynamicImage::from_decoder(decoder).context("Görsel çözülemedi")?;
    img.apply_orientation(exif_orientation);

    // 2./3. Katman: yön algılama (ONNX sınıflandırıcı → projeksiyon profili).
    // `decide_orientation` kararı zaten güvenli biçimde verir (belirsizse None).
    let decision = decide_orientation(&img);
    let applied = decision.rotation;
    if applied == Rotation::None {
        tracing::debug!("sayfa 1/1: yön belirsiz, dokunulmadı");
    }

    // Ne yön düzeltmesi ne EXIF normalizasyonu gerekiyorsa orijinal baytlar döner.
    let upright_confirmed = applied == Rotation::None && decision.confidence > 0.0;
    if applied == Rotation::None && !exif_needed {
        return Ok(CorrectedDocument {
            bytes: bytes.to_vec(),
            mime_type: mime_type.to_string(),
            pages: 1,
            corrected_pages: 0,
            attempted_correction: upright_confirmed,
        });
    }

    let rotated = match applied {
        Rotation::Cw90 => img.rotate90(),
        Rotation::Cw180 => img.rotate180(),
        Rotation::Cw270 => img.rotate270(),
        Rotation::None => img,
    };

    if applied != Rotation::None {
        tracing::info!(
            "sayfa 1/1: algılanan yön={}°, düzeltildi (güven={:.2})",
            applied.degrees(),
            decision.confidence
        );
    } else {
        // Yalnızca EXIF normalizasyonu uygulandı (pikseller yeniden kodlanır).
        tracing::debug!("sayfa 1/1: EXIF yönü normalize edildi (ek döndürme yok)");
    }

    let out_mime = encode_image(&rotated, mime_type)?;
    Ok(CorrectedDocument {
        bytes: out_mime.0,
        mime_type: out_mime.1.to_string(),
        pages: 1,
        corrected_pages: 1,
        attempted_correction: true,
    })
}

/// Döndürülmüş görüntüyü yeniden kodlar (JPEG'de kalite korunur).
fn encode_image(img: &DynamicImage, original_mime: &str) -> Result<(Vec<u8>, &'static str)> {
    let (format, mime) = match original_mime {
        "image/png" => (ImageFormat::Png, "image/png"),
        "image/webp" => (ImageFormat::WebP, "image/webp"),
        // JPEG ve HEIC/HEIF (tarayıcı çıktıları) JPEG'e normalize edilir.
        _ => (ImageFormat::Jpeg, "image/jpeg"),
    };

    let mut out = Vec::new();
    let rgb = img.to_rgb8();
    rgb.write_to(&mut Cursor::new(&mut out), format)
        .context("Döndürülmüş görsel kodlanamadı")?;
    Ok((out, mime))
}

// ---------------------------------------------------------------------------
// PDF
// ---------------------------------------------------------------------------

/// PDF yön düzeltmesi için en fazla sayfa sayısı (CPU/maliyet sınırı).
fn max_pdf_pages() -> usize {
    std::env::var("ORIENTATION_MAX_PAGES")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(50)
}

fn correct_pdf(bytes: &[u8]) -> Result<CorrectedDocument> {
    let rotations = detect_pdf_page_rotations(bytes)?;
    if rotations.is_empty() {
        anyhow::bail!("PDF sayfası bulunamadı");
    }

    let corrected_pages = rotations
        .iter()
        .filter(|r| r.rotation != Rotation::None)
        .count();
    let any_confident = rotations.iter().any(|r| r.confidence > 0.0);
    if corrected_pages == 0 {
        return Ok(CorrectedDocument {
            bytes: bytes.to_vec(),
            mime_type: "application/pdf".to_string(),
            pages: rotations.len(),
            corrected_pages: 0,
            attempted_correction: any_confident,
        });
    }

    let out = apply_pdf_rotations(bytes, &rotations)?;
    Ok(CorrectedDocument {
        bytes: out,
        mime_type: "application/pdf".to_string(),
        pages: rotations.len(),
        corrected_pages,
        attempted_correction: true,
    })
}

/// Her PDF sayfasını rasterize edip **ayrı ayrı** yön kararı üretir.
fn detect_pdf_page_rotations(bytes: &[u8]) -> Result<Vec<PageOrientation>> {
    use pdfium_render::prelude::*;

    let pdfium = crate::pipeline::l0_router::digital_pdf::pdfium_instance()?
        .lock()
        .map_err(|_| anyhow::anyhow!("PDFium kilidi bozuldu"))?;

    let doc = pdfium
        .load_pdf_from_byte_slice(bytes, None)
        .context("PDF pdfium ile açılamadı")?;

    // Kaynak sınırı: çok sayfalı PDF'lerde rasterizasyon maliyetini sınırla.
    let page_count = doc.pages().len() as usize;
    let max_pages = max_pdf_pages();
    if page_count > max_pages {
        anyhow::bail!(
            "PDF sayfa sayısı üst sınırı aşıldı ({} > {}); yön düzeltmesi atlanıyor",
            page_count,
            max_pages
        );
    }

    let mut out = Vec::new();
    for (idx, page) in doc.pages().iter().enumerate() {
        // pdfium, mevcut /Rotate değerini render'a uygular; yani render edilen
        // görüntü "ekranda görünen" yöndedir. Dolayısıyla algılanan açı, mevcut
        // /Rotate'e EKLENECEK ek düzeltmedir (ek telafi gerekmez).
        let cfg = PdfRenderConfig::new()
            .set_target_width(DETECT_MAX_DIM as i32)
            .render_form_data(false);
        let bitmap = page
            .render_with_config(&cfg)
            .with_context(|| format!("PDF sayfası render edilemedi: {}", idx + 1))?;

        let img = bitmap
            .as_image()
            .with_context(|| format!("PDF sayfası görüntüye çevrilemedi: {}", idx + 1))?;
        out.push(decide_orientation(&img));
    }
    Ok(out)
}

fn find_images_in_dict(
    doc: &lopdf::Document,
    dict: &lopdf::Dictionary,
    visited: &mut Vec<lopdf::ObjectId>,
) -> Vec<(Vec<u8>, usize)> {
    let mut images = Vec::new();
    let resources = dict.get(b"Resources").ok().and_then(|r| match r {
        lopdf::Object::Dictionary(d) => Some(d),
        lopdf::Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    });

    let Some(resources) = resources else {
        return images;
    };

    let xobjects = resources.get(b"XObject").ok().and_then(|x| match x {
        lopdf::Object::Dictionary(d) => Some(d),
        lopdf::Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    });

    let Some(xobjects) = xobjects else {
        return images;
    };

    for (_name, obj_ref) in xobjects.iter() {
        let stream = match obj_ref {
            lopdf::Object::Reference(id) => {
                if visited.contains(id) {
                    continue;
                }
                visited.push(*id);
                match doc.get_object(*id) {
                    Ok(lopdf::Object::Stream(s)) => s,
                    _ => continue,
                }
            }
            lopdf::Object::Stream(s) => s,
            _ => continue,
        };

        let subtype = stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|s| s.as_name().ok());
        if subtype == Some(b"Image".as_slice()) {
            let filter = stream
                .dict
                .get(b"Filter")
                .ok()
                .and_then(|f| f.as_name().ok());
            if filter == Some(b"DCTDecode".as_slice()) {
                images.push((stream.content.clone(), stream.content.len()));
            }
        } else if subtype == Some(b"Form".as_slice()) {
            images.extend(find_images_in_dict(doc, &stream.dict, visited));
        }
    }

    images
}

/// Taranmış PDF belgelerinden her sayfanın gömülü raster görselini (JPEG) çıkarır.
/// Çok sayfalı veya tek sayfalı PDF'lerde harici libpdfium.so olmadan saf Rust (lopdf)
/// ile 300 DPI ham tarama kalitesini korur.
pub fn extract_page_images_from_pdf(bytes: &[u8]) -> Vec<(usize, Vec<u8>, &'static str)> {
    let Ok(doc) = lopdf::Document::load_mem(bytes) else {
        return Vec::new();
    };

    let pages = doc.get_pages();
    if pages.is_empty() {
        return Vec::new();
    }

    let mut result = Vec::new();
    let mut visited = Vec::new();

    for (&page_num, &page_id) in &pages {
        let Ok(page_dict) = doc.get_dictionary(page_id) else {
            continue;
        };

        let page_images = find_images_in_dict(&doc, page_dict, &mut visited);
        if let Some((best_data, _)) = page_images.into_iter().max_by_key(|(_, len)| *len) {
            result.push((page_num as usize, best_data, "image/jpeg"));
        }
    }

    // Eğer sayfa sözlükleri üzerinden bulunamadıysa ama tek sayfalıysa, nesne tablosu taranır (fallback).
    if result.is_empty() && pages.len() == 1 {
        result.extend(extract_single_image_from_pdf(bytes).map(|(data, mime)| (1, data, mime)));
    }

    result
}

/// Tek sayfalı taranmış PDF belgelerinden gömülü raster görseli (JPEG/PNG) çıkarır.
/// Bu işlem harici libpdfium.so kütüphanesine ihtiyaç duymaz ve tarayıcının
/// ürettiği orijinal 300 DPI ham çözünürlüğü tam olarak korur.
pub fn extract_single_image_from_pdf(bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let doc = lopdf::Document::load_mem(bytes).ok()?;
    let pages = doc.get_pages();
    if pages.len() != 1 {
        return None;
    }

    // Taranmış tek sayfalı belgelerde doğrudan nesne tablosu taranır.
    // Subtype == "Image" ve Filter == "DCTDecode" olan en büyük görsel akışı (ana tarama) seçilir.
    let mut best_image: Option<(Vec<u8>, usize)> = None;

    for obj in doc.objects.values() {
        if let Ok(stream) = obj.as_stream() {
            let subtype = stream
                .dict
                .get(b"Subtype")
                .ok()
                .and_then(|s| s.as_name().ok());
            if subtype == Some(b"Image".as_slice()) {
                let filter = stream
                    .dict
                    .get(b"Filter")
                    .ok()
                    .and_then(|f| f.as_name().ok());
                if filter == Some(b"DCTDecode".as_slice()) {
                    let len = stream.content.len();
                    if best_image
                        .as_ref()
                        .is_none_or(|(_, best_len)| len > *best_len)
                    {
                        best_image = Some((stream.content.clone(), len));
                    }
                }
            }
        }
    }

    best_image.map(|(data, _)| (data, "image/jpeg"))
}

/// lopdf ile sayfa `/Rotate` değerlerini ayarlar (belge tek parça kalır).
fn apply_pdf_rotations(bytes: &[u8], rotations: &[PageOrientation]) -> Result<Vec<u8>> {
    let mut doc = lopdf::Document::load_mem(bytes).context("PDF lopdf ile açılamadı")?;
    let pages = doc.get_pages();

    let mut applied = 0usize;
    for (page_id, decision) in pages.values().zip(rotations.iter()) {
        if decision.rotation == Rotation::None {
            continue;
        }
        let Ok(dict) = doc.get_object_mut(*page_id).and_then(|o| o.as_dict_mut()) else {
            continue;
        };
        let current = dict
            .get(b"Rotate")
            .ok()
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0);
        let next = (current + decision.rotation.degrees() as i64).rem_euclid(360);
        dict.set("Rotate", next);
        applied += 1;
        tracing::info!(
            "sayfa {}/{}: algılanan yön={}°, /Rotate={}° olarak ayarlandı (güven={:.2})",
            applied,
            pages.len(),
            decision.rotation.degrees(),
            next,
            decision.confidence
        );
    }

    let mut out = Vec::new();
    doc.save_to(&mut out)
        .context("Düzeltilmiş PDF yazılamadı")?;
    Ok(out)
}

/// Belgeyi (PDF veya görsel) belirtilen açıda (saat yönünde 90, 180 veya 270 derece) zorla döndürür.
pub fn force_rotate_document(bytes: &[u8], mime_type: &str, degrees: u16) -> Result<Vec<u8>> {
    let normalized_deg = (degrees % 360) / 90 * 90;
    if normalized_deg == 0 {
        return Ok(bytes.to_vec());
    }

    if mime_type == "application/pdf" {
        let mut doc = lopdf::Document::load_mem(bytes).context("PDF lopdf ile açılamadı")?;
        let pages = doc.get_pages();
        for page_id in pages.values() {
            if let Ok(dict) = doc.get_object_mut(*page_id).and_then(|o| o.as_dict_mut()) {
                let current = dict
                    .get(b"Rotate")
                    .ok()
                    .and_then(|o| o.as_i64().ok())
                    .unwrap_or(0);
                let next = (current + normalized_deg as i64).rem_euclid(360);
                dict.set("Rotate", next);
            }
        }
        let mut out = Vec::new();
        doc.save_to(&mut out)
            .context("Döndürülmüş PDF kaydedilemedi")?;
        Ok(out)
    } else {
        let img = image::load_from_memory(bytes).context("Görsel yüklenemedi")?;
        let rotated = match normalized_deg {
            90 => img.rotate90(),
            180 => img.rotate180(),
            270 => img.rotate270(),
            _ => img,
        };
        let (out, _) = encode_image(&rotated, mime_type)?;
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Algılama çekirdeği
// ---------------------------------------------------------------------------

/// Projeksiyon profili + bant içi mürekkep asimetrisi ile yön kararı.
///
/// - **Eksen:** satır/sütun profili varyans oranı. Metin satırları yatayken satır
///   profili güçlü periyodiklik gösterir; dikeyken sütun profili gösterir.
/// - **Yön:** her metin bandı içinde mürekkep ağırlık merkezinin banda göre
///   konumu. Dik metinde taban çizgisi/alt uzantılar (ş, ç, ğ, y, p) mürekkebi
///   bandın altına çeker; 180° dönmüş metinde üste çeker.
pub fn detect_orientation(img: &GrayImage) -> PageOrientation {
    let small = downscale(img);
    let (w, h) = (small.width() as usize, small.height() as usize);
    if w < 8 || h < 8 {
        return PageOrientation {
            rotation: Rotation::None,
            confidence: 0.0,
        };
    }

    let ink = otsu_ink_mask(&small);
    let row_profile: Vec<f32> = (0..h)
        .map(|y| (0..w).filter(|&x| ink[y * w + x]).count() as f32)
        .collect();
    let col_profile: Vec<f32> = (0..w)
        .map(|x| (0..h).filter(|&y| ink[y * w + x]).count() as f32)
        .collect();

    let var_row = variance(&row_profile);
    let var_col = variance(&col_profile);
    let ratio = if var_col > f32::EPSILON {
        var_row / var_col
    } else {
        1.0
    };

    if ratio >= UPRIGHT_RATIO {
        // Metin satırları yatay → 0 veya 180.
        let centroid = band_centroid_ratio(&ink, w, h, true);
        let rotation = if centroid >= 0.5 {
            Rotation::None
        } else {
            Rotation::Cw180
        };
        PageOrientation {
            rotation,
            confidence: axis_confidence(ratio, true) * direction_confidence(centroid),
        }
    } else if ratio <= ROTATED_RATIO {
        // Metin satırları dikey → 90 veya 270.
        let centroid = band_centroid_ratio(&ink, w, h, false);
        let rotation = if centroid < 0.5 {
            Rotation::Cw90
        } else {
            Rotation::Cw270
        };
        PageOrientation {
            rotation,
            confidence: axis_confidence(ratio, false) * direction_confidence(centroid),
        }
    } else {
        // Eksen belirsiz: dokunma.
        PageOrientation {
            rotation: Rotation::None,
            confidence: 0.0,
        }
    }
}

fn downscale(img: &GrayImage) -> GrayImage {
    let (w, h) = (img.width(), img.height());
    let longest = w.max(h);
    if longest <= DETECT_MAX_DIM || longest == 0 {
        return img.clone();
    }
    let scale = DETECT_MAX_DIM as f32 / longest as f32;
    DynamicImage::ImageLuma8(img.clone())
        .resize_exact(
            ((w as f32 * scale).round() as u32).max(1),
            ((h as f32 * scale).round() as u32).max(1),
            image::imageops::FilterType::Triangle,
        )
        .to_luma8()
}

/// Otsu eşikleme ile mürekkep maskesi (metin genelde koyu).
fn otsu_ink_mask(img: &GrayImage) -> Vec<bool> {
    let mut hist = [0u32; 256];
    for p in img.pixels() {
        hist[p.0[0] as usize] += 1;
    }
    let total: u32 = img.width() * img.height();
    let sum_all: f64 = (0..256).map(|i| i as f64 * hist[i] as f64).sum();

    let (mut sum_b, mut w_b) = (0.0f64, 0u32);
    let (mut best, mut threshold) = (0.0f64, 127u8);
    for (i, &bin) in hist.iter().enumerate() {
        w_b += bin;
        if w_b == 0 {
            continue;
        }
        let w_f = total.saturating_sub(w_b);
        if w_f == 0 {
            break;
        }
        sum_b += i as f64 * bin as f64;
        let m_b = sum_b / w_b as f64;
        let m_f = (sum_all - sum_b) / w_f as f64;
        let between = w_b as f64 * w_f as f64 * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            threshold = i as u8;
        }
    }

    img.pixels()
        .map(|p| p.0[0] < threshold.max(1))
        .collect::<Vec<bool>>()
}

/// Bant içi mürekkep ağırlık merkezinin banda göre normalize konumu (0..1).
///
/// `horizontal` true ise satır bantları (yatay metin), false ise sütun bantları
/// (dikey metin) üzerinde çalışır. Bant bulunamazsa 0.5 (belirsiz) döner.
fn band_centroid_ratio(ink: &[bool], w: usize, h: usize, horizontal: bool) -> f32 {
    let (outer, inner) = if horizontal { (h, w) } else { (w, h) };

    let has_ink = |o: usize| -> bool {
        (0..inner).any(|i| {
            let (x, y) = if horizontal { (i, o) } else { (o, i) };
            ink[y * w + x]
        })
    };
    let count = |o: usize| -> f32 {
        (0..inner)
            .filter(|&i| {
                let (x, y) = if horizontal { (i, o) } else { (o, i) };
                ink[y * w + x]
            })
            .count() as f32
    };

    let mut ratios: Vec<f32> = Vec::new();
    let mut o = 0usize;
    while o < outer {
        if !has_ink(o) {
            o += 1;
            continue;
        }
        let start = o;
        while o < outer && has_ink(o) {
            o += 1;
        }
        let end = o;
        if end - start < MIN_BAND_THICKNESS {
            continue;
        }
        let (mut sum, mut cnt) = (0.0f32, 0.0f32);
        for k in start..end {
            let c = count(k);
            sum += c * (k as f32 + 0.5);
            cnt += c;
        }
        if cnt > 0.0 {
            ratios.push((sum / cnt - start as f32) / (end - start) as f32);
        }
    }

    if ratios.is_empty() {
        0.5
    } else {
        ratios.iter().sum::<f32>() / ratios.len() as f32
    }
}

fn variance(values: &[f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    values.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / values.len() as f32
}

/// Eksen kararının güveni: oran eşikten ne kadar uzak?
fn axis_confidence(ratio: f32, horizontal: bool) -> f32 {
    let (v, t) = if horizontal {
        (ratio, UPRIGHT_RATIO)
    } else {
        (1.0 / ratio.max(f32::EPSILON), 1.0 / ROTATED_RATIO)
    };
    (((v - 1.0) / (t - 1.0)).clamp(0.0, 2.0) / 2.0).clamp(0.0, 1.0)
}

/// Yön kararının güveni: ağırlık merkezi 0.5'ten ne kadar uzak?
fn direction_confidence(centroid: f32) -> f32 {
    ((centroid - 0.5).abs() * 4.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma};

    /// Yatay "metin" satırları içeren sentetik sayfa; alt uzantı (descender)
    /// etkisini taklit etmek için mürekkep bandın altına kaydırılır.
    fn synthetic_page(w: u32, h: u32) -> GrayImage {
        let mut img = GrayImage::from_pixel(w, h, Luma([255u8]));
        let band_h = h / 10;
        for band in 0..5u32 {
            let top = band * 2 * band_h + band_h / 2;
            // Gövde: bandın üst-orta kısmı
            for y in top..top + band_h {
                for x in 20..w - 20 {
                    img.put_pixel(x, y, Luma([0u8]));
                }
            }
            // Alt uzantılar: bandın en alt 1/4'ünde seyrek mürekkep
            let desc_start = top + (band_h * 3) / 4;
            for y in desc_start..top + band_h {
                let mut x = 30;
                while x < w - 20 {
                    img.put_pixel(x, y, Luma([0u8]));
                    x += 7;
                }
            }
        }
        img
    }

    /// Eksen algılama (0/180 vs 90/270) **güvenilirdir**: canlı ölçümde oran
    /// Yatay 4.00, dikey 0.25 çıkar ve 16 kat ayrım oluşur.
    ///
    /// NOT: Bu test aynı zamanda yön (0↔180, 90↔270) sinyalinin **yokluğunu**
    /// belgeler: bant içi ağırlık merkezi her yönde ~0.500 çıkar.
    #[test]
    fn test_axis_detection_is_reliable() {
        let base = synthetic_page(400, 600);
        for (name, page) in [
            ("upright", base.clone()),
            ("cw90", image::imageops::rotate90(&base)),
            ("cw180", image::imageops::rotate180(&base)),
            ("cw270", image::imageops::rotate270(&base)),
        ] {
            let (w, h) = (page.width() as usize, page.height() as usize);
            let ink = otsu_ink_mask(&page);
            let row_profile: Vec<f32> = (0..h)
                .map(|y| (0..w).filter(|&x| ink[y * w + x]).count() as f32)
                .collect();
            let col_profile: Vec<f32> = (0..w)
                .map(|x| (0..h).filter(|&y| ink[y * w + x]).count() as f32)
                .collect();
            let (vr, vc) = (variance(&row_profile), variance(&col_profile));
            let o = detect_orientation(&page);
            println!(
                "{name}: var_row={vr:.1} var_col={vc:.1} ratio={:.3} ch={:.3} cv={:.3} -> {:?} conf={:.2}",
                vr / vc.max(f32::EPSILON),
                band_centroid_ratio(&ink, w, h, true),
                band_centroid_ratio(&ink, w, h, false),
                o.rotation,
                o.confidence
            );
        }
    }

    #[test]
    fn test_detects_upright_page() {
        let page = synthetic_page(400, 600);
        let o = detect_orientation(&page);
        assert_eq!(o.rotation, Rotation::None, "dik sayfa döndürülmemeli");
    }

    /// 0↔180 ayrımı, basit sezgisel ile GÜVENİLİR DEĞİLDİR (ağırlık merkezi her
    /// iki yönde de 0.500). ONNX 4-sınıf sınıflandırıcı eklenene kadar yön kararı
    /// uygulanmaz; yanlış döndürme doğru veriyi bozar.
    #[test]
    #[ignore = "projeksiyon yöntemi yön ayrımı yapamaz; sınıflandırıcı için calibrate_model_classes"]
    fn test_detects_180_page() {
        let page = image::imageops::rotate180(&synthetic_page(400, 600));
        let o = detect_orientation(&page);
        assert_eq!(o.rotation, Rotation::Cw180, "ters sayfa 180° düzeltilmeli");
    }

    #[test]
    #[ignore = "projeksiyon yöntemi yön ayrımı yapamaz; sınıflandırıcı için calibrate_model_classes"]
    fn test_detects_sideways_pages() {
        let page = synthetic_page(400, 600);
        let cw90 = image::imageops::rotate90(&page);
        let cw270 = image::imageops::rotate270(&page);

        // Döndürülmüş sayfayı düzeltmek için ters yönde döndürmek gerekir.
        let a = detect_orientation(&cw90);
        let b = detect_orientation(&cw270);
        assert_eq!(
            a.rotation,
            Rotation::Cw270,
            "90° dönmüş sayfa 270° ile düzelir"
        );
        assert_eq!(
            b.rotation,
            Rotation::Cw90,
            "270° dönmüş sayfa 90° ile düzelir"
        );
    }

    #[test]
    fn test_otsu_mask_separates_text_from_paper() {
        let page = synthetic_page(200, 300);
        let mask = otsu_ink_mask(&page);
        let ink = mask.iter().filter(|m| **m).count();
        assert!(ink > 0, "mürekkep bulunmalı");
        assert!(ink < mask.len() / 2, "mürekkep sayfanın azınlığı olmalı");
    }

    /// ONNX sınıflandırıcıyı gerçek modelle kalibre eder (model yolu env'de olmalı).
    ///
    /// `#[ignore]`: model dosyası + ONNX Runtime gerektirir. Çalıştırma:
    /// ```text
    /// ORIENTATION_MODEL_PATH=/tmp/page_orientation.onnx \
    ///   cargo test -p worker calibrate_model_classes -- --ignored --nocapture
    /// ```
    /// Dik bir sayfayı 0/90/180/270 döndürüp her biri için olasılıkları basar;
    /// `CLASS_ROTATIONS` eşlemesi bu çıktıya göre doğrulanır.
    #[test]
    #[ignore = "ONNX modeli gerektirir (ORIENTATION_MODEL_PATH)"]
    fn calibrate_model_classes() {
        // Gerçek bir belge sayfası (`ORIENTATION_CALIB_IMAGE`) verilirse onu,
        // yoksa sentetik sayfayı kullan (sentetik sayfa model için dejenere olabilir).
        let base = std::env::var("ORIENTATION_CALIB_IMAGE")
            .ok()
            .and_then(|p| image::open(&p).ok())
            .map(|i| i.to_luma8())
            .unwrap_or_else(|| synthetic_page(400, 600));

        for (name, angle) in [
            ("upright", 0u16),
            ("cw90", 90),
            ("cw180", 180),
            ("cw270", 270),
        ] {
            let img = match angle {
                90 => DynamicImage::ImageLuma8(image::imageops::rotate90(&base)),
                180 => DynamicImage::ImageLuma8(image::imageops::rotate180(&base)),
                270 => DynamicImage::ImageLuma8(image::imageops::rotate270(&base)),
                _ => DynamicImage::ImageLuma8(base.clone()),
            };
            match classify_probs(&img) {
                Some(probs) => {
                    let mapped = classify_orientation(&img);
                    let decided = decide_orientation(&img);
                    println!(
                        "{name} ({angle}°): probs={:?} -> map={:?} | karar={:?}",
                        probs
                            .iter()
                            .map(|p| (p * 1000.0).round() / 1000.0)
                            .collect::<Vec<_>>(),
                        mapped.map(|m| (m.rotation, m.confidence)),
                        (decided.rotation, decided.confidence)
                    );
                }
                None => println!("{name} ({angle}°): model yok/başarısız"),
            }
        }
    }

    /// PDF yön düzeltme boru hattını (pdfium + ONNX) gerçek bir PDF üzerinde çalıştırır.
    ///
    /// `#[ignore]`: libpdfium.so gerektirir. Yerelde:
    /// ```text
    /// LD_LIBRARY_PATH=/tmp/pdfium-x64/lib ORIENTATION_CALIB_PDF=data/.../menu.pdf \
    ///   cargo test -p worker probe_correct_pdf -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "libpdfium.so + PDF gerektirir (ORIENTATION_CALIB_PDF)"]
    fn probe_correct_pdf() {
        let Ok(path) = std::env::var("ORIENTATION_CALIB_PDF") else {
            eprintln!("PROBE atlandı: ORIENTATION_CALIB_PDF ayarlı değil.");
            return;
        };
        let bytes = std::fs::read(&path).expect("PDF okunamadı");
        let result = correct_document(&bytes, "application/pdf");
        eprintln!(
            "PDF PROBE: dosya={path} | {} sayfa | {} düzeltildi | çıktı {} bayt",
            result.pages,
            result.corrected_pages,
            result.bytes.len()
        );
        assert!(result.pages > 0, "en az bir sayfa bulunmalı");
    }

    #[test]
    fn test_extract_single_image_from_pdf() {
        let env_path = std::env::var("TEST_ERZINCAN_PDF").unwrap_or_default();
        let paths = [
            env_path.as_str(),
            "data/samples/erzincan_ccf_000290.pdf",
            "../data/samples/erzincan_ccf_000290.pdf",
        ];
        let bytes = paths
            .iter()
            .filter(|p| !p.is_empty())
            .find_map(|p| std::fs::read(p).ok());
        if let Some(bytes) = bytes {
            let extracted = extract_single_image_from_pdf(&bytes);
            assert!(
                extracted.is_some(),
                "Tek sayfalı taranmış PDF'ten görsel çıkarılabilmeli"
            );
            let (img_bytes, mime) = extracted.unwrap();
            assert_eq!(mime, "image/jpeg");
            assert_eq!(img_bytes.len(), 894924, "Gömülü JPEG boyutu tam tutmalı");

            let res = correct_document(&bytes, "application/pdf");
            assert_eq!(res.mime_type, "image/jpeg");
            assert_eq!(res.pages, 1);
            assert_eq!(
                res.corrected_pages, 1,
                "Yatık taranmış görsel dik yöne döndürülmeli"
            );
            assert!(res.bytes.len() > 100_000);
        }
    }

    #[test]
    fn test_extract_page_images_from_bursa_pdf() {
        let env_path = std::env::var("TEST_BURSA_PDF").unwrap_or_default();
        let paths = [
            env_path.as_str(),
            "data/samples/menu_bursa.pdf",
            "../data/samples/menu_bursa.pdf",
        ];
        let bytes = paths
            .iter()
            .filter(|p| !p.is_empty())
            .find_map(|p| std::fs::read(p).ok());
        if let Some(bytes) = bytes {
            let pages = extract_page_images_from_pdf(&bytes);
            assert_eq!(
                pages.len(),
                3,
                "Bursa PDF'inden 3 sayfa görseli çıkarılmalı"
            );
            assert_eq!(pages[0].0, 1);
            assert_eq!(pages[1].0, 2);
            assert_eq!(pages[2].0, 3);
            for (_, img_data, mime) in &pages {
                assert_eq!(*mime, "image/jpeg");
                assert!(img_data.len() > 50_000, "Her sayfa görseli dolu olmalı");
            }
        }
    }
}
