//! Yerel Llama.cpp Server (llama-server) HTTP istemci arayüzü.
//!
//! Gemini Interactions API yerine yerel donanımda (CPU/Vulkan/ROCm) çalışan
//! `llama-server` üzerinden OpenAI uyumlu `/v1/chat/completions` uç noktasını çağırır.
//! Görseller Base64 veri URI'si (`data:image/...;base64,...`) olarak iletilir.

use anyhow::{Context, Result};
use reqwest::Client;
use serde_json::json;

use super::LlmRequest;

/// `llama-server` temel adresini çözer (varsayılan: http://127.0.0.1:8081).
pub fn llama_server_url() -> String {
    std::env::var("LLAMA_SERVER_URL")
        .or_else(|_| std::env::var("LLAMA_API_BASE"))
        .unwrap_or_else(|_| "http://127.0.0.1:8081".to_string())
}

/// `llama-server` model adını çözer (varsayılan: default).
pub fn llama_model_name() -> String {
    std::env::var("LLAMA_MODEL").unwrap_or_else(|_| "default".to_string())
}

/// `llama-server` azami çıktı token sayısını çözer.
pub fn llama_max_tokens() -> u64 {
    std::env::var("LLAMA_MAX_TOKENS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(8192)
}

/// Sunucunun ayakta olup olmadığını hızlı bir GET isteğiyle denetler.
pub async fn is_llama_server_available(client: &Client) -> bool {
    let base_url = llama_server_url();
    let health_url = format!("{}/health", base_url.trim_end_matches('/'));

    match client
        .get(&health_url)
        .timeout(std::time::Duration::from_secs(2))
        .send()
        .await
    {
        Ok(res) => res.status().is_success(),
        Err(_) => {
            // /health yoksa /v1/models uç noktasını dene
            let models_url = format!("{}/v1/models", base_url.trim_end_matches('/'));
            client
                .get(&models_url)
                .timeout(std::time::Duration::from_secs(2))
                .send()
                .await
                .map(|r| r.status().is_success())
                .unwrap_or(false)
        }
    }
}

/// `llama-server` üzerinden tek bir çıkarım isteği yürütür.
pub async fn call_llama_server(client: &Client, req: &LlmRequest<'_>) -> Result<String> {
    let base_url = llama_server_url();
    let url = format!("{}/v1/chat/completions", base_url.trim_end_matches('/'));

    let mut content = Vec::new();
    if !req.base64_data.is_empty() {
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

    let model = llama_model_name();
    let max_tokens = llama_max_tokens();
    let reasoning_effort =
        std::env::var("LLAMA_REASONING_EFFORT").unwrap_or_else(|_| "none".to_string());

    let mut payload = json!({
        "model": model,
        "messages": [{
            "role": "user",
            "content": content
        }],
        "temperature": 0.0,
        "max_tokens": max_tokens,
        "reasoning_effort": reasoning_effort,
    });

    if let Some(schema) = req.schema {
        payload["response_format"] = json!({
            "type": "json_object",
            "schema": schema
        });
    }

    let response = client
        .post(&url)
        .json(&payload)
        .send()
        .await
        .context(format!("llama-server bağlantı hatası ({})", url))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .context("llama-server yanıt gövdesi okunamadı")?;

    if !status.is_success() {
        anyhow::bail!("llama-server hatası ({}): {}", status, body);
    }

    let json_val: serde_json::Value =
        serde_json::from_str(&body).context("llama-server yanıtı geçerli JSON formatında değil")?;

    let message = &json_val["choices"][0]["message"];
    let content = message["content"].as_str().unwrap_or("").trim();
    let text = if !content.is_empty() {
        content.to_string()
    } else if let Some(reasoning) = message["reasoning_content"]
        .as_str()
        .filter(|r| !r.trim().is_empty())
    {
        reasoning.trim().to_string()
    } else {
        anyhow::bail!("llama-server hem content hem de reasoning_content boş döndürdü");
    };

    Ok(text)
}
