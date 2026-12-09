//! Menüler için yapay zeka tabanlı yorum ve duygu üretim servisi.
//!
//! Moderasyon paneli üzerinden tetiklenerek boş günlere içerik sağlar.
//! Yapılandırma ortam değişkeni yoksa servis pasif kalır.

use reqwest::Client;
use serde_json::json;

#[derive(Debug)]
pub enum BotError {
    NetworkError(String),
    ApiError(String),
}

pub struct BotService;

impl BotService {
    /// Gemini yapılandırılmış-çıktı şeması: gün bazlı yorum dizisi.
    /// `export-monthly` uç noktası ve otomatik üretimde kullanılır.
    pub const BOT_OUTPUT_SCHEMA: &'static str = r#"{
      "type": "object",
      "properties": {
        "yorum_listesi": {
          "type": "array",
          "description": "Günlük yemek yorumlarının listesi",
          "items": {
            "type": "object",
            "properties": {
              "tarih": {
                "type": "string",
                "description": "Yemek günü, ISO 8601 formatında: YYYY-MM-DD (örn. 2026-04-01)"
              },
              "yorum": {
                "type": "string",
                "description": "O güne ait Kepçe Bot yorumu."
              }
            },
            "required": ["tarih", "yorum"]
          }
        }
      },
      "required": ["yorum_listesi"]
    }"#;

    /// Moderasyon panelinden tetiklendiğinde Gemini API üzerinden yorum üretir.
    /// `directive` = sistem talimatı (persona + kurallar + çıktı formatı), dosyadan gelir.
    /// `context` = günlük menü verisi gibi dinamik içerik (kullanıcı mesajı).
    pub async fn generate_ai_comment(
        client: &Client,
        api_key: &str,
        model: &str,
        directive: &str,
        context: &str,
    ) -> Result<String, BotError> {
        // SA-6: API key URL query'sinde değil, header'da taşınır (log sızıntısı önlemi).
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            model
        );

        // Sistem direktifi ayrı bir systemInstruction olarak verilir; günlük menü
        // verisi ise kullanıcı mesajı (context) olarak gönderilir.
        let payload = json!({
            "systemInstruction": {
                "parts": [{ "text": directive }]
            },
            "contents": [{
                "parts": [{ "text": context }]
            }]
        });

        let response = client
            .post(&url)
            .header("x-goog-api-key", api_key)
            .json(&payload)
            .send()
            .await
            .map_err(|e| BotError::NetworkError(e.to_string()))?;

        if !response.status().is_success() {
            let error_text = response.text().await.unwrap_or_default();
            return Err(BotError::ApiError(format!(
                "Gemini API Error: {}",
                error_text
            )));
        }

        let result_json: serde_json::Value = response
            .json()
            .await
            .map_err(|e| BotError::NetworkError(e.to_string()))?;

        if let Some(generated_text) =
            result_json["candidates"][0]["content"]["parts"][0]["text"].as_str()
        {
            Ok(generated_text.trim().to_string())
        } else {
            // Hata yutmamak için logluyoruz
            tracing::error!(
                "Gemini JSON parsing failed. Raw response: {}",
                result_json.to_string()
            );
            Err(BotError::ApiError("Beklenmeyen JSON formatı".into()))
        }
    }
}
