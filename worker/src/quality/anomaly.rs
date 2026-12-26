//! `EmbeddingGemma-2` ONNX q4 tabanlı metin anomali algılayıcısı.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Çift merkezli EmbeddingGemma-2 eşiği (canlı 248 + #199 max=0.0684, 16 negatif min=0.086 orta noktası).
pub const NEURAL_ANOMALY_THRESHOLD: f32 = 0.077;

pub const LEXICAL_ANOMALY_THRESHOLD: f32 = 0.65;

/// Kötü niyetli dev OCR dökümünde CPU kilidini önler.
const MAX_EMBEDDING_TOKENS: usize = 512;

const TASK_PREFIX: &str = "task: clustering | query: ";

const DINNER_PROTOTYPES: &[&str] = &[
    "Mercimek Çorbası Tavuk Sote Pirinç Pilavı Cacık Çeyrek Ekmek 500 ml Su",
    "Ezogelin Çorbası Kuru Fasulye Bulgur Pilavı Turşu Yoğurt Ekmek",
    "Tarhana Çorbası İzmir Köfte Şehriyeli Pirinç Pilavı Mevsim Salata Tatlı",
    "Yayla Çorbası Orman Kebabı Soslu Makarna Ayran Meyve Ekmek",
    "Domates Çorbası Etli Nohut Pirinç Pilavı Çoban Salata Sütlaç",
];

const BREAKFAST_PROTOTYPES: &[&str] = &[
    "Haşlanmış Yumurta Beyaz Peynir Siyah Zeytin Yeşil Zeytin Bal Tereyağı Çeyrek Ekmek Çay",
    "Kaşarlı Omlet Patates Kızartması Simit Kaşar Peyniri Zeytin Reçel Çay 500 ml Su",
    "Menemen Sosis Kızartma Peynirli Börek Labne Peynir Zeytin Domates Salatalık Çay",
    "Sucuklu Yumurta Patates Salatası Poğaça Çeçil Peyniri Helva Çay Ekmek",
    "Krep Pankek Sürülebilir Çikolata Açma Tulum Peyniri Zeytin Çay Su",
];

struct EmbeddingGemmaRuntime {
    tokenizer: tokenizers::Tokenizer,
    session: Mutex<ort::session::Session>,
    breakfast_baseline: Vec<f32>,
    dinner_baseline: Vec<f32>,
}

#[derive(Debug, Clone, Copy)]
pub struct AnomalyCheck {
    pub distance: f32,
    pub is_anomalous: bool,
    pub is_neural: bool,
}

static RUNTIME: OnceLock<Option<EmbeddingGemmaRuntime>> = OnceLock::new();

fn resolve_model_dir() -> Option<(PathBuf, bool)> {
    if let Ok(raw) = std::env::var("EMBEDDING_MODEL_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some((PathBuf::from(trimmed), true));
        }
    }
    for candidate in [
        "/app/models/embeddinggemma2",
        ".scratch/models/embeddinggemma2-onnx",
        "../.scratch/models/embeddinggemma2-onnx",
    ] {
        let p = Path::new(candidate);
        if p.join("onnx/model_q4.onnx").is_file() && p.join("tokenizer.json").is_file() {
            return Some((p.to_path_buf(), false));
        }
    }
    None
}

fn l2_normalize(v: &mut [f32]) {
    let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in v.iter_mut() {
            *x /= norm;
        }
    }
}

fn embed_with_session(
    tokenizer: &tokenizers::Tokenizer,
    session: &mut ort::session::Session,
    text: &str,
) -> Result<Vec<f32>> {
    let prefixed = format!("{TASK_PREFIX}{text}");
    let enc = tokenizer
        .encode(prefixed, true)
        .map_err(|e| anyhow::anyhow!("EmbeddingGemma-2 tokenizasyon hatası: {e}"))?;
    let take = enc.get_ids().len().min(MAX_EMBEDDING_TOKENS);
    if take == 0 {
        anyhow::bail!("Boş token dizisi");
    }
    let ids: Vec<i64> = enc.get_ids()[..take].iter().map(|&id| id as i64).collect();
    let mask: Vec<i64> = enc.get_attention_mask()[..take]
        .iter()
        .map(|&m| m as i64)
        .collect();

    let ids_t = ort::value::Value::from_array(([1usize, take], ids))
        .map_err(|e| anyhow::anyhow!("input_ids tensörü oluşturulamadı: {e}"))?;
    let mask_t = ort::value::Value::from_array(([1usize, take], mask))
        .map_err(|e| anyhow::anyhow!("attention_mask tensörü oluşturulamadı: {e}"))?;
    let empty_img = ort::value::Value::from_array(([0usize, 512], Vec::<f32>::new()))
        .map_err(|e| anyhow::anyhow!("image_features tensörü oluşturulamadı: {e}"))?;
    let empty_vid = ort::value::Value::from_array(([0usize, 512], Vec::<f32>::new()))
        .map_err(|e| anyhow::anyhow!("video_features tensörü oluşturulamadı: {e}"))?;
    let empty_aud = ort::value::Value::from_array(([0usize, 512], Vec::<f32>::new()))
        .map_err(|e| anyhow::anyhow!("audio_features tensörü oluşturulamadı: {e}"))?;

    let outputs = session
        .run(ort::inputs![
            "input_ids" => ids_t,
            "attention_mask" => mask_t,
            "image_features" => empty_img,
            "video_features" => empty_vid,
            "audio_features" => empty_aud
        ])
        .map_err(|e| anyhow::anyhow!("EmbeddingGemma-2 çıkarım hatası: {e}"))?;

    let (_, vec_out) = outputs["sentence_embedding"]
        .try_extract_tensor::<f32>()
        .map_err(|e| anyhow::anyhow!("sentence_embedding çıktısı okunamadı: {e}"))?;
    Ok(vec_out.to_vec())
}

fn compute_centroid(
    tokenizer: &tokenizers::Tokenizer,
    session: &mut ort::session::Session,
    prototypes: &[&str],
) -> Result<Vec<f32>> {
    let mut proto_embs = Vec::with_capacity(prototypes.len());
    for proto in prototypes {
        proto_embs.push(
            embed_with_session(tokenizer, session, proto)
                .context("Referans menü vektörü hesaplanamadı")?,
        );
    }
    let dim = proto_embs[0].len();
    let mut centroid = vec![0.0f32; dim];
    let n = proto_embs.len() as f32;
    for emb in &proto_embs {
        for (c, v) in centroid.iter_mut().zip(emb.iter()) {
            *c += *v / n;
        }
    }
    l2_normalize(&mut centroid);
    Ok(centroid)
}

fn load_runtime_from_dir(dir: &Path) -> Result<EmbeddingGemmaRuntime> {
    let onnx_path = dir.join("onnx/model_q4.onnx");
    let data_path = dir.join("onnx/model_q4.onnx_data");
    let tok_path = dir.join("tokenizer.json");

    if !onnx_path.is_file() {
        anyhow::bail!("Eksik ONNX dosyası: {}", onnx_path.display());
    }
    if !data_path.is_file() {
        anyhow::bail!("Eksik ONNX ağırlık dosyası: {}", data_path.display());
    }
    if !tok_path.is_file() {
        anyhow::bail!("Eksik tokenizer dosyası: {}", tok_path.display());
    }

    let tokenizer = tokenizers::Tokenizer::from_file(&tok_path)
        .map_err(|e| anyhow::anyhow!("Tokenizer yüklenemedi ({}): {e}", tok_path.display()))?;
    let mut session = ort::session::Session::builder()
        .map_err(|e| anyhow::anyhow!("ONNX oturum oluşturucu açılamadı: {e}"))?
        .with_intra_threads(2)
        .map_err(|e| anyhow::anyhow!("ONNX iş parçacığı sayısı ayarlanamadı: {e}"))?
        .commit_from_file(&onnx_path)
        .map_err(|e| anyhow::anyhow!("ONNX modeli açılamadı ({}): {e}", onnx_path.display()))?;

    let breakfast_baseline = compute_centroid(&tokenizer, &mut session, BREAKFAST_PROTOTYPES)?;
    let dinner_baseline = compute_centroid(&tokenizer, &mut session, DINNER_PROTOTYPES)?;

    Ok(EmbeddingGemmaRuntime {
        tokenizer,
        session: Mutex::new(session),
        breakfast_baseline,
        dinner_baseline,
    })
}

fn get_runtime() -> Option<&'static EmbeddingGemmaRuntime> {
    RUNTIME
        .get_or_init(|| {
            let (dir, explicit) = resolve_model_dir()?;
            match load_runtime_from_dir(&dir) {
                Ok(rt) => {
                    tracing::info!(
                        "EmbeddingGemma-2 ONNX q4 yüklendi (dizin: {}, boyut: {})",
                        dir.display(),
                        rt.breakfast_baseline.len()
                    );
                    Some(rt)
                }
                Err(e) => {
                    if explicit {
                        tracing::error!(
                            "EMBEDDING_MODEL_DIR ({}) yüklenemedi: {e:#}",
                            dir.display()
                        );
                    } else {
                        tracing::warn!(
                            "EmbeddingGemma-2 yüklenemedi (çevrimdışı sözlük yedeği aktif): {e:#}"
                        );
                    }
                    None
                }
            }
        })
        .as_ref()
}

pub fn verify_embedding_model_if_configured() -> Result<()> {
    let Some((dir, true)) = resolve_model_dir() else {
        return Ok(());
    };
    if get_runtime().is_none() {
        anyhow::bail!(
            "EMBEDDING_MODEL_DIR='{}' ayarlı fakat EmbeddingGemma-2 ONNX q4 yüklenemedi.",
            dir.display()
        );
    }
    Ok(())
}

pub fn cosine_distance(a: &[f32], b: &[f32]) -> f32 {
    let mut dot_product = 0.0;
    let mut norm_a = 0.0;
    let mut norm_b = 0.0;
    for (val_a, val_b) in a.iter().zip(b.iter()) {
        dot_product += val_a * val_b;
        norm_a += val_a * val_a;
        norm_b += val_b * val_b;
    }
    let sim = if norm_a == 0.0 || norm_b == 0.0 {
        0.0
    } else {
        dot_product / (norm_a.sqrt() * norm_b.sqrt())
    };
    1.0 - sim
}

pub fn calculate_lexical_fallback_distance(text: &str) -> Option<f32> {
    if text.trim().is_empty() {
        return None;
    }
    let match_ratio = crate::quality::dictionary::calculate_match_ratio(text);
    let distance = (1.0 - (match_ratio / 100.0) as f32).clamp(0.0, 1.0);
    Some(distance)
}

pub fn evaluate_menu_anomaly(text: &str) -> Option<AnomalyCheck> {
    if text.trim().is_empty() {
        return None;
    }

    if let Some(rt) = get_runtime()
        && let Ok(mut session) = rt.session.lock()
        && let Ok(emb) = embed_with_session(&rt.tokenizer, &mut session, text)
    {
        let distance = cosine_distance(&emb, &rt.breakfast_baseline)
            .min(cosine_distance(&emb, &rt.dinner_baseline));
        return Some(AnomalyCheck {
            distance,
            is_anomalous: distance > NEURAL_ANOMALY_THRESHOLD,
            is_neural: true,
        });
    }

    let distance = calculate_lexical_fallback_distance(text)?;
    Some(AnomalyCheck {
        distance,
        is_anomalous: distance > LEXICAL_ANOMALY_THRESHOLD,
        is_neural: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lexical_fallback_normal_menu() {
        let text = "Mercimek Çorbası Tavuk Sote Pirinç Pilavı Ayran Çeyrek Ekmek";
        let dist = calculate_lexical_fallback_distance(text).unwrap();
        assert!(
            dist < 0.40,
            "Geçerli yemek menüsü için mesafe düşük olmalı: {}",
            dist
        );
    }

    #[test]
    fn test_lexical_fallback_garbage_text() {
        let text = "404 Not Found nginx error gateway timeout connection refused unauthorized";
        let dist = calculate_lexical_fallback_distance(text).unwrap();
        assert!(
            dist > LEXICAL_ANOMALY_THRESHOLD,
            "Çöp/hata metninde anomali mesafesi yüksek olmalı: {}",
            dist
        );
    }

    #[test]
    fn test_lexical_fallback_empty() {
        assert!(calculate_lexical_fallback_distance("").is_none());
        assert!(calculate_lexical_fallback_distance("   ").is_none());
        assert!(evaluate_menu_anomaly("   ").is_none());
    }

    #[test]
    #[ignore = ".scratch/models/embeddinggemma2-onnx ve .scratch/live_menus_sample.json gerektirir"]
    fn benchmark_embeddinggemma2_on_live_menus() {
        use std::time::Instant;

        let rt = get_runtime().expect("EmbeddingGemma-2 ONNX q4 yüklenemedi");
        let raw = std::fs::read_to_string("../.scratch/live_menus_sample.json")
            .expect("live_menus_sample.json");
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let menus = parsed["menus"].as_array().unwrap();

        let t_run = Instant::now();
        let mut pos_dists = Vec::new();
        let mut fp = 0usize;
        for m in menus {
            let dishes: Vec<&str> = m["items"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|d| d["name"].as_str()).collect())
                .unwrap_or_default();
            if dishes.is_empty() {
                continue;
            }
            let check = evaluate_menu_anomaly(&dishes.join(" ")).unwrap();
            assert!(check.is_neural, "Nöral model aktif olmalı");
            pos_dists.push(check.distance);
            if check.is_anomalous {
                fp += 1;
            }
        }
        pos_dists.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p50 = pos_dists[pos_dists.len() / 2];
        let p95 = pos_dists[(pos_dists.len() * 95) / 100];
        let max = *pos_dists.last().unwrap_or(&0.0);

        let negatives = [
            "404 Not Found nginx error gateway timeout connection refused",
            "Sayın öğrenciler yurt giriş çıkış saatleri 23:00 olarak güncellenmiştir",
            "T.C. Gençlik ve Spor Bakanlığı dilekçe örneği öğrenci belgesi fotokopisi",
            "Usage Gemini Models Weekly limit 99% left Resets in 4d 4h",
            "Structured outputs Enter an OpenAPI schema object to constrain model output",
            "asd qwe zxc 123456 random text without any food words here",
            "İnternet kesintisi nedeniyle bakım çalışması yapılacaktır",
            "Kayıt yenileme tarihleri 15 Eylül ile 25 Eylül arasındadır",
            "Yemekhane saat 18:00'de kapanacaktır öğrencilerimizin bilgisine",
            "Kahvaltı fişi unutulmamalıdır akşam yemeği saat 17:00-21:00 arasındadır",
            "Yemekhane kartını kaybeden öğrenciler yurt müdürlüğüne başvurmalıdır",
            "Ramazan ayı sahur ve iftar yemek saatleri duyurusu",
            "Kantin ve yemekhane hijyen denetimi yapılmıştır çatal kaşık dağıtımı",
            "Yemek bursu ve KYK beslenme yardımı 2026-2027 başvuru sonuçları açıklandı",
            "Akşam yemeğinde çölyak hastası öğrenciler için glutensiz seçenek mevcuttur",
            "Yemekhane personeli toplantısı sebebiyle kahvaltı 07:30'da başlayacaktır",
        ];
        let mut caught = 0usize;
        for neg in negatives {
            let check = evaluate_menu_anomaly(neg).unwrap();
            assert!(check.is_neural);
            if check.is_anomalous {
                caught += 1;
            }
            let preview: String = neg.chars().take(65).collect();
            println!(
                "  NEG [{}] d={:.3} | {}",
                if check.is_anomalous {
                    "CAUGHT"
                } else {
                    "MISS  "
                },
                check.distance,
                preview
            );
        }

        println!(
            "EmbeddingGemma-2 ONNX q4 (dim={}, {:.2}s): CANLI ({} menü) p50={:.3} p95={:.3} max={:.3} FP={fp} | NEG={caught}/{}",
            rt.breakfast_baseline.len(),
            t_run.elapsed().as_secs_f32(),
            pos_dists.len(),
            p50,
            p95,
            max,
            negatives.len()
        );
        assert_eq!(fp, 0, "Canlı menülerde 0 sahte pozitif beklenir");
        assert_eq!(caught, negatives.len(), "Tüm 16 negatif yakalanmalı");
    }
}
