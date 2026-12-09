//! İletişim yanıtları için Resend ve Amazon SES SMTP yedekli e-posta gönderici.

use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use reqwest::Client;
use serde::Serialize;
use std::sync::LazyLock;

static SHARED_HTTP_CLIENT: LazyLock<Client> = LazyLock::new(Client::new);

#[derive(Debug)]
pub enum EmailError {
    ReqwestError(reqwest::Error),
    ApiError(String),
}

#[derive(Serialize)]
struct ResendRequest {
    from: String,
    to: Vec<String>,
    subject: String,
    html: String,
}

#[derive(Clone, Debug)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

#[derive(Clone)]
pub struct EmailService {
    api_key: String,
    smtp_config: Option<SmtpConfig>,
}

impl EmailService {
    pub fn from_config(config: &crate::core::config::Config) -> Self {
        let smtp_config = match (
            &config.smtp_host,
            &config.smtp_username,
            &config.smtp_password,
        ) {
            (Some(host), Some(user), Some(pass)) => Some(SmtpConfig {
                host: host.clone(),
                port: config.smtp_port,
                username: user.clone(),
                password: pass.clone(),
            }),
            _ => None,
        };

        Self {
            api_key: config.resend_api_key.clone(),
            smtp_config,
        }
    }

    async fn send_via_resend(&self, to: &str, subject: &str, html: &str) -> Result<(), EmailError> {
        let req = ResendRequest {
            from: "Kepçe <noreply@kepce.org>".to_string(),
            to: vec![to.to_string()],
            subject: subject.to_string(),
            html: html.to_string(),
        };

        let res = SHARED_HTTP_CLIENT
            .post("https://api.resend.com/emails")
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&req)
            .send()
            .await
            .map_err(EmailError::ReqwestError)?;

        if !res.status().is_success() {
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            tracing::warn!("Resend API Hatası: {} - {}", status, body);
            return Err(EmailError::ApiError(format!(
                "Resend API Hatası {status}: {body}"
            )));
        }

        Ok(())
    }

    async fn send_via_smtp(
        &self,
        smtp: &SmtpConfig,
        to: &str,
        subject: &str,
        html: String,
    ) -> Result<(), EmailError> {
        let email = Message::builder()
            .from(
                "Kepçe <noreply@kepce.org>"
                    .parse()
                    .map_err(|e| EmailError::ApiError(format!("Geçersiz From adresi: {e}")))?,
            )
            .to(to
                .parse()
                .map_err(|e| EmailError::ApiError(format!("Geçersiz To adresi: {e}")))?)
            .subject(subject)
            .header(ContentType::TEXT_HTML)
            .body(html)
            .map_err(|e| EmailError::ApiError(format!("Mesaj oluşturma hatası: {e}")))?;

        let creds = Credentials::new(smtp.username.clone(), smtp.password.clone());
        let transport = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&smtp.host)
            .map_err(|e| EmailError::ApiError(format!("SMTP relay başlatma hatası: {e}")))?
            .port(smtp.port)
            .credentials(creds)
            .build();

        transport.send(email).await.map_err(|e| {
            tracing::error!("Amazon SES SMTP Gönderim Hatası: {:?}", e);
            EmailError::ApiError(format!("SES SMTP hatası: {e}"))
        })?;

        tracing::info!("E-posta SES SMTP üzerinden başarıyla gönderildi: {}", to);
        Ok(())
    }

    pub async fn send_email(
        &self,
        to: &str,
        subject: &str,
        html: String,
    ) -> Result<(), EmailError> {
        if (self.api_key.is_empty() || self.api_key == "mock_key") && self.smtp_config.is_none() {
            tracing::info!("Mock Email sent to {}: Subject: {}", to, subject);
            return Ok(());
        }

        if !self.api_key.is_empty() && self.api_key != "mock_key" {
            match self.send_via_resend(to, subject, &html).await {
                Ok(_) => return Ok(()),
                Err(e) => {
                    tracing::warn!(
                        "Resend gönderimi başarısız ({:?}). SES SMTP fallback deneniyor...",
                        e
                    );
                    if self.smtp_config.is_none() {
                        return Err(e);
                    }
                }
            }
        }

        if let Some(smtp) = &self.smtp_config {
            tracing::info!("Amazon SES SMTP fallback devreye girdi: {}", to);
            return self.send_via_smtp(smtp, to, subject, html).await;
        }

        Ok(())
    }
}
