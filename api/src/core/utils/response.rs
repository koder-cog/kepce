//! HTTP yanıt ve önbellekleme yardımcıları (ETag, Cache-Control).

use crate::core::error::AppError;
use axum::{
    body::Body,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};

/// Serializes data to JSON and returns a response with Cache-Control, Vary, and ETag headers.
/// If `is_private` is true (e.g. response contains user-specific data), Cache-Control is set to `private, no-cache, must-revalidate`.
pub fn cached_json_response_with_privacy<T: serde::Serialize>(
    headers: &HeaderMap,
    data: &T,
    max_age_secs: u32,
    is_private: bool,
) -> Result<Response, AppError> {
    let json_bytes = serde_json::to_vec(data).map_err(|e| {
        tracing::error!("JSON serialization error: {}", e);
        AppError::Internal("Serialization error".to_string())
    })?;

    // Compute SHA-256 ETag
    let mut hasher = Sha256::new();
    hasher.update(&json_bytes);
    let hash = hasher.finalize();
    let hex_hash: String = hash.iter().map(|b| format!("{:02x}", b)).collect();
    let etag = format!("\"{}\"", hex_hash);

    let (cache_control, vary) = if is_private {
        (
            "private, no-cache, must-revalidate".to_string(),
            "Cookie, Authorization, Accept-Encoding",
        )
    } else {
        (
            format!(
                "public, max-age={}, s-maxage={}, stale-while-revalidate=86400",
                max_age_secs, max_age_secs
            ),
            "Accept-Encoding",
        )
    };

    // Check If-None-Match conditional request
    if let Some(if_none_match) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    {
        let clean_match = if_none_match
            .trim()
            .trim_start_matches("W/")
            .trim_matches('"')
            .trim_end_matches("-gzip");
        if clean_match == hex_hash || if_none_match.trim() == "*" {
            let mut builder = Response::builder()
                .status(StatusCode::NOT_MODIFIED)
                .header(header::CACHE_CONTROL, cache_control)
                .header(header::ETAG, etag)
                .header(header::VARY, vary);
            if !is_private {
                builder = builder.header("x-attribution-required", "https://kepce.org");
            }
            return Ok(builder
                .body(Body::empty())
                .unwrap_or_else(|_| StatusCode::NOT_MODIFIED.into_response()));
        }
    }

    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::ETAG, etag)
        .header(header::VARY, vary);
    if !is_private {
        builder = builder.header("x-attribution-required", "https://kepce.org");
    }

    Ok(builder
        .body(Body::from(json_bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()))
}

/// Serializes data to JSON and returns a public response with Cache-Control and ETag headers.
/// If the request contains a matching If-None-Match header, returns 304 Not Modified.
pub fn cached_json_response<T: serde::Serialize>(
    headers: &HeaderMap,
    data: &T,
    max_age_secs: u32,
) -> Result<Response, AppError> {
    cached_json_response_with_privacy(headers, data, max_age_secs, false)
}

/// Eski public API takma yollarını kanonik uç noktalara kalıcı olarak yönlendirir.
pub fn deprecated_redirect(canonical_path: &str, query: Option<&str>) -> Response {
    // shortcut: dış bot geçiş dönemi için 308 yönlendirme, 2027-02-01'e kadar, Sunset sonrası 410 Gone JSON yanıtına çevrilecek
    let location = match query.filter(|q| !q.is_empty()) {
        Some(q) => format!("{canonical_path}?{q}"),
        None => canonical_path.to_string(),
    };
    let successor_link = format!("<https://kepce.org{canonical_path}>; rel=\"successor-version\"");

    Response::builder()
        .status(StatusCode::PERMANENT_REDIRECT)
        .header(header::LOCATION, location)
        .header("deprecation", "true")
        .header("sunset", "Sun, 01 Feb 2027 00:00:00 GMT")
        .header(header::LINK, successor_link)
        .body(Body::empty())
        .unwrap_or_else(|_| StatusCode::PERMANENT_REDIRECT.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deprecated_redirect_headers() {
        let res = deprecated_redirect("/api/v1/menus/days", Some("month=2026-11"));
        assert_eq!(res.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            res.headers().get(header::LOCATION).unwrap(),
            "/api/v1/menus/days?month=2026-11"
        );
        assert_eq!(res.headers().get("deprecation").unwrap(), "true");
        assert_eq!(
            res.headers().get("sunset").unwrap(),
            "Sun, 01 Feb 2027 00:00:00 GMT"
        );
        assert_eq!(
            res.headers().get(header::LINK).unwrap(),
            "<https://kepce.org/api/v1/menus/days>; rel=\"successor-version\""
        );
    }
}
