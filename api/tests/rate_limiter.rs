use api::core::config::{AppState, Config};
use api::core::extractors::auth::Claims;
use api::modules::identity::dto::UserRole;
use axum::{
    body::Body,
    extract::ConnectInfo,
    http::{self, Request, StatusCode},
};
use jsonwebtoken::{EncodingKey, Header, encode};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use tower::util::ServiceExt;
use uuid::Uuid;

fn test_config() -> Config {
    Config {
        database_url: "postgres://mock:mock@localhost/mock".to_string(),
        jwt_secret: "test_jwt_secret_key_12345678901234567890".to_string(),
        cors_origin: "*".to_string(),
        gemini_api_key: None,
        gemini_model: "gemini-flash-latest".to_string(),
        bot_directive: String::new(),
        initial_admin_password: None,
        cookie_secure: false,
        resend_api_key: "mock_key".to_string(),
        base_url: "http://localhost:5173".to_string(),
        smtp_host: None,
        smtp_port: 587,
        smtp_username: None,
        smtp_password: None,
        internal_ingest_secret: None,
        subnet_blind_key: "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"
            .to_string(),
        traffic_log_public_key: None,
        traffic_log_key_id: 1,
        traffic_log_sync_token: None,
        traffic_log_ram_dir: "/tmp/kepce_traffic".to_string(),
    }
}

async fn setup_app() -> (axum::Router, Config) {
    let config = test_config();
    let db = sea_orm::DatabaseConnection::Disconnected;
    let state = AppState {
        db,
        config: Arc::new(config.clone()),
        rate_limiter: Arc::new(api::core::middleware::rate_limiter::RateLimiter::new()),
    };
    let router = axum::Router::new()
        .route(
            "/api/v1/auth/login",
            axum::routing::post(|| async { StatusCode::OK }),
        )
        .route(
            "/api/v1/ingestion/submit",
            axum::routing::post(|| async { StatusCode::OK }),
        )
        .route(
            "/api/v1/menus",
            axum::routing::get(|| async { StatusCode::OK }),
        )
        .route(
            "/api/v1/system/status",
            axum::routing::get(|| async { StatusCode::OK }),
        )
        .route(
            "/api/v1/comments/recent",
            axum::routing::get(|| async { StatusCode::OK }),
        )
        .layer(axum::middleware::from_fn_with_state(
            state,
            api::core::middleware::rate_limiter::rate_limit_middleware,
        ));
    (router, config)
}

#[tokio::test]
async fn test_rate_limiter_triggers() {
    let (app, _) = setup_app().await;
    let login_payload = serde_json::json!({
        "identifier": "test@kepce.org",
        "password": "password",
        "remember": false
    });

    for _ in 0..5 {
        let req = Request::builder()
            .method(http::Method::POST)
            .uri("/api/v1/auth/login")
            .header(http::header::CONTENT_TYPE, "application/json")
            .header("x-client-id", "test-client-123")
            .body(Body::from(serde_json::to_string(&login_payload).unwrap()))
            .unwrap();
        let response = app.clone().oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    let req = Request::builder()
        .method(http::Method::POST)
        .uri("/api/v1/auth/login")
        .header(http::header::CONTENT_TYPE, "application/json")
        .header("x-client-id", "test-client-123")
        .body(Body::from(serde_json::to_string(&login_payload).unwrap()))
        .unwrap();
    let response = app.clone().oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(response.headers().get("X-Developer-Portal").is_none());
}

#[tokio::test]
async fn test_fake_api_key_does_not_bypass_ingestion_limit() {
    let (app, _) = setup_app().await;

    for _ in 0..10 {
        let req = Request::builder()
            .method(http::Method::POST)
            .uri("/api/v1/ingestion/submit")
            .header("x-api-key", "fake_key_bypass_attempt")
            .header("x-client-id", "ingest-test")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }

    let req = Request::builder()
        .method(http::Method::POST)
        .uri("/api/v1/ingestion/submit")
        .header("x-api-key", "fake_key_bypass_attempt")
        .header("x-client-id", "ingest-test")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn test_public_api_anonymous_vs_identifiable_bot_limits() {
    let (app, _) = setup_app().await;
    let anon_peer = ConnectInfo(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, 1)),
        4001,
    ));
    let bot_peer = ConnectInfo(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, 2)),
        4002,
    ));

    // Anonymous UA gets 6 requests/hour before 429
    for _ in 0..6 {
        let mut req = Request::builder()
            .method(http::Method::GET)
            .uri("/api/v1/menus")
            .header("user-agent", "curl/8.5.0")
            .header("x-client-id", "anon-bot")
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(anon_peer);
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
    let mut blocked_req = Request::builder()
        .method(http::Method::GET)
        .uri("/api/v1/menus")
        .header("user-agent", "curl/8.5.0")
        .header("x-client-id", "anon-bot")
        .body(Body::empty())
        .unwrap();
    blocked_req.extensions_mut().insert(anon_peer);
    assert_eq!(
        app.clone().oneshot(blocked_req).await.unwrap().status(),
        StatusCode::TOO_MANY_REQUESTS
    );

    // Verified / identifiable bot gets >6 requests (using a distinct peer IP so SpikeArrest does not trip)
    for i in 0..9 {
        let mut req = Request::builder()
            .method(http::Method::GET)
            .uri("/api/v1/menus")
            .header("user-agent", "BigovaMenuBot/1.0 (+https://bigova.org)")
            .header("x-client-id", format!("bigova-{i}"))
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(bot_peer);
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn test_same_origin_browser_gets_general_quota() {
    let (app, _) = setup_app().await;
    for _ in 0..8 {
        let req = Request::builder()
            .method(http::Method::GET)
            .uri("/api/v1/menus")
            .header("origin", "https://kepce.org")
            .header("user-agent", "Mozilla/5.0")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn test_internal_ssr_exemption_blocks_spoofed_forwarded_requests() {
    let (app, _) = setup_app().await;
    let trusted_peer = ConnectInfo(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
        4444,
    ));

    // Trusted internal SSR request without forwarded headers bypasses limits
    for _ in 0..12 {
        let mut req = Request::builder()
            .method(http::Method::GET)
            .uri("/api/v1/menus")
            .header("x-kepce-internal-ssr", "1")
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(trusted_peer);
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }

    // Spoofed header with X-Forwarded-For must NOT bypass limits
    for _ in 0..6 {
        let mut req = Request::builder()
            .method(http::Method::GET)
            .uri("/api/v1/menus")
            .header("x-kepce-internal-ssr", "1")
            .header("x-forwarded-for", "1.2.3.4")
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(trusted_peer);
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
    let mut blocked = Request::builder()
        .method(http::Method::GET)
        .uri("/api/v1/menus")
        .header("x-kepce-internal-ssr", "1")
        .header("x-forwarded-for", "1.2.3.4")
        .body(Body::empty())
        .unwrap();
    blocked.extensions_mut().insert(trusted_peer);
    assert_eq!(
        app.clone().oneshot(blocked).await.unwrap().status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn test_admin_jwt_bypasses_rate_limiter() {
    let (app, config) = setup_app().await;
    let claims = Claims {
        sub: Uuid::new_v4(),
        username: "admin".to_string(),
        role: UserRole::Admin,
        token_version: Some(0),
        exp: (chrono::Utc::now() + chrono::Duration::minutes(10)).timestamp() as usize,
        iss: "kepce".to_string(),
        aud: "kepce-web".to_string(),
    };
    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(config.jwt_secret.as_bytes()),
    )
    .unwrap();

    for _ in 0..12 {
        let req = Request::builder()
            .method(http::Method::POST)
            .uri("/api/v1/auth/login")
            .header("cookie", format!("kepce_token={token}"))
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn test_anonymous_bot_cannot_bypass_limit_with_rotating_client_id() {
    let (app, _) = setup_app().await;
    let peer = ConnectInfo(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, 10)),
        5001,
    ));

    for i in 0..6 {
        let mut req = Request::builder()
            .method(http::Method::GET)
            .uri("/api/v1/menus")
            .header("user-agent", "curl/8.5.0")
            .header("x-client-id", format!("anon-{i}"))
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(peer);
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }

    let mut blocked = Request::builder()
        .method(http::Method::GET)
        .uri("/api/v1/menus")
        .header("user-agent", "curl/8.5.0")
        .header("x-client-id", "anon-6")
        .body(Body::empty())
        .unwrap();
    blocked.extensions_mut().insert(peer);
    assert_eq!(
        app.clone().oneshot(blocked).await.unwrap().status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn test_system_status_uses_public_read_limit() {
    let (app, _) = setup_app().await;
    let peer = ConnectInfo(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, 11)),
        5002,
    ));

    for _ in 0..6 {
        let mut req = Request::builder()
            .method(http::Method::GET)
            .uri("/api/v1/system/status")
            .header("user-agent", "curl/8.5.0")
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(peer);
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }

    let mut blocked = Request::builder()
        .method(http::Method::GET)
        .uri("/api/v1/system/status")
        .header("user-agent", "curl/8.5.0")
        .body(Body::empty())
        .unwrap();
    blocked.extensions_mut().insert(peer);
    assert_eq!(
        app.clone().oneshot(blocked).await.unwrap().status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn test_comments_read_uses_public_read_limit_for_anonymous_bots() {
    let (app, _) = setup_app().await;
    let bot_peer = ConnectInfo(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, 12)),
        5003,
    ));

    for _ in 0..6 {
        let mut req = Request::builder()
            .method(http::Method::GET)
            .uri("/api/v1/comments/recent")
            .header("user-agent", "curl/8.5.0")
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(bot_peer);
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }

    let mut blocked = Request::builder()
        .method(http::Method::GET)
        .uri("/api/v1/comments/recent")
        .header("user-agent", "curl/8.5.0")
        .body(Body::empty())
        .unwrap();
    blocked.extensions_mut().insert(bot_peer);
    assert_eq!(
        app.clone().oneshot(blocked).await.unwrap().status(),
        StatusCode::TOO_MANY_REQUESTS
    );

    // Same-origin tarayıcı isteği General kotasında kalır
    let browser_peer = ConnectInfo(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, 13)),
        5004,
    ));
    for _ in 0..8 {
        let mut req = Request::builder()
            .method(http::Method::GET)
            .uri("/api/v1/comments/recent")
            .header("origin", "https://kepce.org")
            .header("user-agent", "Mozilla/5.0")
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(browser_peer);
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::OK
        );
    }
}
