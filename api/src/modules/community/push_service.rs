//! Web Push (RFC 8291 / RFC 8292) bildirim motoru ve VAPID dağıtım servisi.

use anyhow::Result;
use base64::Engine;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, ModelTrait, QueryFilter};
use serde::{Deserialize, Serialize};
use shared::entities::{prelude::*, push_subscriptions};
use std::env;
use std::str::FromStr;
use std::sync::OnceLock;
use uuid::Uuid;
use web_push_native::{
    Auth, WebPushBuilder, jwt_simple::algorithms::ES256KeyPair, p256::PublicKey,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushPayload {
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

pub struct PushService;

impl PushService {
    pub fn get_vapid_public_key() -> String {
        if let Ok(pk) = env::var("VAPID_PUBLIC_KEY") {
            return pk;
        }
        let kp = Self::get_key_pair();
        let pk = kp.public_key();
        if let Ok(der) = pk.to_der()
            && der.len() >= 65
        {
            let uncompressed = &der[der.len() - 65..];
            return base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(uncompressed);
        }
        String::new()
    }

    pub fn get_vapid_subject() -> String {
        env::var("VAPID_SUBJECT").unwrap_or_else(|_| "mailto:iletisim@kepce.org".to_string())
    }

    fn get_key_pair() -> &'static ES256KeyPair {
        static KEYPAIR: OnceLock<ES256KeyPair> = OnceLock::new();
        KEYPAIR.get_or_init(|| {
            if let Ok(pem) = env::var("VAPID_PRIVATE_KEY") {
                let normalized = pem.replace("\\n", "\n");
                match ES256KeyPair::from_pem(&normalized) {
                    Ok(kp) => return kp,
                    Err(e) => {
                        tracing::error!("VAPID_PRIVATE_KEY ayrıştırılamadı ({:?}), geçici anahtar çifti üretiliyor.", e);
                    }
                }
            } else {
                tracing::warn!("VAPID_PRIVATE_KEY ortam değişkeni bulunamadı, geçici anahtar çifti üretiliyor.");
            }
            ES256KeyPair::generate()
        })
    }

    /// Tek bir aboneliğe Web Push bildirimi gönderir.
    pub async fn send_to_subscription(
        db: &DatabaseConnection,
        sub: &push_subscriptions::Model,
        payload: &PushPayload,
    ) -> Result<bool> {
        let endpoint_uri = http::Uri::from_str(&sub.endpoint)?;

        let p256dh_raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(&sub.p256dh)
            .or_else(|_| base64::engine::general_purpose::STANDARD.decode(&sub.p256dh))?;

        let auth_raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(&sub.auth)
            .or_else(|_| base64::engine::general_purpose::STANDARD.decode(&sub.auth))?;

        let ua_public = PublicKey::from_sec1_bytes(&p256dh_raw)
            .map_err(|e| anyhow::anyhow!("Geçersiz p256dh public key: {:?}", e))?;

        let ua_auth = Auth::clone_from_slice(&auth_raw);

        let key_pair = Self::get_key_pair();
        let subject = Self::get_vapid_subject();

        let builder =
            WebPushBuilder::new(endpoint_uri, ua_public, ua_auth).with_vapid(key_pair, &subject);

        let payload_bytes = serde_json::to_vec(payload)?;
        let request: http::Request<Vec<u8>> = builder.build(payload_bytes)?;

        let (parts, body) = request.into_parts();
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()?;

        let mut req_builder = client.request(parts.method, parts.uri.to_string());
        for (k, v) in parts.headers.iter() {
            req_builder = req_builder.header(k, v);
        }
        let req = req_builder.body(body).build()?;

        match client.execute(req).await {
            Ok(res) if res.status().is_success() => {
                tracing::debug!("Push bildirimi başarıyla iletildi: {}", sub.endpoint);
                Ok(true)
            }
            Ok(res) if res.status().as_u16() == 410 || res.status().as_u16() == 404 => {
                tracing::info!(
                    "Abonelik süresi dolmuş veya geçersiz (HTTP {}), siliniyor: {}",
                    res.status(),
                    sub.endpoint
                );
                let _ = sub.clone().delete(db).await;
                Ok(false)
            }
            Ok(res) if res.status().as_u16() == 401 || res.status().as_u16() == 400 => {
                let status = res.status();
                let body = res.text().await.unwrap_or_default();
                tracing::warn!(
                    "Push gateway anahtar uyuşmazlığı veya yetkisiz istek (HTTP {}): {} - {}",
                    status,
                    sub.endpoint,
                    body
                );
                let _ = sub.clone().delete(db).await;
                Ok(false)
            }
            Ok(res) => {
                let status = res.status();
                let body = res.text().await.unwrap_or_default();
                tracing::warn!(
                    "Push gateway beklenmeyen durum döndürdü (HTTP {}): {} - {}",
                    status,
                    sub.endpoint,
                    body
                );
                Ok(false)
            }
            Err(e) => {
                tracing::warn!("Push iletim hatası ({}): {:?}", sub.endpoint, e);
                Ok(false)
            }
        }
    }

    /// Bir kullanıcıya ait tüm aktif cihazlara bildirim gönderir.
    pub async fn send_to_user(
        db: &DatabaseConnection,
        user_id: Uuid,
        payload: &PushPayload,
    ) -> Result<usize> {
        let subs = PushSubscriptions::find()
            .filter(push_subscriptions::Column::UserId.eq(user_id))
            .all(db)
            .await?;

        let mut sent_count = 0;
        for sub in subs {
            if Self::send_to_subscription(db, &sub, payload)
                .await
                .unwrap_or(false)
            {
                sent_count += 1;
            }
        }

        Ok(sent_count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use web_push_native::jwt_simple::algorithms::ES256KeyPair;

    #[test]
    fn test_vapid_keys() {
        // 1. Dinamik olarak üretilen anahtar çiftinden DER ve uncompressed base64url türetim doğrulaması
        let kp = ES256KeyPair::generate();
        let pk = kp.public_key();
        let der = pk.to_der().expect("Failed to get DER");
        assert!(
            der.len() >= 65,
            "DER encoding must contain at least 65 bytes for uncompressed point"
        );
        let uncompressed = &der[der.len() - 65..];
        assert_eq!(
            uncompressed[0], 0x04,
            "Uncompressed EC point must start with 0x04"
        );
        let derived_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(uncompressed);
        assert_eq!(
            derived_b64.len(),
            87,
            "Base64URL encoded 65 bytes should be 87 chars without padding"
        );

        // 2. Ortamda VAPID_PRIVATE_KEY tanımlıysa, public key eşleşmesini doğrula
        if let Ok(pem) = std::env::var("VAPID_PRIVATE_KEY") {
            let normalized = pem.replace("\\n", "\n");
            if let Ok(env_kp) = ES256KeyPair::from_pem(&normalized) {
                let env_pk = env_kp.public_key();
                let env_der = env_pk.to_der().expect("Failed to get DER from env key");
                let env_uncompressed = &env_der[env_der.len() - 65..];
                let env_derived_b64 =
                    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(env_uncompressed);

                if let Ok(expected_pub) = std::env::var("VAPID_PUBLIC_KEY") {
                    assert_eq!(
                        env_derived_b64, expected_pub,
                        "VAPID_PRIVATE_KEY ve VAPID_PUBLIC_KEY eşleşmeli"
                    );
                }
            }
        }
    }
}
