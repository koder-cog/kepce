//! Kepçe REST API kütüphane çekirdeği.
//!
//! Axum tabanlı HTTP yönlendirmeleri, middleware katmanları, veritabanı bağlantı
//! yönetimi ve servis bootstrap adımlarını içerir.

pub mod core;
pub mod modules;

use axum::Router;
use http::Method;
use sea_orm::Database;
use std::sync::Arc;
use tower_http::cors::CorsLayer;

use core::config::{AppState, Config};

pub fn build_cors(cors_origin: &str) -> anyhow::Result<CorsLayer> {
    let mut cors = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::PATCH,
        ])
        .allow_headers([
            http::header::CONTENT_TYPE,
            http::header::AUTHORIZATION,
            http::header::ACCEPT,
        ]);

    let cors_origin_trimmed = cors_origin.trim();
    if cors_origin_trimmed == "*" {
        cors = cors
            .allow_origin(tower_http::cors::AllowOrigin::any())
            .allow_credentials(false);
    } else if cors_origin_trimmed.contains(',') {
        let origins: Result<Vec<http::HeaderValue>, _> = cors_origin_trimmed
            .split(',')
            .map(|s| s.trim().parse::<http::HeaderValue>())
            .collect();
        cors = cors
            .allow_origin(tower_http::cors::AllowOrigin::list(origins?))
            .allow_credentials(true);
    } else {
        cors = cors
            .allow_origin(cors_origin_trimmed.parse::<http::HeaderValue>()?)
            .allow_credentials(true);
    }
    Ok(cors)
}

pub fn build_router(state: AppState, cors: CorsLayer) -> Router {
    use tower_http::trace::TraceLayer;
    Router::new()
        .nest("/api/v1/auth", modules::identity::auth_routes::router())
        .nest("/api/v1/menus", modules::menus::routes::router())
        .route(
            "/api/v1/cities",
            axum::routing::get(|uri: axum::http::Uri| async move {
                crate::core::utils::response::deprecated_redirect(
                    "/api/v1/public/cities",
                    uri.query(),
                )
            }),
        )
        .route(
            "/api/v1/cities/detect",
            axum::routing::get(|uri: axum::http::Uri| async move {
                crate::core::utils::response::deprecated_redirect(
                    "/api/v1/public/cities/detect",
                    uri.query(),
                )
            }),
        )
        .nest(
            "/api/v1/comments",
            modules::community::comment_routes::router(),
        )
        .nest(
            "/api/v1/profile",
            modules::identity::profile_routes::router(),
        )
        .nest("/api/v1/moderation", modules::moderation::router())
        .nest(
            "/api/v1/statistics",
            modules::platform::statistics_routes::router(),
        )
        .nest(
            "/api/v1/public",
            modules::platform::public_api_routes::router(),
        )
        .nest("/api/v1/system", modules::platform::system_routes::router())
        .nest(
            "/api/v1/ingestion",
            modules::ingestion::public_routes::router(),
        )
        .nest(
            "/api/v1/internal",
            modules::ingestion::internal_routes::router(),
        )
        .nest("/api/v1/admin", modules::moderation::admin_routes::router())
        .nest(
            "/api/v1/reports",
            modules::moderation::report_routes::router(),
        )
        .nest_service("/static", tower_http::services::ServeDir::new("static"))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            core::middleware::rate_limiter::rate_limit_middleware,
        ))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state)
}

pub async fn run() -> anyhow::Result<()> {
    let config = Config::from_env();

    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    tracing::info!("Kepçe API v2 başlatılıyor...");

    let pool_max: u32 = std::env::var("DATABASE_POOL_MAX_CONNECTIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let mut db_opts = sea_orm::ConnectOptions::new(&config.database_url);
    db_opts
        .max_connections(pool_max)
        .min_connections(2)
        .connect_timeout(std::time::Duration::from_secs(10))
        .idle_timeout(std::time::Duration::from_secs(600))
        .sqlx_logging(false);
    let db = Database::connect(db_opts).await?;
    tracing::info!("Veritabanı bağlantısı başarılı.");

    if let Err(e) = modules::moderation::migration_service::run_migrations(&db).await {
        tracing::error!("Veritabanı migrasyonu başarısız oldu: {:?}", e);
        return Err(e);
    }

    if let Err(e) = modules::menus::pricing_service::load_pricing_from_db(&db).await {
        tracing::warn!("Fiyatlandırma verileri yüklenirken uyarı: {:?}", e);
    }

    let pricing_db = db.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(600));
        interval.tick().await;
        loop {
            interval.tick().await;
            if let Err(e) = modules::menus::pricing_service::load_pricing_from_db(&pricing_db).await
            {
                tracing::warn!("Fiyat önbelleği periyodik yenileme hatası: {e:?}");
            }
        }
    });

    if let Err(e) = modules::moderation::admin_service::bootstrap_admin(&db, &config).await {
        tracing::error!("Admin bootstrap işlemi sırasında hata oluştu: {:?}", e);
    }

    if let Err(e) = modules::moderation::admin_service::repair_null_dish_ids(&db).await {
        tracing::error!("Yemek eşleşme onarımı sırasında hata oluştu: {:?}", e);
    }

    let cors = build_cors(&config.cors_origin)?;

    let rate_limiter = Arc::new(core::middleware::rate_limiter::RateLimiter::new());
    let state = AppState {
        db,
        config: Arc::new(config),
        rate_limiter,
    };
    tokio::fs::create_dir_all("static/avatars").await?;

    let app = build_router(state, cors);

    let addr = "0.0.0.0:8000";
    tracing::info!("Sunucu dinleniyor: {}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;

    Ok(())
}
