//! IP, cihaz ve kullanıcı bazlı bellek içi rate limiter katmanı.
//!
//! DoS ve kaba kuvvet saldırılarına karşı istekleri kategorilerine göre
//! sınırlandırır; açık uç noktalar için bot kimliği ve tarayıcı ayrımı yapar.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use uuid::Uuid;

use axum::{
    body::Body,
    extract::{ConnectInfo, State},
    http::{Extensions, HeaderMap, Method, Request, StatusCode},
    middleware::Next,
    response::Response,
};
use jsonwebtoken::{DecodingKey, Validation, decode};

use crate::core::config::AppState;
use crate::core::extractors::auth::{Claims, extract_bearer_or_cookie_token};
use crate::modules::identity::dto::UserRole;

#[derive(Hash, Eq, PartialEq, Clone, Copy, Debug)]
pub enum RateLimitCategory {
    Login,
    Register,
    ForgotPassword,
    Ingestion,
    Vote,
    Comment,
    PublicApi,
    AnonymousBot,
    SpikeArrest,
    General,
}

impl RateLimitCategory {
    pub fn rules(&self) -> (usize, Duration) {
        match self {
            Self::Login => (5, Duration::from_secs(60)),
            Self::Register => (3, Duration::from_secs(60)),
            Self::ForgotPassword => (3, Duration::from_secs(3600)),
            Self::Ingestion => (10, Duration::from_secs(3600)),
            Self::Vote => (10, Duration::from_secs(60)),
            Self::Comment => (5, Duration::from_secs(60)),
            Self::PublicApi => (30, Duration::from_secs(3600)),
            Self::AnonymousBot => (6, Duration::from_secs(3600)),
            Self::SpikeArrest => (10, Duration::from_secs(1)),
            Self::General => (240, Duration::from_secs(60)),
        }
    }
}

#[derive(Hash, Eq, PartialEq, Clone, Debug)]
pub enum RateLimitKey {
    User(Uuid),
    IpClient(IpAddr, String),
    Ip(IpAddr),
}

pub struct RateLimiter {
    requests: Mutex<HashMap<(RateLimitKey, RateLimitCategory), (f64, Instant)>>,
    check_count: AtomicUsize,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            requests: Mutex::new(HashMap::new()),
            check_count: AtomicUsize::new(0),
        }
    }

    pub fn check(&self, key: RateLimitKey, category: RateLimitCategory) -> Result<(), Duration> {
        let now = Instant::now();
        let (max_requests, duration) = category.rules();

        let mut map = self.requests.lock().unwrap();

        let count = self.check_count.fetch_add(1, Ordering::Relaxed);
        if count.is_multiple_of(5000) {
            map.retain(|(_, cat), (_, last_update)| {
                let (_, d) = cat.rules();
                now.duration_since(*last_update) < d
            });
        }

        let rate = max_requests as f64 / duration.as_secs_f64();
        let entry = map
            .entry((key, category))
            .or_insert_with(|| (max_requests as f64, now));

        let (tokens, last_update) = entry;
        let elapsed = now.duration_since(*last_update).as_secs_f64();
        *tokens = (*tokens + elapsed * rate).min(max_requests as f64);
        *last_update = now;

        if *tokens < 1.0 {
            let wait_secs = (1.0 - *tokens) / rate;
            return Err(Duration::from_secs_f64(wait_secs.max(0.1)));
        }

        *tokens -= 1.0;
        Ok(())
    }
}

/// Doğrudan bağlanan peer yalnızca loopback veya RFC1918 özel ağ içindeyse
/// reverse proxy başlıklarına güvenir; aksi halde IP spoofing engellenir.
pub fn is_trusted_proxy(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback(),
    }
}

pub fn get_client_ip(headers: &HeaderMap, extensions: &Extensions) -> Option<IpAddr> {
    let peer_ip = extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip());
    let trust_forwarded = peer_ip.map(|ip| is_trusted_proxy(&ip)).unwrap_or(false);

    if trust_forwarded {
        if let Some(cf_ip) = headers.get("cf-connecting-ip")
            && let Ok(cf_ip_str) = cf_ip.to_str()
            && let Ok(ip) = cf_ip_str.trim().parse::<IpAddr>()
        {
            return Some(ip);
        }

        if let Some(xri) = headers.get("x-real-ip")
            && let Ok(xri_str) = xri.to_str()
            && let Ok(ip) = xri_str.trim().parse::<IpAddr>()
        {
            return Some(ip);
        }

        if let Some(xff) = headers.get("x-forwarded-for")
            && let Ok(xff_str) = xff.to_str()
            && let Some(last_ip) = xff_str.split(',').next_back()
            && let Ok(ip) = last_ip.trim().parse::<IpAddr>()
        {
            return Some(ip);
        }
    }

    peer_ip
}

fn is_internal_ssr_request(headers: &HeaderMap, extensions: &Extensions) -> bool {
    let has_ssr_header = headers
        .get("x-kepce-internal-ssr")
        .and_then(|v| v.to_str().ok())
        == Some("1");
    if !has_ssr_header
        || headers.contains_key("cf-connecting-ip")
        || headers.contains_key("x-forwarded-for")
    {
        return false;
    }

    extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| is_trusted_proxy(&addr.ip()))
        .unwrap_or(false)
}

fn is_public_read_path(path: &str) -> bool {
    path.starts_with("/api/v1/menus")
        || path.starts_with("/api/v1/comments")
        || path.starts_with("/api/v1/public/")
        || path.starts_with("/api/v1/cities")
        || path.starts_with("/api/v1/statistics")
        || path.starts_with("/api/v1/system/")
}

fn extract_host(url_str: &str) -> Option<&str> {
    let without_scheme = url_str.split_once("://").map(|(_, rest)| rest)?;
    let authority = without_scheme.split('/').next()?;
    let host = authority.split(':').next()?;
    if host.is_empty() { None } else { Some(host) }
}

fn is_allowed_browser_origin(headers: &HeaderMap) -> bool {
    if headers
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("same-origin"))
    {
        return true;
    }

    for header_name in [axum::http::header::ORIGIN, axum::http::header::REFERER] {
        if let Some(val) = headers.get(header_name).and_then(|v| v.to_str().ok())
            && let Some(host) = extract_host(val)
            && (host.eq_ignore_ascii_case("kepce.org")
                || host.eq_ignore_ascii_case("localhost")
                || host == "127.0.0.1")
        {
            return true;
        }
    }

    false
}

fn is_identifiable_bot(headers: &HeaderMap) -> bool {
    let Some(ua) = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let lower = ua.to_lowercase();
    lower.contains("http://")
        || lower.contains("https://")
        || lower.contains('@')
        || lower.contains("bigovamenubot")
        || lower.contains("ogrencinerdeyer-kyk-sync")
}

#[allow(clippy::result_large_err)]
pub async fn rate_limit_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, Response> {
    let method = req.method().clone();
    let path = req.uri().path();

    if path.starts_with("/api/v1/internal") || !path.starts_with("/api/v1/") {
        return Ok(next.run(req).await);
    }

    let headers = req.headers();
    let extensions = req.extensions();

    if is_internal_ssr_request(headers, extensions) {
        return Ok(next.run(req).await);
    }

    let mut jwt_user_id = None;
    if let Some(token) = extract_bearer_or_cookie_token(headers) {
        let mut validation = Validation::default();
        validation.set_issuer(&["kepce"]);
        validation.set_audience(&["kepce-web"]);
        if let Ok(token_data) = decode::<Claims>(
            token,
            &DecodingKey::from_secret(state.config.jwt_secret.as_bytes()),
            &validation,
        ) {
            if matches!(token_data.claims.role, UserRole::Admin) {
                return Ok(next.run(req).await);
            }
            jwt_user_id = Some(token_data.claims.sub);
        }
    }

    let category = if path.ends_with("/vote") {
        RateLimitCategory::Vote
    } else if path.starts_with("/api/v1/comments")
        && (method == Method::POST || method == Method::PUT)
    {
        RateLimitCategory::Comment
    } else if path.starts_with("/api/v1/auth/login") {
        RateLimitCategory::Login
    } else if path.starts_with("/api/v1/auth/register") {
        RateLimitCategory::Register
    } else if path.starts_with("/api/v1/auth/password-reset")
        || path.starts_with("/api/v1/auth/confirm-recovery")
        || path.starts_with("/api/v1/auth/regenerate-recovery")
    {
        RateLimitCategory::ForgotPassword
    } else if path.starts_with("/api/v1/ingestion") {
        RateLimitCategory::Ingestion
    } else if (method == Method::GET || method == Method::HEAD) && is_public_read_path(path) {
        if jwt_user_id.is_some() || is_allowed_browser_origin(headers) {
            RateLimitCategory::General
        } else if is_identifiable_bot(headers) {
            RateLimitCategory::PublicApi
        } else {
            RateLimitCategory::AnonymousBot
        }
    } else {
        RateLimitCategory::General
    };

    let ip =
        get_client_ip(headers, extensions).unwrap_or(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));

    let client_key = if let Some(user_id) = jwt_user_id {
        RateLimitKey::User(user_id)
    } else if matches!(
        category,
        RateLimitCategory::PublicApi | RateLimitCategory::AnonymousBot
    ) {
        // Kimliksiz botlar ve harici API istemcileri rastgele X-Client-Id döndürerek
        // saatlik kotayı aşamasın ve bellek içi tabloyu şişiremesin diye IP bazlı sınır uygulanır.
        RateLimitKey::Ip(ip)
    } else if let Some(client_id_header) = headers.get("x-client-id").and_then(|h| h.to_str().ok())
    {
        let client_id: String = client_id_header.chars().take(64).collect();
        RateLimitKey::IpClient(ip, client_id)
    } else {
        RateLimitKey::Ip(ip)
    };

    let reject_req = |wait_dur: Duration| -> Response {
        let retry_after = wait_dur.as_secs().max(1);
        let body_json = serde_json::json!({
            "error": "too_many_requests",
            "retry_after_seconds": retry_after,
            "message": format!(
                "Hız sınırını aştınız. Lütfen {} saniye sonra tekrar deneyin.",
                retry_after
            ),
            "rehber": "Otomatik veri çekimi için User-Agent başlığında iletişim bilgisi paylaşın ve kepce.org kaynağına atıf verin: https://kepce.org/api"
        });
        Response::builder()
            .status(StatusCode::TOO_MANY_REQUESTS)
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .header(axum::http::header::RETRY_AFTER, retry_after)
            .body(Body::from(body_json.to_string()))
            .unwrap()
    };

    if let Err(wait_dur) = state
        .rate_limiter
        .check(RateLimitKey::Ip(ip), RateLimitCategory::SpikeArrest)
    {
        return Err(reject_req(wait_dur));
    }

    if let Err(wait_dur) = state.rate_limiter.check(client_key, category) {
        return Err(reject_req(wait_dur));
    }

    Ok(next.run(req).await)
}
