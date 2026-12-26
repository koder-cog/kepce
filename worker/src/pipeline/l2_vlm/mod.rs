pub mod schemas;

pub use schemas::{
    MENU_EXTRACTION_PROMPT, TABLE_GRID_EXTRACTION_PROMPT, TAGGED_GRID_EXTRACTION_PROMPT,
    UNIFIED_EXTRACTION_PROMPT, build_csv_to_menu_prompt, build_tagged_grid_to_payload_prompt,
    daily_menu_table_response_schema, unified_document_response_schema,
    visual_gate_response_schema,
};

use crate::domain::models::MenuDatabase;

use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use reqwest::Client;
use serde_json::json;
use std::path::Path;

pub fn detect_mime_type(path: &Path, bytes: &[u8]) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "heic" | "heif" => "image/heic",
        _ => {
            if bytes.starts_with(&[0x25, 0x50, 0x44, 0x46]) {
                "application/pdf"
            } else if bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]) {
                "image/png"
            } else if bytes.starts_with(&[0xFF, 0xD8]) {
                "image/jpeg"
            } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
                "image/webp"
            } else {
                "application/pdf"
            }
        }
    }
}

fn extract_response_text(json_res: &serde_json::Value) -> Option<String> {
    if let Some(t) = json_res.get("output_text").and_then(|t| t.as_str())
        && !t.trim().is_empty()
    {
        return Some(t.to_string());
    }
    if let Some(t) = json_res.get("text").and_then(|t| t.as_str())
        && !t.trim().is_empty()
    {
        return Some(t.to_string());
    }
    if let Some(outputs) = json_res.get("outputs").and_then(|o| o.as_array()) {
        for output in outputs.iter().rev() {
            if let Some(t) = output.get("text").and_then(|t| t.as_str())
                && !t.trim().is_empty()
            {
                return Some(t.to_string());
            }
        }
    }
    if let Some(steps) = json_res.get("steps").and_then(|s| s.as_array()) {
        for step in steps.iter().rev() {
            // Interactions API: model çıktısı `steps[].content[].text` alanındadır
            // (adım tipi `model_output`). Bu şekil eskiden kontrol edilmediği için
            // metin çıkarılamıyor ve ham zarf ayrıştırıcıya veriliyordu ("0 gün").
            if let Some(content) = step.get("content").and_then(|c| c.as_array()) {
                for part in content.iter().rev() {
                    if let Some(t) = part.get("text").and_then(|t| t.as_str())
                        && !t.trim().is_empty()
                    {
                        return Some(t.to_string());
                    }
                }
            }
            if let Some(t) = step.get("text").and_then(|t| t.as_str())
                && !t.trim().is_empty()
            {
                return Some(t.to_string());
            }
            if let Some(parts) = step.get("parts").and_then(|p| p.as_array())
                && let Some(t) = parts
                    .first()
                    .and_then(|p| p.get("text"))
                    .and_then(|t| t.as_str())
                && !t.trim().is_empty()
            {
                return Some(t.to_string());
            }
            if let Some(output) = step.get("output") {
                if let Some(t) = output.as_str()
                    && !t.trim().is_empty()
                {
                    return Some(t.to_string());
                }
                if let Some(t) = output.get("text").and_then(|t| t.as_str())
                    && !t.trim().is_empty()
                {
                    return Some(t.to_string());
                }
            }
        }
    }
    if let Some(candidates) = json_res.get("candidates").and_then(|c| c.as_array())
        && let Some(t) = candidates
            .first()
            .and_then(|c| c.get("content"))
            .and_then(|c| c.get("parts"))
            .and_then(|p| p.as_array())
            .and_then(|a| a.first())
            .and_then(|p| p.get("text"))
            .and_then(|t| t.as_str())
        && !t.trim().is_empty()
    {
        return Some(t.to_string());
    }
    None
}

/// Yanıt zarfının şekli bilinmese bile içinde hedef veri anahtarları taşıyan ilk JSON
/// nesnesini bulur (`document_type`, `days`, `pricing_board`, `takeaway`).
fn find_payload_json_deep(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Object(map) => {
            if map.contains_key("document_type")
                || map.contains_key("days")
                || map.contains_key("pricing_board")
                || map.contains_key("takeaway")
            {
                return Some(serde_json::Value::Object(map.clone()).to_string());
            }
            map.values().find_map(find_payload_json_deep)
        }
        serde_json::Value::Array(items) => items.iter().find_map(find_payload_json_deep),
        // Bazı yanıtlarda string olarak gömülü olabilir.
        serde_json::Value::String(s) => {
            let cleaned = clean_json_markdown(s);
            serde_json::from_str::<serde_json::Value>(cleaned)
                .ok()
                .and_then(|parsed| find_payload_json_deep(&parsed))
        }
        _ => None,
    }
}

fn find_menu_json_deep(value: &serde_json::Value) -> Option<String> {
    find_payload_json_deep(value)
}

fn clean_json_markdown(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(stripped) = trimmed.strip_prefix("```json")
        && let Some(inner) = stripped.strip_suffix("```")
    {
        return inner.trim();
    }
    if let Some(stripped) = trimmed.strip_prefix("```")
        && let Some(inner) = stripped.strip_suffix("```")
    {
        return inner.trim();
    }
    trimmed
}

/// Birincil Gemini modeli (tek kaynak / single source of truth).
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-flash-latest";

/// Yasaklı model adı kalıpları.
///
/// `gemini-flash-lite-latest` ve türevleri menü verisini **uydurma/hatalı**
/// üretiyor (canlı gözlem). Bu modeller fallback olarak bile kullanılmamalıdır;
/// hatalı veri üretmektense dosyayı kuyrukta bekletmek yeğdir.
const FORBIDDEN_GEMINI_MODEL_MARKERS: [&str; 4] =
    ["flash-lite", "flash_lite", "2.5-flash", "2.5_flash"];

/// Model adı yasaklı mı? (lite ve türevleri)
fn is_forbidden_gemini_model(model: &str) -> bool {
    let lower = model.to_lowercase();
    FORBIDDEN_GEMINI_MODEL_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

/// Model listesini temizler: yasaklı (lite türevi) modelleri `WARN` ile eler.
///
/// Saf fonksiyon (env okumaz), birim testi kolay olsun diye ayrıldı.
fn sanitize_gemini_models(models: Vec<String>) -> Vec<String> {
    models
        .into_iter()
        .filter(|m| {
            if is_forbidden_gemini_model(m) {
                tracing::warn!(
                    "Gemini modeli '{}' yasaklı (lite türevi: uydurma/hatalı menü üretiyor), zincirden çıkarıldı.",
                    m
                );
                false
            } else {
                true
            }
        })
        .collect()
}

/// Tek bir Gemini model zinciri girdisi (`config/ingest/gemini_models.json`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct GeminiModelEntry {
    pub model: String,
    #[serde(default = "default_thinking_level")]
    pub thinking_level: String,
    #[serde(default = "default_media_resolution")]
    pub media_resolution: String,
    #[serde(default = "default_api_key_env")]
    pub api_key_env: String,
    #[serde(default)]
    pub daily_limit: Option<usize>,
}

#[derive(Debug, serde::Deserialize)]
struct GeminiModelsConfigFile {
    #[serde(default)]
    gate_models: Vec<GeminiModelEntry>,
    #[serde(default)]
    models: Vec<GeminiModelEntry>,
}

fn default_thinking_level() -> String {
    "low".to_string()
}

fn default_media_resolution() -> String {
    "high".to_string()
}

fn default_api_key_env() -> String {
    "GEMINI_API_KEY".to_string()
}

const EMBEDDED_GEMINI_MODELS_JSON: &str =
    include_str!("../../../../config/ingest/gemini_models.json");

fn read_gemini_models_config_file() -> GeminiModelsConfigFile {
    let config_path = std::env::var("GEMINI_MODELS_CONFIG")
        .unwrap_or_else(|_| "config/ingest/gemini_models.json".to_string());
    let json_text = std::fs::read_to_string(&config_path)
        .or_else(|_| std::fs::read_to_string("/app/config/ingest/gemini_models.json"))
        .unwrap_or_else(|_| EMBEDDED_GEMINI_MODELS_JSON.to_string());
    serde_json::from_str::<GeminiModelsConfigFile>(&json_text).unwrap_or(GeminiModelsConfigFile {
        gate_models: Vec::new(),
        models: Vec::new(),
    })
}

fn normalize_model_entry(mut e: GeminiModelEntry, default_res: &str) -> GeminiModelEntry {
    e.model = e.model.trim().trim_start_matches("models/").to_string();
    if e.media_resolution.trim().is_empty() {
        e.media_resolution = default_res.to_string();
    }
    if e.api_key_env.trim().is_empty() {
        e.api_key_env = default_api_key_env();
    }
    e
}

/// `config/ingest/gemini_models.json` dosyasını çalışma zamanında diskten okur
/// (hot-reload / rsync desteği); diskte yoksa derleme anı gömülü yedeği kullanır.
///
/// `GEMINI_MODEL` ortam değişkeni açıkça doluysa geriye dönük geçersiz kılma
/// olarak `GEMINI_THINKING_LEVEL` + `media_resolution = "high"` ile zincir üretir.
pub fn load_gemini_model_chain() -> Vec<GeminiModelEntry> {
    if let Ok(raw) = std::env::var("GEMINI_MODEL")
        && !raw.trim().is_empty()
    {
        let level = resolve_thinking_level();
        let models = sanitize_gemini_models(
            raw.split(',')
                .map(|s| s.trim().trim_start_matches("models/").to_string())
                .filter(|s| !s.is_empty())
                .collect(),
        );
        if !models.is_empty() {
            return models
                .into_iter()
                .map(|model| GeminiModelEntry {
                    model,
                    thinking_level: level.clone(),
                    media_resolution: default_media_resolution(),
                    api_key_env: default_api_key_env(),
                    daily_limit: None,
                })
                .collect();
        }
    }

    let cfg = read_gemini_models_config_file();
    let filtered: Vec<GeminiModelEntry> = cfg
        .models
        .into_iter()
        .filter(|e| !e.model.trim().is_empty() && !is_forbidden_gemini_model(&e.model))
        .map(|e| normalize_model_entry(e, "high"))
        .collect();

    if filtered.is_empty() {
        vec![GeminiModelEntry {
            model: DEFAULT_GEMINI_MODEL.to_string(),
            thinking_level: default_thinking_level(),
            media_resolution: default_media_resolution(),
            api_key_env: default_api_key_env(),
            daily_limit: None,
        }]
    } else {
        filtered
    }
}

/// Ön görsel kapı (Flash-Lite, `resolution: "low"`) model zincirini okur.
pub fn load_gemini_gate_chain() -> Vec<GeminiModelEntry> {
    read_gemini_models_config_file()
        .gate_models
        .into_iter()
        .filter(|e| !e.model.trim().is_empty())
        .map(|e| normalize_model_entry(e, "low"))
        .collect()
}

fn resolve_entry_api_key(
    entry: &GeminiModelEntry,
    default_gemini_key: Option<&str>,
) -> Option<String> {
    let env_name = entry.api_key_env.trim();
    if env_name.is_empty() || env_name == "GEMINI_API_KEY" {
        default_gemini_key
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                std::env::var("GEMINI_API_KEY")
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
    } else {
        std::env::var(env_name)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

type DailyQuotaKey = (chrono::NaiveDate, String, String);
type DailyQuotaMap = std::collections::HashMap<DailyQuotaKey, usize>;

static DAILY_QUOTA_TRACKER: std::sync::OnceLock<std::sync::Mutex<DailyQuotaMap>> =
    std::sync::OnceLock::new();

/// Günlük istek tavanını kontrol eder ve uygunsa sayacı 1 artırır.
fn try_consume_daily_quota(entry: &GeminiModelEntry) -> bool {
    let Some(limit) = entry.daily_limit else {
        return true;
    };
    let map = DAILY_QUOTA_TRACKER.get_or_init(|| std::sync::Mutex::new(Default::default()));
    let mut guard = map.lock().unwrap_or_else(|p| p.into_inner());
    let today = chrono::Utc::now().date_naive();
    guard.retain(|(d, _, _), _| *d == today);
    let key = (today, entry.api_key_env.clone(), entry.model.clone());
    let count = guard.entry(key).or_insert(0);
    if *count >= limit {
        return false;
    }
    *count += 1;
    true
}

/// Ön görsel kapı sonucu.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct VisualGateResult {
    pub is_relevant: bool,
    pub document_type: String,
    #[serde(default)]
    pub reason: String,
}

/// Görsel alakasız (trol, ekran görüntüsü, afiş vb.) bulunduğunda dönen tipli hata.
#[derive(Debug, Clone)]
pub struct VisualGateRejectedError {
    pub reason: String,
}

impl std::fmt::Display for VisualGateRejectedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Görsel menü/fiyat/al-götür değil: {}", self.reason)
    }
}

impl std::error::Error for VisualGateRejectedError {}

/// Ucuz ve düşük çözünürlüklü Flash-Lite kapısıyla görselin gerçek bir menü,
/// al-götür listesi veya fiyat panosu olup olmadığını doğrular.
pub async fn run_visual_gate(
    client: &Client,
    gemini_api_key: Option<&str>,
    image_bytes: &[u8],
    mime_type: &str,
) -> Result<VisualGateResult> {
    let gate_chain = load_gemini_gate_chain();
    if gate_chain.is_empty() {
        return Ok(VisualGateResult {
            is_relevant: true,
            document_type: "unknown".to_string(),
            reason: String::new(),
        });
    }

    let b64 = BASE64.encode(image_bytes);
    let schema = visual_gate_response_schema();
    let req = LlmRequest {
        prompt: "",
        mime_type,
        base64_data: &b64,
        input_type: "image",
        schema: Some(&schema),
    };

    let mut attempted = false;
    let mut last_error = String::new();
    for entry in &gate_chain {
        let Some(key) = resolve_entry_api_key(entry, gemini_api_key) else {
            continue;
        };
        if !try_consume_daily_quota(entry) {
            tracing::warn!(
                "Ön kapı günlük tavanı doldu ({} / {}), sonraki kapı modeline geçiliyor.",
                entry.model,
                entry.api_key_env
            );
            continue;
        }
        attempted = true;
        match call_gemini(
            client,
            &key,
            &entry.model,
            &entry.thinking_level,
            &entry.media_resolution,
            &req,
        )
        .await
        {
            Ok(raw) => {
                let cleaned = clean_json_markdown(&raw);
                let parsed: VisualGateResult = serde_json::from_str(cleaned)
                    .with_context(|| format!("Ön kapı JSON ayrıştırılamadı: {cleaned}"))?;
                return Ok(parsed);
            }
            Err(e) => {
                last_error = format!("{e:#}");
                tracing::warn!("Ön kapı hatası ({}): {}", entry.model, last_error);
            }
        }
    }

    if !attempted {
        return Ok(VisualGateResult {
            is_relevant: true,
            document_type: "unknown".to_string(),
            reason: String::new(),
        });
    }

    anyhow::bail!("Ön görsel kapı tüm modellerde başarısız: {last_error}")
}

/// `GEMINI_MODEL` ortam değişkenini veya `config/ingest/gemini_models.json` dosyasını
/// sıralı model adı listesine çözer.
pub fn resolve_gemini_models() -> Vec<String> {
    load_gemini_model_chain()
        .into_iter()
        .map(|e| e.model)
        .collect()
}

/// Birincil modeli döndürür (başlangıç erişilebilirlik kontrolü için).
pub fn resolve_gemini_model() -> String {
    resolve_gemini_models()
        .into_iter()
        .next()
        .unwrap_or_else(|| DEFAULT_GEMINI_MODEL.to_string())
}

/// Muhakeme (reasoning/thinking) seviyesi.
///
/// Canlıda doğrulanan resmî alan: `generation_config.thinking_level`
/// (`high` -> HTTP 200 ve thought token üretimi; üst seviye `thinking_level`
/// ve `reasoning_effort` ise "Unknown parameter" ile 400 döner).
pub fn resolve_thinking_level() -> String {
    std::env::var("GEMINI_THINKING_LEVEL")
        .ok()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "low".to_string())
}

/// Kota/yoğunluk kaynaklı hatalarda modeli değiştirmek gerekir.
///
/// Aynı modeli tekrar denemek 20 istek/gün gibi kotalarda boşa harcamadır;
/// bu hatalarda zincirdeki sonraki modele geçilir.
fn is_model_switchable_error(err_msg: &str) -> bool {
    let msg = err_msg.to_lowercase();
    // Yoğunluk/kota ve geçici sunucu hataları: aynı modeli zorlamak yerine
    // zincirdeki sonraki modele, ardından sonraki sağlayıcıya geçilir.
    const MARKERS: [&str; 12] = [
        "429",
        "too_many_requests",
        "rate limit",
        "resource_exhausted",
        "503",
        "502",
        "504",
        "unavailable",
        "high demand",
        "overloaded",
        "deadline exceeded",
        "timeout",
    ];
    MARKERS.iter().any(|marker| msg.contains(marker))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmProvider {
    OpenRouter,
    Gemini,
}

/// OpenRouter varsayılan modeli. `~` öneki "Gemini Flash ailesinin en güncel
/// modeline yönlendir" anlamına gelir (canlıda `google/gemini-3.8-flash`'a çözülür).
pub const DEFAULT_OPENROUTER_MODEL: &str = "~google/gemini-flash-latest";

/// `LLM_PROVIDER_ORDER` ortam değişkenini sağlayıcı sırasına çözer.
pub fn resolve_provider_order() -> Vec<LlmProvider> {
    let raw = std::env::var("LLM_PROVIDER_ORDER").unwrap_or_default();
    let mut out: Vec<LlmProvider> = raw
        .split(',')
        .filter_map(|s| match s.trim().to_lowercase().as_str() {
            "openrouter" | "or" => Some(LlmProvider::OpenRouter),
            "gemini" | "google" => Some(LlmProvider::Gemini),
            _ => None,
        })
        .collect();
    if out.is_empty() {
        out = vec![LlmProvider::Gemini];
    }
    out
}

/// Tüm zincir başarısız olduğunda zincirin kaç kez baştan deneneceği.
///
/// `503 "high demand"` gibi yoğunluk hataları saniyeler içinde geçebilir; tek
/// turda pes etmek dosyayı gereksiz yere kuyrukta bekletir.
fn chain_passes() -> usize {
    std::env::var("LLM_CHAIN_PASSES")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|p| *p > 0)
        .map(|p| p.min(5))
        .unwrap_or(2)
}

/// Zincir turları arasındaki taban bekleme (ms); tur başına doğrusal artar.
fn chain_retry_delay_ms() -> u64 {
    std::env::var("LLM_CHAIN_RETRY_BASE_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|d| d.min(30_000))
        .unwrap_or(2_000)
}

/// Yoğunluk hatasından sonra sonraki modele geçmeden önceki bekleme (ms).
fn model_switch_delay_ms() -> u64 {
    std::env::var("LLM_MODEL_SWITCH_DELAY_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|d| d.min(30_000))
        .unwrap_or(1_500)
}

fn openrouter_api_key() -> Option<String> {
    std::env::var("OPENROUTER_API_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
}

fn openrouter_model() -> String {
    std::env::var("OPENROUTER_MODEL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_OPENROUTER_MODEL.to_string())
}

fn openrouter_reasoning_effort() -> String {
    std::env::var("OPENROUTER_REASONING_EFFORT")
        .ok()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "low".to_string())
}

/// LLM ayrıştırma için en az bir sağlayıcı (yerel llama-server, Gemini veya OpenRouter) yapılandırılmış mı?
pub fn llm_available(gemini_api_key: Option<&str>) -> bool {
    let paid_gemini = std::env::var("GEMINI_PAID_API_KEY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    gemini_api_key.is_some() || paid_gemini || openrouter_api_key().is_some()
}

/// LLM metnini menü veritabanına çevirir; boş sonuç hata sayılır.
///
/// Boş menü "başarı" sayılırsa dosya vault'a taşınır ve veri sessizce
/// kaybolur; bu yüzden 0 gün dönen sonuç hata olarak ele alınır.
/// İkinci değer, `date_raw` çapraz doğrulama uyuşmazlıklarını taşır.
#[allow(dead_code)]
fn parse_and_finalize(text: &str, file_name_hint: &str) -> Result<(MenuDatabase, Vec<String>)> {
    let (payload, mismatches) = parse_and_finalize_polymorphic(text, file_name_hint)?;
    match payload {
        crate::domain::models::ParsedDocumentPayload::DailyMenu(db) => Ok((db, mismatches)),
        _ => anyhow::bail!("Ayrıştırma sonucu günlük tabldot menüsü değil."),
    }
}

/// LLM yanıtını çok biçimli (Polymorphic) veri yüküne (`ParsedDocumentPayload`) çevirir.
/// Günlük menü, tavan fiyat panosu veya Al Götür paketi başarıyla yapılandırılır.
pub fn parse_and_finalize_polymorphic(
    text: &str,
    file_name_hint: &str,
) -> Result<(crate::domain::models::ParsedDocumentPayload, Vec<String>)> {
    let cleaned = clean_json_markdown(text);
    let val: serde_json::Value =
        serde_json::from_str(cleaned).context("Ayrıştırma sonucu geçerli bir JSON değil")?;

    let doc_type = val
        .get("document_type")
        .and_then(|t| t.as_str())
        .unwrap_or("");

    // 1. Resmi Fiyat Panosu
    if doc_type == "official_pricing" || (doc_type.is_empty() && val.get("pricing_board").is_some())
    {
        let pricing_val = val.get("pricing_board").unwrap_or(&val);
        let items_val = pricing_val.get("items").and_then(|i| i.as_array());
        if let Some(items_arr) = items_val
            && !items_arr.is_empty()
        {
            let mut pricing_items = Vec::new();
            for item in items_arr {
                let meal_type = item
                    .get("meal_type")
                    .and_then(|m| m.as_str())
                    .unwrap_or("dinner")
                    .to_lowercase();
                let category_name = item
                    .get("category_name")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_uppercase();
                let portion_amount = item
                    .get("portion_amount")
                    .and_then(|p| p.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let price_num = item.get("price").and_then(|p| p.as_f64()).unwrap_or(0.0);
                if !category_name.is_empty() {
                    pricing_items.push(crate::domain::models::PricingCategoryItem {
                        meal_type,
                        category_name,
                        portion_amount,
                        price: sea_orm::prelude::Decimal::from_f64_retain(price_num)
                            .unwrap_or_default(),
                    });
                }
            }

            let period_start = pricing_val
                .get("period_start")
                .and_then(|s| s.as_str())
                .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
            let period_end = pricing_val
                .get("period_end")
                .and_then(|s| s.as_str())
                .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
            let academic_year = val
                .get("academic_year")
                .and_then(|s| s.as_str())
                .map(|s| s.to_string());
            let city_slug = val
                .get("city")
                .and_then(|s| s.as_str())
                .map(|s| s.to_lowercase());

            return Ok((
                crate::domain::models::ParsedDocumentPayload::OfficialPricing(
                    crate::domain::models::OfficialPricingData {
                        city_slug,
                        academic_year,
                        period_start,
                        period_end,
                        items: pricing_items,
                    },
                ),
                Vec::new(),
            ));
        }
    }

    // 2. Çok Biçimli Menü / Al Götür / Compound Ayrıştırması
    let takeaway_opt = parse_takeaway_from_value(&val);
    let menu_opt = if let Ok((mut db, mismatches)) =
        crate::pipeline::l0_router::json_dp::parse_json_str_with_diagnostics(
            cleaned,
            file_name_hint,
        ) {
        if !db.is_empty() {
            for day_data in db.values_mut() {
                crate::quality::cqs_validator::finalize_day_metadata(day_data);
            }
            Some((db, mismatches))
        } else {
            None
        }
    } else {
        None
    };

    if doc_type == "compound" || (takeaway_opt.is_some() && menu_opt.is_some()) {
        let (db, mismatches) = menu_opt.unwrap_or_default();
        return Ok((
            crate::domain::models::ParsedDocumentPayload::Compound {
                menu: if db.is_empty() { None } else { Some(db) },
                pricing: None,
                takeaway: takeaway_opt,
            },
            mismatches,
        ));
    }

    if let Some(takeaway_data) = takeaway_opt {
        return Ok((
            crate::domain::models::ParsedDocumentPayload::Takeaway(takeaway_data),
            Vec::new(),
        ));
    }

    if let Some((db, mismatches)) = menu_opt {
        return Ok((
            crate::domain::models::ParsedDocumentPayload::DailyMenu(db),
            mismatches,
        ));
    }

    anyhow::bail!(
        "Ayrıştırma sonucu geçerli bir veri (günlük menü, fiyat panosu veya al götür) içermiyor. Ham yanıt: {}",
        cleaned.chars().take(300).collect::<String>()
    );
}

/// Parantez dışındaki üst düzey `" veya "` ayraçlarından alternatif öğeleri böler.
fn split_top_level_veya(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut skip_until = 0usize;

    for (i, ch) in text.char_indices() {
        if i < skip_until {
            continue;
        }
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ' ' if depth == 0 => {
                let slice = &text[i..];
                if slice.len() >= 6
                    && slice.is_char_boundary(6)
                    && slice[..6].eq_ignore_ascii_case(" veya ")
                {
                    let seg = text[start..i].trim();
                    if !seg.is_empty() {
                        parts.push(seg.to_string());
                    }
                    skip_until = i + 6;
                    start = skip_until;
                }
            }
            _ => {}
        }
    }

    let tail = text[start..].trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

fn parse_takeaway_from_value(
    val: &serde_json::Value,
) -> Option<crate::domain::models::TakeawayData> {
    let takeaway_val = val.get("takeaway").unwrap_or(val);
    let pkgs_val = takeaway_val.get("packages").and_then(|p| p.as_array())?;
    if pkgs_val.is_empty() {
        return None;
    }

    let mut packages = Vec::new();
    for pkg in pkgs_val {
        let package_name = pkg
            .get("package_name")
            .and_then(|n| n.as_str())
            .unwrap_or("Al Götür")
            .trim()
            .to_string();
        let mut slots = Vec::new();
        if let Some(slots_arr) = pkg.get("slots").and_then(|s| s.as_array()) {
            for slot in slots_arr {
                let slot_index =
                    slot.get("slot_index").and_then(|i| i.as_i64()).unwrap_or(1) as i32;
                let slot_title = slot
                    .get("slot_title")
                    .and_then(|t| t.as_str())
                    .map(|s| s.trim().to_string());
                let is_required = slot
                    .get("is_required")
                    .and_then(|r| r.as_bool())
                    .unwrap_or(true);
                let mut items = Vec::new();
                if let Some(items_arr) = slot.get("items").and_then(|i| i.as_array()) {
                    for item in items_arr {
                        let dish_name = item
                            .get("dish_name")
                            .or_else(|| item.get("name"))
                            .and_then(|n| n.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let portion = item
                            .get("portion")
                            .or_else(|| item.get("amount"))
                            .and_then(|p| p.as_str())
                            .map(|s| s.trim().to_string());
                        if !dish_name.is_empty() {
                            let split = split_top_level_veya(&dish_name);
                            if split.len() > 1 {
                                for part in split {
                                    items.push(crate::domain::models::TakeawayItemData {
                                        dish_name: part,
                                        portion: None,
                                    });
                                }
                            } else {
                                items.push(crate::domain::models::TakeawayItemData {
                                    dish_name,
                                    portion,
                                });
                            }
                        }
                    }
                }
                slots.push(crate::domain::models::TakeawaySlotData {
                    slot_index,
                    slot_title,
                    is_required,
                    items,
                });
            }
        }
        packages.push(crate::domain::models::TakeawayPackageData {
            package_name,
            slots,
        });
    }

    let mut daily_schedule = Vec::new();
    if let Some(sched_arr) = takeaway_val
        .get("daily_schedule")
        .and_then(|s| s.as_array())
    {
        for entry in sched_arr {
            let date = entry
                .get("date")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let date_raw = entry
                .get("date_raw")
                .and_then(|d| d.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let packages: Vec<String> = entry
                .get("packages")
                .and_then(|p| p.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let note = entry
                .get("note")
                .and_then(|n| n.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if !date.is_empty() && !packages.is_empty() {
                daily_schedule.push(crate::domain::models::TakeawayDailySchedule {
                    date,
                    date_raw,
                    packages,
                    note,
                });
            }
        }
    }

    let academic_year = val
        .get("academic_year")
        .and_then(|s| s.as_str())
        .map(|s| s.to_string());
    let city_slug = val
        .get("city")
        .and_then(|s| s.as_str())
        .map(|s| s.to_lowercase());

    Some(crate::domain::models::TakeawayData {
        city_slug,
        academic_year,
        packages,
        daily_schedule,
    })
}

/// Sağlayıcıdan bağımsız istek verisi (istem metni + belge + şema).
pub struct LlmRequest<'a> {
    pub prompt: &'a str,
    pub mime_type: &'a str,
    pub base64_data: &'a str,
    /// Gemini Interactions API için `document` | `image`.
    pub input_type: &'a str,
    /// İsteğe bağlı yanıt şeması (`None` ise modelden ham düz metin istenir).
    pub schema: Option<&'a serde_json::Value>,
}

/// OpenRouter `/chat/completions` çağrısı (OpenAI uyumlu şema).
///
/// Canlıda doğrulandı: base64 `data:` URI ile PDF ve JPEG kabul edilir,
/// `response_format.json_schema` (strict) ve `reasoning.effort` desteklenir.
async fn call_openrouter(
    client: &Client,
    api_key: &str,
    model: &str,
    effort: &str,
    req: &LlmRequest<'_>,
) -> Result<String> {
    let base_url = std::env::var("OPENROUTER_BASE_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "https://openrouter.ai/api/v1".to_string());
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));

    // Muhakeme token'ları bu bütçeden düşer (doküman uyarısı). effort=medium/high
    // ile çok günlü menülerde 16000 YETMEZ ve yanıt finish_reason='length' ile
    // KESİLİR; bu yüzden cömert bir varsayılan ve env ile ayarlanabilirlik.
    let max_tokens: u64 = std::env::var("OPENROUTER_MAX_TOKENS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(32000);

    let mut content = Vec::new();
    if !req.base64_data.is_empty() {
        // OpenAI / OpenRouter vision standardı: taranmış tablolarda düşük çözünürlüğe
        // düşmemesi için detail="high" zorunlu; görsel parça talimattan önce gelir.
        content.push(json!({
            "type": "image_url",
            "image_url": {
                "url": format!("data:{};base64,{}", req.mime_type, req.base64_data),
                "detail": "high"
            }
        }));
    }
    content.push(json!({
        "type": "text",
        "text": req.prompt
    }));

    let mut payload = json!({
        "model": model,
        "messages": [{
            "role": "user",
            "content": content
        }],
        "max_tokens": max_tokens
    });

    if let Some(schema) = req.schema {
        payload["response_format"] = json!({
            "type": "json_schema",
            "json_schema": { "name": "document", "strict": true, "schema": schema }
        });
    }

    if !effort.is_empty()
        && let Some(obj) = payload.as_object_mut()
    {
        obj.insert("reasoning".to_string(), json!({ "effort": effort }));
    }

    let res = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .header("Content-Type", "application/json")
        .header("HTTP-Referer", "https://kepce.org")
        .header("X-Title", "Kepce Menu Worker")
        .json(&payload)
        .send()
        .await
        .context("OpenRouter isteği atılamadı")?;

    let status = res.status();
    let text_res = res.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("OpenRouter API Error ({}): {}", status, text_res);
    }

    let json_res: serde_json::Value =
        serde_json::from_str(&text_res).context("OpenRouter yanıtı JSON değil")?;

    let choice = json_res
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|a| a.first());

    let finish = choice
        .and_then(|c| c.get("finish_reason"))
        .and_then(|f| f.as_str())
        .unwrap_or("");
    let content = choice
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("");

    // Sağlayıcı akışı bozulursa (502 provider_unavailable) içerik KESİK JSON
    // olarak döner. finish_reason "error"/"length" ise içerik güvenilmezdir;
    // yarım menü kaydedilmemesi için hata döndürülür (sonraki deneme/model).
    if finish == "error" || finish == "length" {
        anyhow::bail!(
            "OpenRouter yanıtı tamamlanmadı (finish_reason='{}'); içerik kesik olabilir.",
            finish
        );
    }

    if content.trim().is_empty() {
        // Doküman uyarısı: muhakeme token'ları max_tokens'ı tüketirse içerik boş
        // döner (finish_reason="length") ve yine faturalanır.
        anyhow::bail!(
            "OpenRouter boş içerik döndürdü (finish_reason='{}'). Muhakeme bütçesi tükenmiş olabilir.",
            finish
        );
    }

    Ok(content.to_string())
}

fn gemini_request_timeout_secs() -> u64 {
    std::env::var("GEMINI_REQUEST_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|&v| v > 0)
        .unwrap_or(120)
}

/// Gemini Interactions API çağrısı; yanıt zarfından menü metnini çıkarır.
async fn call_gemini(
    client: &Client,
    api_key: &str,
    model: &str,
    thinking_level: &str,
    media_resolution: &str,
    req: &LlmRequest<'_>,
) -> Result<String> {
    let url = "https://generativelanguage.googleapis.com/v1beta/interactions";

    let mut input = Vec::new();
    if !req.base64_data.is_empty() {
        let mut media_item = json!({
            "type": req.input_type,
            "mime_type": req.mime_type,
            "data": req.base64_data,
        });
        if !media_resolution.trim().is_empty()
            && let Some(obj) = media_item.as_object_mut()
        {
            obj.insert("resolution".to_string(), json!(media_resolution.trim()));
        }
        input.push(media_item);
    }
    if !req.prompt.trim().is_empty() {
        input.push(json!({
            "type": "text",
            "text": req.prompt
        }));
    }

    let response_format = if let Some(schema) = req.schema {
        json!({
            "type": "text",
            "mime_type": "application/json",
            "schema": schema
        })
    } else {
        json!({
            "type": "text",
            "mime_type": "text/plain"
        })
    };

    let mut payload = json!({
        "model": model,
        "store": false,
        "input": input,
        "response_format": response_format
    });

    if !thinking_level.is_empty() {
        let gen_config = json!({
            "thinking_level": thinking_level
        });
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("generation_config".to_string(), gen_config);
        }
    }

    let res = client
        .post(url)
        .timeout(std::time::Duration::from_secs(gemini_request_timeout_secs()))
        .header("x-goog-api-key", api_key)
        .json(&payload)
        .send()
        .await
        .context("Gemini isteği atılamadı")?;

    let status = res.status();
    let text_res = res.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("Gemini API Error ({}): {}", status, text_res);
    }

    let json_res: serde_json::Value =
        serde_json::from_str(&text_res).context("Gemini yanıtı JSON değil")?;

    extract_response_text(&json_res)
        .or_else(|| find_menu_json_deep(&json_res))
        .ok_or_else(|| anyhow::anyhow!("Gemini yanıtından metin çıkarılamadı"))
}

/// Belge/görsel menü çıkarım prompt'u (tek kaynak / single source of truth).
///
/// Çok bölümlü belgelerde (ör. ayrı Kahvaltı ve Akşam Yemeği tabloları) modelin
/// ikinci tabloyu atlaması **sessiz veri kaybına** yol açar (canlıda gözlendi:
/// aynı PDF bazen 31 gün, bazen yalnızca akşam 14 gün olarak çıkarıldı). Bu yüzden
/// "her tabloyu ayrı ayrı çıkar, ilk tablodan sonra durma" talimatı açıkça verilir.
fn is_chatter_line(line: &str) -> bool {
    let lower = line.to_lowercase();
    let trimmed = lower.trim();
    if trimmed.is_empty() {
        return true;
    }
    trimmed.starts_with("//")
        || trimmed.starts_with("/*")
        || trimmed.contains("umarım")
        || trimmed.contains("yardımcı")
        || trimmed.contains("rica ederim")
        || trimmed.contains("iyi çalışmalar")
        || trimmed.contains("kolay gelsin")
        || trimmed.contains("afiyet olsun")
        || trimmed.contains("başka bir sorunuz")
        || trimmed.contains("herhangi bir sorunuz")
        || trimmed.contains("lütfen iletin")
        || trimmed.contains("sorunuz olursa")
        || trimmed.contains("tablo aşağıda")
        || trimmed.contains("işte tablonun")
        || trimmed.contains("işte menü")
        || trimmed.contains("aşağıdaki tablo")
        || trimmed.contains("tabloyu inceledim")
        || trimmed.contains("aktarılmıştır")
        || trimmed.contains("dönüştürülmüştür")
        || trimmed.contains("hope this helps")
        || trimmed.contains("let me know")
        || trimmed.contains("feel free")
        || trimmed.contains("here is the")
        || trimmed.contains("certainly")
        || trimmed.contains("as requested")
}

fn is_table_header_or_first_row(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() || is_chatter_line(t) {
        return false;
    }

    let has_delim = t.contains(',') || t.contains(';') || t.contains('\t') || t.contains('|');
    if !has_delim {
        return false;
    }

    let lower = t.to_lowercase();
    lower.contains("tarih")
        || lower.contains("gün")
        || lower.contains("gun")
        || lower.contains("yemek")
        || lower.contains("ürün")
        || lower.contains("urun")
        || lower.contains("kahvalt")
        || lower.contains("akşam")
        || lower.contains("aksam")
        || lower.contains("öğle")
        || lower.contains("ogle")
        || lower.contains("menü")
        || lower.contains("menu")
        || lower.contains("kalori")
        || lower.contains("enerji")
        || lower.contains("gramaj")
        || lower.contains("miktar")
        || lower.contains("porsiyon")
        || lower.contains("fiyat")
        || lower.contains("pazartesi")
        || lower.contains("perşembe")
        || lower.contains("cuma")
        || t.contains(".202")
        || t.contains("-202")
        || t.contains("/202")
}

fn is_table_row_or_footnote(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() || is_chatter_line(t) {
        return false;
    }

    if t.starts_with("---")
        || t.starts_with('*')
        || t.starts_with('•')
        || t.starts_with("- ")
        || t.to_lowercase().starts_with("not:")
        || t.to_lowercase().starts_with("not :")
        || t.to_lowercase().starts_with("dipnot:")
        || t.to_lowercase().starts_with("dipnot :")
    {
        return true;
    }

    let comma_count = t.chars().filter(|&c| c == ',').count();
    let semi_count = t.chars().filter(|&c| c == ';').count();
    let tab_count = t.chars().filter(|&c| c == '\t').count();
    let pipe_count = t.chars().filter(|&c| c == '|').count();

    if comma_count >= 2 || semi_count >= 2 || tab_count >= 2 || pipe_count >= 3 {
        return true;
    }

    let has_date = t.contains(".202") || t.contains("-202") || t.contains("/202");
    has_date && (comma_count >= 1 || semi_count >= 1 || tab_count >= 1)
}

pub fn clean_csv_markdown(raw: &str) -> &str {
    let trimmed = raw.trim();

    // 1. Kod bloğu ayıklama: Çıktıda ``` bloğu varsa, bloğun içindeki metni aday olarak seç.
    let candidate = if let Some(start_pos) = trimmed.find("```") {
        let after_fence = &trimmed[start_pos + 3..];
        let content_start = if let Some(nl) = after_fence.find('\n') {
            let tag = after_fence[..nl].trim().to_lowercase();
            if tag.is_empty() || tag == "csv" || tag == "tsv" || tag == "text" || tag == "markdown"
            {
                nl + 1
            } else {
                0
            }
        } else {
            0
        };
        let inner = &after_fence[content_start..];
        if let Some(end_pos) = inner.find("```") {
            inner[..end_pos].trim()
        } else {
            inner.trim()
        }
    } else {
        trimmed
    };

    // 2. Tablo sınırlarını bul: Başlangıç başlık/veri satırı ile son geçerli veri/dipnot satırı arasındaki bloğu kes.
    let lines: Vec<&str> = candidate.lines().collect();
    if let Some(first_idx) = lines.iter().position(|l| is_table_header_or_first_row(l)) {
        let table_slice = &lines[first_idx..];
        if let Some(last_offset) = table_slice
            .iter()
            .rposition(|l| is_table_row_or_footnote(l))
        {
            let start_byte = lines[first_idx].as_ptr() as usize - candidate.as_ptr() as usize;
            let end_line = table_slice[last_offset];
            let end_byte =
                (end_line.as_ptr() as usize + end_line.len()) - candidate.as_ptr() as usize;
            if start_byte <= end_byte && end_byte <= candidate.len() {
                return candidate[start_byte..end_byte].trim();
            }
        }
    }

    candidate
}

/// Çıkarılan ham CSV ızgarasının geçerli bir tablo olup olmadığını doğrular.
pub fn validate_table_grid(csv_content: &str) -> Result<()> {
    let table_part = csv_content
        .split("---DIPNOTLAR---")
        .next()
        .unwrap_or(csv_content);

    let lines: Vec<&str> = table_part
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    if lines.len() < 2 {
        anyhow::bail!(
            "Tablo ızgarası yetersiz (en az 2 satır bekleniyordu, {} satır bulundu)",
            lines.len()
        );
    }

    let has_date_or_keyword = lines.iter().any(|line| {
        let lower = line.to_lowercase();
        lower.contains("kahvalt")
            || lower.contains("akşam")
            || lower.contains("aksam")
            || lower.contains("öğle")
            || lower.contains("ogle")
            || lower.contains("menü")
            || lower.contains("menu")
            || lower.contains("tarih")
            || lower.contains("pazartesi")
            || lower.contains("salı")
            || lower.contains("çarşamba")
            || lower.contains("perşembe")
            || lower.contains("cuma")
            || lower.contains("cumartesi")
            || lower.contains("pazar")
            || lower.contains("fiyat")
            || lower.contains("ücret")
            || lower.contains("çorba")
            || lower.contains("corba")
            || lower.contains("paket")
            || line.contains(".202")
            || line.contains("-202")
            || line.contains("/202")
    });

    if !has_date_or_keyword {
        anyhow::bail!(
            "Tablo ızgarasında geçerli bir menü, tarih veya öğün anahtar kelimesi tespit edilemedi"
        );
    }

    Ok(())
}

/// Etiketli ızgara (tagged grid) içeriğinden markdown çitlerini ve gereksiz kalıntıları temizler.
pub fn clean_tagged_grid(raw: &str) -> &str {
    let trimmed = raw.trim();

    if let Some(start_pos) = trimmed.find("```") {
        let after_fence = &trimmed[start_pos + 3..];
        let content_start = if let Some(nl) = after_fence.find('\n') {
            let tag = after_fence[..nl].trim().to_lowercase();
            if tag.is_empty() || tag == "text" || tag == "csv" || tag == "tsv" || tag == "markdown"
            {
                nl + 1
            } else {
                0
            }
        } else {
            0
        };
        let inner = &after_fence[content_start..];
        if let Some(end_pos) = inner.find("```") {
            inner[..end_pos].trim()
        } else {
            inner.trim()
        }
    } else {
        trimmed
    }
}

/// Etiketli ızgara içeriğinin geçerli bloklar veya menü satırları içerip içermediğini doğrular.
pub fn validate_tagged_grid(content: &str) -> Result<()> {
    let trimmed = content.trim();
    if trimmed.len() < 10 {
        anyhow::bail!("Etiketli ızgara içeriği çok kısa veya boş");
    }

    let lines: Vec<&str> = trimmed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !is_chatter_line(l))
        .collect();

    if lines.len() < 2 {
        anyhow::bail!(
            "Izgara satır sayısı yetersiz (en az 2 satır bekleniyordu, {} satır bulundu)",
            lines.len()
        );
    }

    let has_tagged_block = lines.iter().any(|line| {
        line.starts_with("[BELGE_TURU")
            || line.starts_with("[TABLO")
            || line.starts_with("[PAKETLER")
            || line.starts_with("[TAKVİM")
            || line.starts_with("[TAKVIM")
            || line.starts_with("[DIPNOTLAR")
            || line.starts_with("[DİPNOTLAR")
    });

    let has_date_or_keyword = lines.iter().any(|line| {
        let lower = line.to_lowercase();
        lower.contains("kahvalt")
            || lower.contains("akşam")
            || lower.contains("aksam")
            || lower.contains("öğle")
            || lower.contains("ogle")
            || lower.contains("menü")
            || lower.contains("menu")
            || lower.contains("tarih")
            || lower.contains("pazartesi")
            || lower.contains("salı")
            || lower.contains("sali")
            || lower.contains("çarşamba")
            || lower.contains("carsamba")
            || lower.contains("perşembe")
            || lower.contains("persembe")
            || lower.contains("cuma")
            || lower.contains("cumartesi")
            || lower.contains("pazar")
            || lower.contains("fiyat")
            || lower.contains("ücret")
            || lower.contains("çorba")
            || lower.contains("corba")
            || lower.contains("paket")
            || lower.contains("sandviç")
            || lower.contains("sandvic")
            || line.contains(".202")
            || line.contains("-202")
            || line.contains("/202")
    });

    if !has_tagged_block && !has_date_or_keyword {
        anyhow::bail!(
            "Izgara içeriğinde geçerli bir etiket bloğu veya menü anahtar kelimesi bulunamadı"
        );
    }

    Ok(())
}

/// Sağlayıcı zincirini (OpenRouter -> Gemini) çalıştırır ve modelden gelen ham metni döner.
pub async fn call_llm_chain_raw(
    client: &Client,
    req: &LlmRequest<'_>,
    gemini_api_key: Option<&str>,
) -> Result<String> {
    if !req.base64_data.is_empty() && !req.mime_type.starts_with("image/") {
        anyhow::bail!(
            "VLM katmanına ham {} gönderilemez; yalnızca görsel (image/*) kabul edilir",
            req.mime_type
        );
    }

    let providers = resolve_provider_order();
    let openrouter_key = openrouter_api_key();
    let openrouter_model = openrouter_model();
    let openrouter_effort = openrouter_reasoning_effort();
    let gemini_chain = load_gemini_model_chain();

    const MAX_ATTEMPTS_PER_MODEL: usize = 2;
    let mut last_error = String::new();
    let mut attempted_any = false;

    let passes = chain_passes();
    let base_delay_ms = chain_retry_delay_ms();
    let mut plan: Vec<(usize, LlmProvider)> = Vec::with_capacity(passes * providers.len());
    for pass in 1..=passes {
        for provider in providers.iter().copied() {
            plan.push((pass, provider));
        }
    }

    let mut current_pass = 0usize;
    for (pass, provider) in plan {
        if pass != current_pass {
            current_pass = pass;
            if pass > 1 {
                let wait_ms = base_delay_ms * (pass as u64 - 1);
                tracing::warn!(
                    "LLM zinciri {}/{} kez denenecek ({} ms bekleniyor). Son hata: {}",
                    pass,
                    passes,
                    wait_ms,
                    last_error
                );
                tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
            }
        }

        match provider {
            LlmProvider::OpenRouter => {
                let Some(key) = openrouter_key.as_deref() else {
                    tracing::warn!("OpenRouter atlanıyor: OPENROUTER_API_KEY ayarlanmamış.");
                    continue;
                };
                attempted_any = true;

                for attempt in 1..=MAX_ATTEMPTS_PER_MODEL {
                    tracing::info!(
                        "  OpenRouter Denemesi {}/{} (Model: {}, effort: {})...",
                        attempt,
                        MAX_ATTEMPTS_PER_MODEL,
                        openrouter_model,
                        openrouter_effort
                    );

                    match call_openrouter(client, key, &openrouter_model, &openrouter_effort, req)
                        .await
                    {
                        Ok(text) => return Ok(text),
                        Err(e) => {
                            let msg = format!("{:?}", e);
                            tracing::warn!("  Hata: {}", msg);
                            last_error = msg.clone();
                            if is_model_switchable_error(&msg) {
                                break;
                            }
                        }
                    }
                }
            }
            LlmProvider::Gemini => {
                // Ücretsiz kotayı korumak için Gemini yalnızca 1. turda ve
                // model başına tek deneme ile çağrılır; 429/503'te sonraki modele veya queued_retry'a düşer.
                if pass > 1 {
                    continue;
                }

                for (model_idx, entry) in gemini_chain.iter().enumerate() {
                    let is_last_model = model_idx + 1 == gemini_chain.len();
                    let Some(key) = resolve_entry_api_key(entry, gemini_api_key) else {
                        tracing::debug!(
                            "Gemini modeli {} atlanıyor ({} ayarlanmamış).",
                            entry.model,
                            entry.api_key_env
                        );
                        continue;
                    };
                    if !try_consume_daily_quota(entry) {
                        tracing::warn!(
                            "Gemini günlük tavanı doldu ({} / {}), sonraki modele geçiliyor.",
                            entry.model,
                            entry.api_key_env
                        );
                        last_error = format!(
                            "429 daily_limit exhausted for {} ({})",
                            entry.model, entry.api_key_env
                        );
                        continue;
                    }
                    attempted_any = true;

                    tracing::info!(
                        "  Gemini Tekil Deneme ({}/{}, Model: {}, key: {}, thinking: {}, resolution: {})...",
                        model_idx + 1,
                        gemini_chain.len(),
                        entry.model,
                        entry.api_key_env,
                        entry.thinking_level,
                        entry.media_resolution
                    );

                    match call_gemini(
                        client,
                        &key,
                        &entry.model,
                        &entry.thinking_level,
                        &entry.media_resolution,
                        req,
                    )
                    .await
                    {
                        Ok(text) => return Ok(text),
                        Err(e) => {
                            let msg = format!("{:?}", e);
                            tracing::warn!("  Hata ({}): {}", entry.model, msg);
                            last_error = msg.clone();
                        }
                    }

                    if !is_last_model {
                        if is_model_switchable_error(&last_error) {
                            let wait = model_switch_delay_ms();
                            tracing::warn!(
                                "  Yoğunluk/kota hatası; {} ms sonra sonraki modele geçilecek.",
                                wait
                            );
                            tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
                        }
                        tracing::warn!(
                            "  '{}' modeli başarısız oldu, zincirdeki sonraki modele geçiliyor: '{}'",
                            entry.model,
                            gemini_chain[model_idx + 1].model
                        );
                    }
                }
            }
        }
    }

    if !attempted_any {
        anyhow::bail!(
            "Hiçbir LLM sağlayıcısı yapılandırılmamış (OPENROUTER_API_KEY / GEMINI_API_KEY)."
        );
    }

    anyhow::bail!(
        "Tüm LLM sağlayıcıları başarısız oldu ({} tur). Son hata: {}",
        passes,
        last_error
    );
}

/// Görsel veya PDF belgeden saf CSV ızgarasını çıkarır (Aşama 1).
pub async fn extract_table_grid_csv(
    client: &Client,
    file_bytes: &[u8],
    mime_type: &str,
    gemini_api_key: Option<&str>,
) -> Result<String> {
    let base64_data = BASE64.encode(file_bytes);
    let input_type = if mime_type == "application/pdf" {
        "document"
    } else {
        "image"
    };

    let req = LlmRequest {
        prompt: TABLE_GRID_EXTRACTION_PROMPT,
        mime_type,
        base64_data: &base64_data,
        input_type,
        schema: None,
    };

    let raw = call_llm_chain_raw(client, &req, gemini_api_key).await?;
    let cleaned = clean_csv_markdown(&raw);
    Ok(cleaned.to_string())
}

/// Doğrulanmış CSV metnini tipli çok biçimli JSON veri yüküne dönüştürür (Aşama 2).
pub async fn parse_csv_to_polymorphic(
    client: &Client,
    csv_content: &str,
    file_name_hint: &str,
    gemini_api_key: Option<&str>,
) -> Result<(crate::domain::models::ParsedDocumentPayload, Vec<String>)> {
    // Önce deterministik Rust CSV ayrıştırıcısını dene (LLM çağrısı, gecikme ve halüsinasyon yok)
    if let Ok(payload) =
        crate::pipeline::l0_router::csv_dp::parse_csv_grid_to_payload(csv_content, file_name_hint)
    {
        tracing::info!("CSV tablosu saf Rust (csv_grid) ile deterministik olarak ayrıştırıldı.");
        return Ok((payload, Vec::new()));
    }

    let prompt = build_csv_to_menu_prompt(csv_content);
    let schema = daily_menu_table_response_schema();

    let req = LlmRequest {
        prompt: &prompt,
        mime_type: "text/plain",
        base64_data: "",
        input_type: "text",
        schema: Some(&schema),
    };

    let raw_json = call_llm_chain_raw(client, &req, gemini_api_key).await?;
    tracing::info!(
        "Aşama 2 LLM ham yanıtı ({} karakter): {}",
        raw_json.len(),
        raw_json.chars().take(200).collect::<String>()
    );
    parse_and_finalize_polymorphic(&raw_json, file_name_hint)
}

/// Görsel veya PDF sayfadan etiketli ızgarayı çıkarır (Aşama 1).
pub async fn extract_page_tagged_grid(
    client: &Client,
    page_bytes: &[u8],
    mime_type: &str,
    gemini_api_key: Option<&str>,
) -> Result<String> {
    let base64_data = BASE64.encode(page_bytes);
    let input_type = if mime_type == "application/pdf" {
        "document"
    } else {
        "image"
    };

    let req = LlmRequest {
        prompt: TAGGED_GRID_EXTRACTION_PROMPT,
        mime_type,
        base64_data: &base64_data,
        input_type,
        schema: None,
    };

    let raw = call_llm_chain_raw(client, &req, gemini_api_key).await?;
    let cleaned = clean_tagged_grid(&raw);
    Ok(cleaned.to_string())
}

/// Doğrulanmış etiketli ızgara metnini tipli çok biçimli JSON veri yüküne dönüştürür (Aşama 2).
pub async fn parse_tagged_grid_to_payload(
    client: &Client,
    grid_content: &str,
    file_name_hint: &str,
    gemini_api_key: Option<&str>,
) -> Result<(crate::domain::models::ParsedDocumentPayload, Vec<String>)> {
    // Önce deterministik Rust CSV ayrıştırıcısını dene (LLM çağrısı, gecikme ve halüsinasyon yok)
    if let Ok(payload) =
        crate::pipeline::l0_router::csv_dp::parse_csv_grid_to_payload(grid_content, file_name_hint)
    {
        tracing::info!(
            "Etiketli ızgara saf Rust (csv_grid) ile deterministik olarak ayrıştırıldı."
        );
        return Ok((payload, Vec::new()));
    }

    let prompt = build_tagged_grid_to_payload_prompt(grid_content);
    let schema = unified_document_response_schema();

    let req = LlmRequest {
        prompt: &prompt,
        mime_type: "text/plain",
        base64_data: "",
        input_type: "text",
        schema: Some(&schema),
    };

    let raw_json = call_llm_chain_raw(client, &req, gemini_api_key).await?;
    tracing::info!(
        "Aşama 2 LLM ham yanıtı ({} karakter): {}",
        raw_json.len(),
        raw_json.chars().take(200).collect::<String>()
    );
    parse_and_finalize_polymorphic(&raw_json, file_name_hint)
}

fn merge_into_menu_database(
    target: &mut crate::domain::models::MenuDatabase,
    incoming: crate::domain::models::MenuDatabase,
) {
    for (date_str, incoming_day) in incoming {
        match target.get_mut(&date_str) {
            Some(existing_day) => {
                merge_daily_menu(&mut existing_day.normal, incoming_day.normal);
                merge_daily_menu(&mut existing_day.colyak, incoming_day.colyak);
            }
            None => {
                target.insert(date_str, incoming_day);
            }
        }
    }
}

fn merge_daily_menu(
    target: &mut crate::domain::models::DailyMenu,
    incoming: crate::domain::models::DailyMenu,
) {
    if !incoming.breakfast.is_empty() {
        if target.breakfast.is_empty() {
            target.breakfast = incoming.breakfast;
        } else {
            target.breakfast.extend(incoming.breakfast);
        }
    }
    if incoming.breakfast_kcal.is_some() {
        target.breakfast_kcal = incoming.breakfast_kcal;
    }

    if !incoming.lunch.is_empty() {
        if target.lunch.is_empty() {
            target.lunch = incoming.lunch;
        } else {
            target.lunch.extend(incoming.lunch);
        }
    }
    if incoming.lunch_kcal.is_some() {
        target.lunch_kcal = incoming.lunch_kcal;
    }

    if !incoming.dinner.is_empty() {
        if target.dinner.is_empty() {
            target.dinner = incoming.dinner;
        } else {
            target.dinner.extend(incoming.dinner);
        }
    }
    if incoming.dinner_kcal.is_some() {
        target.dinner_kcal = incoming.dinner_kcal;
    }
}

/// Çok sayfalı veya tek sayfalı belgelerden elde edilen sayfa yüklerini deterministik olarak birleştirir.
pub fn merge_page_payloads(
    pages_results: Vec<(
        crate::domain::models::ParsedDocumentPayload,
        crate::pipeline::ParseDiagnostics,
    )>,
) -> Result<(
    crate::domain::models::ParsedDocumentPayload,
    crate::pipeline::ParseDiagnostics,
)> {
    if pages_results.is_empty() {
        anyhow::bail!("Birleştirilecek sayfa sonucu yok.");
    }

    if pages_results.len() == 1 {
        let (payload, diag) = pages_results.into_iter().next().unwrap();
        return Ok((payload, diag));
    }

    let mut merged_menu: Option<crate::domain::models::MenuDatabase> = None;
    let mut merged_pricing: Option<crate::domain::models::OfficialPricingData> = None;
    let mut merged_takeaway: Option<crate::domain::models::TakeawayData> = None;

    let mut combined_mismatches = Vec::new();
    let mut combined_grid_csv = String::new();
    let mut any_orientation_uncertain = false;

    for (page_idx, (payload, diag)) in pages_results.into_iter().enumerate() {
        let page_num = page_idx + 1;
        combined_mismatches.extend(diag.date_raw_mismatches);
        if diag.orientation_uncertain {
            any_orientation_uncertain = true;
        }
        if let Some(grid) = diag.table_grid_csv {
            if !combined_grid_csv.is_empty() {
                combined_grid_csv.push_str("\n\n");
            }
            combined_grid_csv.push_str(&format!("--- SAYFA {} ---\n{}", page_num, grid));
        }

        match payload {
            crate::domain::models::ParsedDocumentPayload::DailyMenu(db) => {
                merge_into_menu_database(
                    merged_menu.get_or_insert_with(std::collections::HashMap::new),
                    db,
                );
            }
            crate::domain::models::ParsedDocumentPayload::OfficialPricing(pricing) => {
                if let Some(existing) = &mut merged_pricing {
                    existing.items.extend(pricing.items);
                    if existing.period_start.is_none() {
                        existing.period_start = pricing.period_start;
                    }
                    if existing.period_end.is_none() {
                        existing.period_end = pricing.period_end;
                    }
                    if existing.academic_year.is_none() {
                        existing.academic_year = pricing.academic_year;
                    }
                } else {
                    merged_pricing = Some(pricing);
                }
            }
            crate::domain::models::ParsedDocumentPayload::Takeaway(takeaway) => {
                if let Some(existing) = &mut merged_takeaway {
                    existing.packages.extend(takeaway.packages);
                    existing.daily_schedule.extend(takeaway.daily_schedule);
                    if existing.academic_year.is_none() {
                        existing.academic_year = takeaway.academic_year;
                    }
                } else {
                    merged_takeaway = Some(takeaway);
                }
            }
            crate::domain::models::ParsedDocumentPayload::Compound {
                menu,
                pricing,
                takeaway,
            } => {
                if let Some(m) = menu {
                    merge_into_menu_database(
                        merged_menu.get_or_insert_with(std::collections::HashMap::new),
                        m,
                    );
                }
                if let Some(p) = pricing {
                    if let Some(existing) = &mut merged_pricing {
                        existing.items.extend(p.items);
                    } else {
                        merged_pricing = Some(p);
                    }
                }
                if let Some(t) = takeaway {
                    if let Some(existing) = &mut merged_takeaway {
                        existing.packages.extend(t.packages);
                        existing.daily_schedule.extend(t.daily_schedule);
                    } else {
                        merged_takeaway = Some(t);
                    }
                }
            }
        }
    }

    if let (Some(menu), Some(tw)) = (&mut merged_menu, &merged_takeaway) {
        for sched in &tw.daily_schedule {
            let Some(day_data) = menu.get_mut(&sched.date) else {
                continue;
            };
            let joined = sched.packages.join(", ");
            if joined.is_empty() {
                continue;
            }
            let already_has = day_data
                .normal
                .breakfast
                .iter()
                .any(|item| item.takeaway_id.is_some());
            if !already_has {
                day_data
                    .normal
                    .breakfast
                    .push(crate::domain::models::MenuItem {
                        takeaway_id: Some(joined),
                        alternatives: Vec::new(),
                    });
            }
        }
    }

    let final_diag = crate::pipeline::ParseDiagnostics {
        date_raw_mismatches: combined_mismatches,
        table_grid_csv: if combined_grid_csv.is_empty() {
            None
        } else {
            Some(combined_grid_csv)
        },
        orientation_uncertain: any_orientation_uncertain,
        ..Default::default()
    };

    let payload = match (merged_menu, merged_pricing, merged_takeaway) {
        (Some(menu), None, None) => crate::domain::models::ParsedDocumentPayload::DailyMenu(menu),
        (None, Some(pricing), None) => {
            crate::domain::models::ParsedDocumentPayload::OfficialPricing(pricing)
        }
        (None, None, Some(takeaway)) => {
            crate::domain::models::ParsedDocumentPayload::Takeaway(takeaway)
        }
        (menu, pricing, takeaway) => crate::domain::models::ParsedDocumentPayload::Compound {
            menu,
            pricing,
            takeaway,
        },
    };

    Ok((payload, final_diag))
}

/// İki aşamalı sayfa bazlı tablo çıkarım hattı:
/// 1. Aşama: Sayfa Görseli -> Etiketli Izgara / CSV (extract_page_tagged_grid)
/// 2. Aşama: Rust deterministik ızgara denetimi (validate_tagged_grid)
/// 3. Aşama: Doğrulanmış Izgara -> Tipli çok biçimli JSON (parse_tagged_grid_to_payload)
/// 4. Aşama: Sayfalar arası deterministik birleştirme (merge_page_payloads)
pub async fn parse_document_two_stage(
    client: &Client,
    file_bytes: &[u8],
    mime_type: &str,
    file_name_hint: &str,
    gemini_api_key: Option<&str>,
) -> Result<(
    crate::domain::models::ParsedDocumentPayload,
    crate::pipeline::ParseDiagnostics,
)> {
    tracing::info!("İki aşamalı sayfa bazlı tablo çıkarımı başlatılıyor...");

    // Belgeyi sayfa bazında ayrıştır ve dik (0° upright) konuma getir
    let pages = crate::pipeline::l1_vision::orientation::prepare_pages_for_extraction(
        file_bytes, mime_type,
    );
    let total_pages = pages.len();
    tracing::info!(
        "Belge {} sayfa olarak ayrıştırıldı, sayfa sayfa etiketli ızgara çıkarımı yapılacak.",
        total_pages
    );

    let mut page_results = Vec::with_capacity(total_pages);

    for page in pages {
        tracing::info!(
            "Sayfa {}/{} işleniyor (Aşama 1: Etiketli Izgara Çıkarımı)...",
            page.page_number,
            total_pages
        );

        let grid_content =
            extract_page_tagged_grid(client, &page.bytes, &page.mime_type, gemini_api_key).await?;

        tracing::info!(
            "Sayfa {}/{} ızgarası başarıyla çıkarıldı ({} karakter), denetim yapılıyor...",
            page.page_number,
            total_pages,
            grid_content.len()
        );
        validate_tagged_grid(&grid_content)?;

        tracing::info!(
            "Sayfa {}/{} ızgarası doğrulandı, Aşama 2 (tipli çok biçimli JSON) başlatılıyor...",
            page.page_number,
            total_pages
        );
        let (payload, mismatches) =
            parse_tagged_grid_to_payload(client, &grid_content, file_name_hint, gemini_api_key)
                .await?;

        page_results.push((
            payload,
            crate::pipeline::ParseDiagnostics {
                date_raw_mismatches: mismatches,
                table_grid_csv: Some(grid_content),
                ..Default::default()
            },
        ));
    }

    tracing::info!(
        "Tüm sayfalar ({}) başarıyla ayrıştırıldı, yükler birleştiriliyor...",
        total_pages
    );
    merge_page_payloads(page_results)
}

pub async fn parse_document_with_llm_polymorphic(
    client: &Client,
    gemini_api_key: Option<&str>,
    file_path: &Path,
) -> Result<(
    crate::domain::models::ParsedDocumentPayload,
    crate::pipeline::ParseDiagnostics,
)> {
    tracing::info!(
        "Belge LLM (çok biçimli) ile ayrıştırılıyor: {:?}",
        file_path
    );

    let metadata = tokio::fs::metadata(file_path)
        .await
        .context(format!("Dosya metadata'sı okunamadı: {:?}", file_path))?;
    if metadata.len() > 50 * 1024 * 1024 {
        anyhow::bail!("Dosya boyutu limitini aşıyor (max 50MB): {:?}", file_path);
    }

    let file_bytes = tokio::fs::read(file_path)
        .await
        .context(format!("Dosya okunamadı: {:?}", file_path))?;
    let original_mime = detect_mime_type(file_path, &file_bytes);

    let file_name_hint = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document_llm");

    let pages = crate::pipeline::l1_vision::orientation::prepare_pages_for_extraction(
        &file_bytes,
        original_mime,
    );
    if pages.is_empty() {
        anyhow::bail!(
            "Belgeden işlenebilir görsel sayfa üretilemedi: {:?}",
            file_path
        );
    }

    let mut page_results = Vec::with_capacity(pages.len());
    let mut last_reject_reason: Option<String> = None;

    for page in &pages {
        assert!(
            page.mime_type.starts_with("image/"),
            "VLM katmanına yalnızca görsel (image/*) gönderilebilir"
        );

        // Her sayfayı ucuz Flash-Lite (resolution: low) kapısından geçir:
        // çok sayfalı karma PDF'lerde (ör. 1-2. sayfa daily_menu, 3. sayfa takeaway)
        // her sayfa kendi daraltılmış zorunlu şemasıyla çıkarılır.
        let gate = run_visual_gate(client, gemini_api_key, &page.bytes, &page.mime_type).await?;
        if !gate.is_relevant {
            tracing::info!(
                "Sayfa {}/{} ön görsel kapıdan elendi: {}",
                page.page_number,
                pages.len(),
                gate.reason
            );
            last_reject_reason = Some(gate.reason);
            continue;
        }

        let schema = schemas::focused_response_schema_for_gate(&gate.document_type);
        let base64_data = BASE64.encode(&page.bytes);
        let llm_req = LlmRequest {
            prompt: "",
            mime_type: &page.mime_type,
            base64_data: &base64_data,
            input_type: "image",
            schema: Some(&schema),
        };
        let text = call_llm_chain_raw(client, &llm_req, gemini_api_key).await?;
        let (payload, mismatches) = parse_and_finalize_polymorphic(&text, file_name_hint)?;
        page_results.push((
            payload,
            crate::pipeline::ParseDiagnostics {
                date_raw_mismatches: mismatches,
                orientation_uncertain: false,
                ..Default::default()
            },
        ));
    }

    if page_results.is_empty() {
        return Err(anyhow::Error::new(VisualGateRejectedError {
            reason: last_reject_reason
                .unwrap_or_else(|| "Belgede menü, fiyat veya al götür sayfası bulunamadı.".into()),
        }));
    }

    merge_page_payloads(page_results)
}

pub async fn parse_document_with_llm(
    client: &Client,
    gemini_api_key: Option<&str>,
    file_path: &Path,
) -> Result<(MenuDatabase, crate::pipeline::ParseDiagnostics)> {
    let (payload, diag) =
        parse_document_with_llm_polymorphic(client, gemini_api_key, file_path).await?;
    match payload {
        crate::domain::models::ParsedDocumentPayload::DailyMenu(db) => Ok((db, diag)),
        crate::domain::models::ParsedDocumentPayload::Compound { menu: Some(db), .. } => {
            Ok((db, diag))
        }
        _ => {
            anyhow::bail!("Belge günlük tabldot menüsü değil (fiyat panosu veya al götür paketi).")
        }
    }
}

pub use parse_document_with_llm as parse_pdf_with_llm;

#[cfg(test)]
mod tests {
    use super::*;

    /// Gerçek Interactions API zarfları `steps[].content[].text` içinde metin taşır.
    /// Bu test, kaydedilmiş canlı yanıt şeklini (21.09.2026 canlı çalıştırma) taklit eder.
    #[test]
    fn test_extract_text_from_interactions_envelope() {
        let envelope = serde_json::json!({
            "status": "completed",
            "object": "interaction",
            "model": "gemini-flash-lite-latest",
            "steps": [
                { "type": "thought", "signature": "abc123" },
                {
                    "type": "model_output",
                    "content": [
                        {
                            "type": "text",
                            "text": "{\"days\":[{\"date\":\"14.09.2026\",\"meal_type\":\"dinner\",\"items\":[{\"name\":\"Mercimek Çorbası\",\"amount\":\"250 gr\"}]}]}"
                        }
                    ]
                }
            ]
        });

        let text = extract_response_text(&envelope).expect("metin çıkarılabilmeli");
        assert!(text.contains("Mercimek Çorbası"));

        let db = crate::pipeline::l0_router::json_dp::parse_json_str(&text, "test.pdf")
            .expect("parse edilmeli");
        assert_eq!(db.len(), 1, "bir gün ayrıştırılmalı");
    }

    /// Zarf şekli tanınmasa bile derin arama `days` nesnesini bulmalı.
    #[test]
    fn test_deep_search_fallback_finds_days_object() {
        let odd = serde_json::json!({
            "unexpected": { "nested": [ { "days": [ { "date": "2026-09-14", "items": [ { "name": "X" } ] } ] } ] }
        });

        assert!(extract_response_text(&odd).is_none());
        let found = find_menu_json_deep(&odd).expect("days nesnesi bulunmalı");
        assert!(found.contains("\"days\""));
        assert!(crate::pipeline::l0_router::json_dp::parse_json_str(&found, "test.pdf").is_ok());
    }

    /// 5xx/yoğunluk hataları da model/sağlayıcı devrini tetiklemeli.
    #[test]
    fn test_transient_5xx_is_switchable() {
        assert!(is_model_switchable_error(
            "Gemini API Error (502 Bad Gateway): upstream error"
        ));
        assert!(is_model_switchable_error(
            "API Error (504 Deadline Exceeded)"
        ));
        assert!(is_model_switchable_error("model is currently unavailable"));
        assert!(is_model_switchable_error("request timeout"));
        assert!(!is_model_switchable_error(
            "API Error (400 Bad Request): Unknown parameter 'thinking_budget'"
        ));
    }

    /// Zincir yeniden deneme ayarları sınırlı olmalı (env verilmese de).
    #[test]
    fn test_chain_retry_settings_bounds() {
        let passes = chain_passes();
        assert!((1..=5).contains(&passes), "tur sayısı 1..=5 olmalı");
        assert!(chain_retry_delay_ms() <= 30_000);
        assert!(model_switch_delay_ms() <= 30_000);
    }

    /// Kota/yoğunluk hatalarında model değiştirilmeli; içerik/söz dizimi
    /// hatalarında ise aynı model denenmeye devam edilmeli.
    #[test]
    fn test_model_switchable_error_detection() {
        assert!(is_model_switchable_error(
            "API Error (429 Too Many Requests): {\"code\":\"too_many_requests\"}"
        ));
        assert!(is_model_switchable_error(
            "API Error (503 Service Unavailable): high demand"
        ));
        assert!(is_model_switchable_error("resource_exhausted"));
        assert!(!is_model_switchable_error(
            "API Error (400 Bad Request): Unknown parameter 'thinking_budget'"
        ));
        assert!(!is_model_switchable_error(
            "Ayrıştırma 0 gün döndürdü (boş menü)"
        ));
    }

    /// Lite ve türevleri zincirden elenmeli; diğer modeller korunmalı.
    #[test]
    fn test_sanitize_gemini_models_drops_lite() {
        let input = vec![
            "gemini-flash-latest".to_string(),
            "gemini-flash-lite-latest".to_string(),
            "gemini-3.5-flash-lite".to_string(),
            "gemini-2.5-flash".to_string(),
            "gemini-pro-latest".to_string(),
        ];
        let out = sanitize_gemini_models(input);
        assert_eq!(
            out,
            vec![
                "gemini-flash-latest".to_string(),
                "gemini-pro-latest".to_string()
            ]
        );

        assert!(is_forbidden_gemini_model("gemini-flash-lite-latest"));
        assert!(is_forbidden_gemini_model("GEMINI-FLASH-LITE-LATEST"));
        assert!(is_forbidden_gemini_model("gemini-3.5-flash-lite"));
        assert!(is_forbidden_gemini_model("gemini-2.5-flash"));
        assert!(!is_forbidden_gemini_model("gemini-flash-latest"));
    }

    /// Çoklu-tablo talimatı prompt'ta bulunmalı (sessiz veri kaybı regresyon kalkanı).
    ///
    /// Canlıda aynı PDF bazen 31 (kahvaltı + akşam), bazen yalnız akşam 14 gün
    /// olarak çıkarıldı; ikinci tablonun atlanmaması için bu talimat zorunludur.
    #[test]
    fn test_menu_extraction_prompt_requests_multiple_tables() {
        assert!(
            MENU_EXTRACTION_PROMPT.contains("birden fazla öğün tablosu"),
            "prompt çoklu-tablo ifadesini içermeli"
        );
        assert!(
            MENU_EXTRACTION_PROMPT.contains("ilk tablodan sonra durma"),
            "prompt 'ilk tablodan sonra durma' talimatını içermeli"
        );
        assert!(
            MENU_EXTRACTION_PROMPT.contains("öğün türlerini"),
            "prompt her tablonun öğün türüyle etiketlenmesini istemeli"
        );
    }

    #[test]
    fn test_split_top_level_veya_preserves_parentheses() {
        let s = "Kaşarlı Tost (yarım ekmek veya sandviç ekmeği+100 g kaşar) veya Karışık Tost (50 g kaşar+50 g sucuk)";
        let parts = split_top_level_veya(s);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].starts_with("Kaşarlı Tost"));
        assert!(parts[1].starts_with("Karışık Tost"));

        let drinks =
            "1 Paket Süt (200 ml) veya 1 Paket Meyve Suyu (200 ml) veya 1 Paket Ayran (270-330 ml)";
        assert_eq!(split_top_level_veya(drinks).len(), 3);
    }

    #[test]
    fn test_gemini_models_config_loads_gate_and_high_res_chain() {
        let gate = load_gemini_gate_chain();
        assert!(!gate.is_empty(), "gate_models boş olmamalı");
        assert!(gate.iter().all(|e| e.media_resolution == "low"));

        let chain = load_gemini_model_chain();
        assert!(!chain.is_empty(), "models zinciri boş olmamalı");
        assert!(chain.iter().all(|e| e.media_resolution == "high"));
        assert!(chain.iter().all(|e| !is_forbidden_gemini_model(&e.model)));
    }

    /// `.env`'i (repo kökü) yükler; başarısızlık sessizce yok sayılır.
    ///
    /// cargo test cwd'yi paket köküne (`worker/`) ayarladığı için repo kökü
    /// `../.env` olur; her ihtimale karşı bir üst dizin de denenir.
    fn load_probe_env() {
        let _ = dotenvy::dotenv();
        let _ = dotenvy::from_filename("../.env");
        let _ = dotenvy::from_filename("../../.env");
    }

    /// Probe için örnek belge yolunu çözer: `KEPCE_PROBE_PDF` veya bilinen adaylar.
    fn probe_pdf_path() -> Option<std::path::PathBuf> {
        if let Ok(p) = std::env::var("KEPCE_PROBE_PDF") {
            let pb = std::path::PathBuf::from(&p);
            if pb.exists() {
                return Some(pb);
            }
            eprintln!(
                "UYARI: KEPCE_PROBE_PDF bulunamadı, adaylara düşülüyor: {}",
                p
            );
        }
        const CANDIDATES: [&str; 4] = [
            "../data/menuler/admin/bekleyen/Nisan_2026_Kahvaltı.pdf",
            "data/menuler/admin/bekleyen/Nisan_2026_Kahvaltı.pdf",
            "../data/menuler/admin/bekleyen/Nisan_2026_Akşam_Yemeği.pdf",
            "data/menuler/admin/bekleyen/Nisan_2026_Akşam_Yemeği.pdf",
        ];
        CANDIDATES
            .iter()
            .map(std::path::PathBuf::from)
            .find(|p| p.exists())
    }

    /// Canlı LLM probe'u: gerçek bir API çağrısıyla prompt'un çıkarım kalitesini ölçer.
    ///
    /// `#[ignore]` olduğu için CI'da ÇALIŞMAZ (ağ + API anahtarı gerektirir). Yerelde:
    /// ```text
    /// KEPCE_PROBE_PDF="data/menuler/admin/bekleyen/Nisan_2026_Kahvaltı.pdf" \
    ///   cargo test -p worker probe_llm_extraction -- --ignored --nocapture
    /// ```
    /// Anahtar `.env`'den (repo kökü) okunur. `KEPCE_PROBE_MIN_DAYS` ile en az gün
    /// sayısı doğrulanır. Çıktı, gün sayısı + öğün kırılımıdır (sessiz kayıp kontrolü).
    #[tokio::test]
    #[ignore = "Canlı LLM probe: ağ + OPENROUTER_API_KEY/GEMINI_API_KEY gerektirir"]
    async fn probe_llm_extraction() {
        load_probe_env();

        let Some(path) = probe_pdf_path() else {
            eprintln!("PROBE atlandı: örnek belge bulunamadı (KEPCE_PROBE_PDF ile yol verin).");
            return;
        };

        let gemini_key = std::env::var("GEMINI_API_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty());
        if !llm_available(gemini_key.as_deref()) {
            eprintln!("PROBE atlandı: OPENROUTER_API_KEY/GEMINI_API_KEY ayarlı değil.");
            return;
        }

        // Zaman aşımları yapılandırılabilir: büyük taranmış PDF'lerde (ör. ~4.5 MB)
        // model işlemesi dakikalar sürebilir; `KEPCE_PROBE_TIMEOUT_SECS` ile ayarlanır.
        let timeout_secs = std::env::var("KEPCE_PROBE_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(300);
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(timeout_secs))
            .build()
            .expect("reqwest client kurulamadı");
        eprintln!("PROBE: belge={:?} | timeout={}s", path, timeout_secs);

        let (db, _diag) = parse_document_with_llm(&client, gemini_key.as_deref(), &path)
            .await
            .expect("LLM ayrıştırma başarılı olmalı");

        let days = db.len();
        let count = |meal: fn(&crate::domain::models::DailyMenu) -> bool| {
            db.values()
                .filter(|d| meal(&d.normal) || meal(&d.colyak))
                .count()
        };
        let breakfast = count(|m| !m.breakfast.is_empty());
        let lunch = count(|m| !m.lunch.is_empty());
        let dinner = count(|m| !m.dinner.is_empty());

        eprintln!(
            "PROBE SONUCU: dosya={:?} | {} gün | kahvaltı {} | öğle {} | akşam {}",
            path, days, breakfast, lunch, dinner
        );

        assert!(days > 0, "en az bir gün çıkarılmalı");

        if let Some(min) = std::env::var("KEPCE_PROBE_MIN_DAYS")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
        {
            assert!(days >= min, "beklenen en az {} gün, {} bulundu", min, days);
        }
    }

    #[test]
    fn test_polymorphic_pricing_board_json_parsing() {
        let json = r#"{
            "document_type": "official_pricing",
            "city": "istanbul",
            "academic_year": "2026-2027",
            "pricing_board": {
                "items": [
                    {
                        "meal_type": "dinner",
                        "category_name": "1. GRUP YEMEKLER (ÇORBALAR)",
                        "portion_amount": "250 GR",
                        "price": 35.0
                    },
                    {
                        "meal_type": "dinner",
                        "category_name": "2. GRUP YEMEKLER (ANA YEMEKLER)",
                        "portion_amount": "200 GR",
                        "price": 95.0
                    }
                ]
            }
        }"#;

        let (payload, mismatches) =
            parse_and_finalize_polymorphic(json, "Istanbul_Tavan_Fiyat.jpg").unwrap();
        assert!(mismatches.is_empty());
        match payload {
            crate::domain::models::ParsedDocumentPayload::OfficialPricing(data) => {
                assert_eq!(data.city_slug.as_deref(), Some("istanbul"));
                assert_eq!(data.academic_year.as_deref(), Some("2026-2027"));
                assert_eq!(data.items.len(), 2);
                assert_eq!(data.items[0].category_name, "1. GRUP YEMEKLER (ÇORBALAR)");
                assert_eq!(data.items[0].portion_amount.as_deref(), Some("250 GR"));
                assert_eq!(data.items[0].price, sea_orm::prelude::Decimal::from(35));
                assert_eq!(data.items[1].price, sea_orm::prelude::Decimal::from(95));
            }
            _ => panic!("OfficialPricing bekleniyordu, başka tip döndü"),
        }
    }

    #[test]
    fn test_polymorphic_takeaway_json_parsing() {
        let json = r#"{
            "document_type": "takeaway_package",
            "city": "istanbul",
            "academic_year": "2026-2027",
            "takeaway": {
                "packages": [
                    {
                        "package_name": "Sandviç Menü Paketi",
                        "slots": [
                            {
                                "slot_index": 1,
                                "slot_title": "Ana Sandviç",
                                "is_required": true,
                                "items": [
                                    { "dish_name": "Kaşarlı Sandviç", "portion": "1 Adet" },
                                    { "dish_name": "Tavuklu Sandviç", "portion": "1 Adet" }
                                ]
                            },
                            {
                                "slot_index": 2,
                                "slot_title": "İçecek",
                                "is_required": true,
                                "items": [
                                    { "dish_name": "Ayran", "portion": "200 ml" },
                                    { "dish_name": "Meyve Suyu", "portion": "200 ml" }
                                ]
                            }
                        ]
                    }
                ]
            }
        }"#;

        let (payload, _mismatches) =
            parse_and_finalize_polymorphic(json, "Al_Gotur_Menu.jpg").unwrap();
        match payload {
            crate::domain::models::ParsedDocumentPayload::Takeaway(data) => {
                assert_eq!(data.city_slug.as_deref(), Some("istanbul"));
                assert_eq!(data.academic_year.as_deref(), Some("2026-2027"));
                assert_eq!(data.packages.len(), 1);
                let pkg = &data.packages[0];
                assert_eq!(pkg.package_name, "Sandviç Menü Paketi");
                assert_eq!(pkg.slots.len(), 2);
                assert_eq!(pkg.slots[0].items.len(), 2);
                assert_eq!(pkg.slots[0].items[0].dish_name, "Kaşarlı Sandviç");
                assert_eq!(pkg.slots[0].items[0].portion.as_deref(), Some("1 Adet"));
            }
            _ => panic!("Takeaway bekleniyordu, başka tip döndü"),
        }
    }

    #[test]
    fn test_polymorphic_daily_menu_json_parsing() {
        let json = r#"{
            "document_type": "daily_menu",
            "city": "istanbul",
            "meal_type": "dinner",
            "days": [
                {
                    "date": "2026-10-15",
                    "items": [
                        { "name": "Mercimek Çorbası", "calories": "180" },
                        { "name": "Orman Kebabı", "calories": "420" },
                        { "name": "Pirinç Pilavı", "calories": "250" },
                        { "name": "Ayran", "calories": "75" }
                    ]
                }
            ]
        }"#;

        let (payload, _mismatches) =
            parse_and_finalize_polymorphic(json, "Ekim_Menu.xlsx").unwrap();
        match payload {
            crate::domain::models::ParsedDocumentPayload::DailyMenu(db) => {
                assert_eq!(db.len(), 1);
                let day = db.get("2026-10-15").expect("günün menüsü olmalı");
                assert_eq!(day.normal.dinner.len(), 4);
                assert_eq!(
                    day.normal.dinner[0].alternatives[0].name,
                    "Mercimek Çorbası"
                );
                assert_eq!(
                    day.normal.dinner[0].alternatives[0].calories.as_deref(),
                    Some("180")
                );
            }
            _ => panic!("DailyMenu bekleniyordu, başka tip döndü"),
        }
    }

    #[test]
    fn test_clean_csv_markdown_strips_codeblocks() {
        let raw = "```csv\nTarih,Yemek\n01.10.2026,Mercimek Çorbası\n```";
        assert_eq!(
            clean_csv_markdown(raw),
            "Tarih,Yemek\n01.10.2026,Mercimek Çorbası"
        );

        let raw_no_block = "Tarih,Yemek\n01.10.2026,Mercimek Çorbası";
        assert_eq!(clean_csv_markdown(raw_no_block), raw_no_block);

        // Modelin kod bloğu öncesi ve sonrası konuşması
        let chatter_with_fence = "İşte talep ettiğiniz menü CSV tablosu:\n\n```csv\nTarih,Gün,Yemek / Ürün,Gramaj,Enerji\n1.10.2026,Perşembe,Haşlanmış Yumurta,1 adet L boy,77 kcal\n```\n\nBaşka bir sorunuz var mı?";
        assert_eq!(
            clean_csv_markdown(chatter_with_fence),
            "Tarih,Gün,Yemek / Ürün,Gramaj,Enerji\n1.10.2026,Perşembe,Haşlanmış Yumurta,1 adet L boy,77 kcal"
        );

        // Kod bloğu olmadan sohbet satırları ve virgül içeren veda cümlesi
        let chatter_no_fence = "Tablo aşağıda sunulmuştur:\nTarih,Gün,Yemek / Ürün,Gramaj,Enerji\n1.10.2026,Perşembe,Haşlanmış Yumurta,1 adet L boy,77 kcal\n2.10.2026,Cuma,Menemen,150 g,106 kcal\n---DIPNOTLAR---\n*Zeytin çeşitleri mevcuttur.\nUmarım bu tablo işinize yarar, iyi çalışmalar dilerim.";
        assert_eq!(
            clean_csv_markdown(chatter_no_fence),
            "Tarih,Gün,Yemek / Ürün,Gramaj,Enerji\n1.10.2026,Perşembe,Haşlanmış Yumurta,1 adet L boy,77 kcal\n2.10.2026,Cuma,Menemen,150 g,106 kcal\n---DIPNOTLAR---\n*Zeytin çeşitleri mevcuttur."
        );

        // Kod bloğu İÇİNDE gevezelik ve selamlama
        let chatter_inside_fence = "```csv\n// Ekim 2026 Menü Tablosu\nTarih,Gün,Yemek / Ürün,Gramaj,Enerji\n1.10.2026,Perşembe,Haşlanmış Yumurta,1 adet L boy,77 kcal\nNot: Kahvaltı 07:30'da başlar.\nHerhangi bir sorunuz olursa lütfen iletin.\n```";
        assert_eq!(
            clean_csv_markdown(chatter_inside_fence),
            "Tarih,Gün,Yemek / Ürün,Gramaj,Enerji\n1.10.2026,Perşembe,Haşlanmış Yumurta,1 adet L boy,77 kcal\nNot: Kahvaltı 07:30'da başlar."
        );

        // Kapanmamış kod bloğu
        let unclosed_fence = "İşte CSV:\n```csv\nTarih,Gün,Yemek / Ürün,Gramaj,Enerji\n1.10.2026,Perşembe,Haşlanmış Yumurta,1 adet L boy,77 kcal\n2.10.2026,Cuma,Menemen,150 g,106 kcal";
        assert_eq!(
            clean_csv_markdown(unclosed_fence),
            "Tarih,Gün,Yemek / Ürün,Gramaj,Enerji\n1.10.2026,Perşembe,Haşlanmış Yumurta,1 adet L boy,77 kcal\n2.10.2026,Cuma,Menemen,150 g,106 kcal"
        );
    }

    #[test]
    fn test_validate_table_grid_accepts_valid_calendar() {
        let valid_csv = "Tarih,Öğün,Çorba,Ana Yemek\n01.10.2026,Akşam Yemeği,Mercimek Çorbası,Orman Kebabı\n02.10.2026,Akşam Yemeği,Ezogelin,Tavuk Sote";
        assert!(validate_table_grid(valid_csv).is_ok());

        let days_csv = "Pazartesi,Salı,Çarşamba\nEzogelin,Mercimek,Tarhana";
        assert!(validate_table_grid(days_csv).is_ok());
    }

    #[test]
    fn test_validate_table_grid_rejects_empty_or_non_table() {
        assert!(validate_table_grid("").is_err());
        assert!(validate_table_grid("tek satır").is_err());
        assert!(
            validate_table_grid("Lorem ipsum dolor sit amet\nconsectetur adipiscing elit").is_err()
        );
    }

    #[test]
    fn test_build_csv_to_menu_prompt_contains_csv() {
        let csv = "01.10.2026,Mercimek Çorbası";
        let prompt = build_csv_to_menu_prompt(csv);
        assert!(prompt.contains(csv));
        assert!(prompt.contains("ISO formatında"));
    }

    #[test]
    fn test_validate_tagged_grid_accepts_blocks_and_keywords() {
        let grid_with_tag =
            "[BELGE_TURU: AKŞAM]\n[TABLO]\nTarih,Yemek\n17.09.2026,Mercimek Çorbası";
        assert!(validate_tagged_grid(grid_with_tag).is_ok());

        let grid_takeaway = "[BELGE_TURU: AL_GÖTÜR]\n[PAKETLER]\nAl Götür Menü 1\n- Sandviç";
        assert!(validate_tagged_grid(grid_takeaway).is_ok());

        let grid_no_tag_but_valid =
            "Tarih,Öğün,Yemek,Gramaj\n01.10.2026,Akşam Yemeği,Etli Kuru Fasulye,250 g";
        assert!(validate_tagged_grid(grid_no_tag_but_valid).is_ok());
    }

    #[test]
    fn test_validate_tagged_grid_rejects_empty_or_chatter() {
        assert!(validate_tagged_grid("").is_err());
        assert!(validate_tagged_grid("kısa").is_err());
        assert!(
            validate_tagged_grid("Merhaba ben bir yapay zekayım.\nSize nasıl yardımcı olabilirim?")
                .is_err()
        );
    }

    #[test]
    fn test_clean_tagged_grid_strips_fences() {
        let text_with_fence = "```text\n[BELGE_TURU: AKŞAM]\n[TABLO]\n17.09.2026,Tavuk Sote\n```";
        assert_eq!(
            clean_tagged_grid(text_with_fence),
            "[BELGE_TURU: AKŞAM]\n[TABLO]\n17.09.2026,Tavuk Sote"
        );
    }

    #[test]
    fn test_merge_page_payloads_merges_breakfast_and_dinner_same_day() {
        use crate::domain::models::{
            DailyMenu, DayData, MenuComponent, MenuItem, ParsedDocumentPayload,
        };
        use crate::pipeline::ParseDiagnostics;
        use std::collections::HashMap;

        let mut menu1 = HashMap::new();
        menu1.insert(
            "2026-09-17".to_string(),
            DayData {
                normal: DailyMenu {
                    dinner: vec![MenuItem {
                        takeaway_id: None,
                        alternatives: vec![MenuComponent::from("Orman Kebabı")],
                    }],
                    dinner_kcal: Some("1178 kcal".to_string()),
                    ..Default::default()
                },
                ..Default::default()
            },
        );

        let mut menu2 = HashMap::new();
        menu2.insert(
            "2026-09-17".to_string(),
            DayData {
                normal: DailyMenu {
                    breakfast: vec![MenuItem {
                        takeaway_id: None,
                        alternatives: vec![MenuComponent::from("Haşlanmış Yumurta")],
                    }],
                    breakfast_kcal: Some("450 kcal".to_string()),
                    ..Default::default()
                },
                ..Default::default()
            },
        );

        let pages = vec![
            (
                ParsedDocumentPayload::DailyMenu(menu1),
                ParseDiagnostics::default(),
            ),
            (
                ParsedDocumentPayload::DailyMenu(menu2),
                ParseDiagnostics::default(),
            ),
        ];

        let (merged, _diag) = merge_page_payloads(pages).expect("birleştirme başarılı olmalı");
        match merged {
            ParsedDocumentPayload::DailyMenu(db) => {
                assert_eq!(db.len(), 1);
                let day = db.get("2026-09-17").expect("gün mevcut olmalı");
                assert_eq!(day.normal.dinner.len(), 1);
                assert_eq!(day.normal.dinner[0].alternatives[0].name, "Orman Kebabı");
                assert_eq!(day.normal.dinner_kcal.as_deref(), Some("1178 kcal"));

                assert_eq!(day.normal.breakfast.len(), 1);
                assert_eq!(
                    day.normal.breakfast[0].alternatives[0].name,
                    "Haşlanmış Yumurta"
                );
                assert_eq!(day.normal.breakfast_kcal.as_deref(), Some("450 kcal"));
            }
            _ => panic!("DailyMenu bekleniyordu"),
        }
    }

    #[test]
    fn test_merge_page_payloads_merges_daily_and_takeaway_into_compound() {
        use crate::domain::models::{
            DailyMenu, DayData, MenuComponent, MenuItem, ParsedDocumentPayload, TakeawayData,
            TakeawayPackageData,
        };
        use crate::pipeline::ParseDiagnostics;
        use std::collections::HashMap;

        let mut menu = HashMap::new();
        menu.insert(
            "2026-09-18".to_string(),
            DayData {
                normal: DailyMenu {
                    dinner: vec![MenuItem {
                        takeaway_id: None,
                        alternatives: vec![MenuComponent::from("Kuru Fasulye")],
                    }],
                    ..Default::default()
                },
                ..Default::default()
            },
        );

        let takeaway = TakeawayData {
            city_slug: Some("bursa".to_string()),
            packages: vec![TakeawayPackageData {
                package_name: "Al Götür Menü 1".to_string(),
                slots: vec![],
            }],
            ..Default::default()
        };

        let pages = vec![
            (
                ParsedDocumentPayload::DailyMenu(menu),
                ParseDiagnostics::default(),
            ),
            (
                ParsedDocumentPayload::Takeaway(takeaway),
                ParseDiagnostics::default(),
            ),
        ];

        let (merged, _diag) = merge_page_payloads(pages).expect("birleştirme başarılı olmalı");
        match merged {
            ParsedDocumentPayload::Compound { menu, takeaway, .. } => {
                assert!(menu.is_some());
                assert_eq!(menu.unwrap().len(), 1);
                assert!(takeaway.is_some());
                assert_eq!(takeaway.unwrap().packages.len(), 1);
            }
            _ => panic!("Compound bekleniyordu"),
        }
    }

    #[test]
    fn test_merge_page_payloads_applies_takeaway_daily_schedule_to_breakfast() {
        use crate::domain::models::{
            DailyMenu, DayData, MenuComponent, MenuItem, ParsedDocumentPayload,
            TakeawayDailySchedule, TakeawayData, TakeawayPackageData,
        };
        use crate::pipeline::ParseDiagnostics;

        let mut menu = MenuDatabase::new();
        menu.insert(
            "2026-09-17".to_string(),
            DayData {
                normal: DailyMenu {
                    breakfast: vec![MenuItem {
                        takeaway_id: None,
                        alternatives: vec![MenuComponent {
                            name: "Haşlanmış Yumurta".to_string(),
                            amount: Some("1 adet".to_string()),
                            calories: None,
                            category: None,
                        }],
                    }],
                    ..Default::default()
                },
                ..Default::default()
            },
        );

        let takeaway = TakeawayData {
            city_slug: Some("bursa".to_string()),
            packages: vec![TakeawayPackageData {
                package_name: "AL GÖTÜR MENÜ 1".to_string(),
                slots: vec![],
            }],
            daily_schedule: vec![TakeawayDailySchedule {
                date: "2026-09-17".to_string(),
                date_raw: Some("17.09.2026".to_string()),
                packages: vec![
                    "AL GÖTÜR MENÜ 1".to_string(),
                    "AL GÖTÜR MENÜ 2".to_string(),
                    "AL GÖTÜR MENÜ 3".to_string(),
                ],
                note: None,
            }],
            ..Default::default()
        };

        let pages = vec![
            (
                ParsedDocumentPayload::DailyMenu(menu),
                ParseDiagnostics::default(),
            ),
            (
                ParsedDocumentPayload::Takeaway(takeaway),
                ParseDiagnostics::default(),
            ),
        ];

        let (merged, _diag) = merge_page_payloads(pages).expect("birleştirme başarılı olmalı");
        match merged {
            ParsedDocumentPayload::Compound { menu, .. } => {
                let day = menu.unwrap().remove("2026-09-17").unwrap();
                let tw_ids: Vec<&str> = day
                    .normal
                    .breakfast
                    .iter()
                    .filter_map(|i| i.takeaway_id.as_deref())
                    .collect();
                assert_eq!(
                    tw_ids,
                    vec!["AL GÖTÜR MENÜ 1, AL GÖTÜR MENÜ 2, AL GÖTÜR MENÜ 3"]
                );
            }
            _ => panic!("Compound bekleniyordu"),
        }
    }
}
