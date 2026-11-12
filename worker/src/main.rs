use sea_orm::{Database, DbConn};
use std::env;
use std::time::Duration;

use worker::{parser, tasks};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    tracing::info!("Kepçe Distributed Ingestion Worker başlatılıyor...");

    // Deploy kapısı bu değeri beklenen commit ile karşılaştırır.
    if let Ok(sha) = env::var("KEPCE_GIT_SHA") {
        tracing::info!("Derleme sürümü (git): {}", sha);
    }

    let db_url = env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    // Worker arka planda sıralı görevler çalıştırır; API kadar bağlantıya ihtiyacı yok.
    let mut db_opts = sea_orm::ConnectOptions::new(&db_url);
    db_opts
        .max_connections(4)
        .min_connections(1)
        .connect_timeout(std::time::Duration::from_secs(10))
        .idle_timeout(std::time::Duration::from_secs(600))
        .sqlx_logging(false);
    let db: DbConn = Database::connect(db_opts).await?;
    tracing::info!("Veritabanı bağlantısı başarılı.");

    // OpenRouter bakiye ve kota denetimi
    if let Ok(key) = env::var("OPENROUTER_API_KEY")
        && !key.trim().is_empty()
    {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        let _ = parser::openrouter_monitor::check_openrouter_balance(&client, &key, None).await;
    }

    // Otomatik Kendini Tamir Eden Temizleyici (Self-Healing Sanitizer)
    // Worker her açıldığında ve periyodik derin uzlaşma sırasında sisteme sızan
    // çöp verileri, navigasyon kalıntılarını ve geçersiz menüleri temizler.
    if let Err(e) = tasks::sanitizer::sanitize_and_repair_database(&db).await {
        tracing::error!("[SELF-HEAL] Başlangıç veritabanı temizleme hatası: {:?}", e);
    }
    if std::env::var("WORKER_SELF_HEAL").is_ok() && std::env::var("WORKER_ONESHOT").is_ok() {
        tracing::info!("[SELF-HEAL] Tek seferlik sistem temizliği tamamlandı. Çıkış yapılıyor.");
        return Ok(());
    }

    // Otomatik Veri Saklama ve Dosya Temizliği (Retention Cleanup - OLM)
    // Karantinada 30 günden uzun süre bekleyen yetim dosyaları ve reddedilen
    // menü arşivinde 90 günü dolduran içerikleri temizler.
    let retention_dry_run = std::env::var("WORKER_RETENTION_DRY_RUN").is_ok();
    if let Err(e) = tasks::cleanup::clean_expired_files(retention_dry_run).await {
        tracing::error!(
            "[RETENTION] Başlangıç dosya saklama temizleme hatası: {:?}",
            e
        );
    }
    if let Err(e) =
        tasks::cleanup::deactivate_expired_unconsented_accounts(&db, retention_dry_run).await
    {
        tracing::error!(
            "[RETENTION] Süresi dolmuş onaysız hesapları pasifleştirme hatası: {:?}",
            e
        );
    }
    if let Err(e) = tasks::cleanup::clean_expired_contact_messages(&db, retention_dry_run).await {
        tracing::error!(
            "[RETENTION] Süresi dolmuş iletişim mesajlarını temizleme hatası: {:?}",
            e
        );
    }
    if std::env::var("WORKER_RETENTION_CLEANUP").is_ok() && std::env::var("WORKER_ONESHOT").is_ok()
    {
        tracing::info!("[RETENTION] Tek seferlik saklama temizliği tamamlandı. Çıkış yapılıyor.");
        return Ok(());
    }

    // One-shot lokal dosya ingest (admin/kullanıcı Excel-PDF drop-zone).
    // Triggered only when WORKER_LOCAL_INGEST is set; safe to re-run.
    // Başarılı dosyalar vault'a taşınır, hatalılar hatali/ klasörüne düşer.
    if std::env::var("WORKER_LOCAL_INGEST").is_ok() {
        tracing::info!("[LOKAL] Tek seferlik lokal dosya ingest başlatılıyor...");
        let client = reqwest::Client::builder()
            .cookie_store(true)
            .timeout(std::time::Duration::from_secs(600))
            .build()?;
        let gemini_key = env::var("GEMINI_API_KEY").ok();
        if let Err(e) =
            tasks::file_ingest::process_local_files(&db, &client, gemini_key.as_deref()).await
        {
            tracing::error!("[LOKAL] Lokal dosya ingest hatası: {:?}", e);
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!(
                "[LOKAL] Tek seferlik lokal dosya aktarımı tamamlandı. Çıkış yapılıyor."
            );
            return Ok(());
        }
    }

    // One-shot backup ingestion (kykyemek-şmnmh-yedek/). Idempotent upsert.
    // Triggered only when WORKER_BACKUP_INGEST is set; safe to re-run.
    if std::env::var("WORKER_BACKUP_INGEST").is_ok() {
        let backup_dir = std::env::var("WORKER_BACKUP_DIR")
            .unwrap_or_else(|_| "kykyemek-şmnmh-yedek".to_string());
        tracing::info!("[BACKUP] Backup menü ingest başlatılıyor: {}", backup_dir);
        if let Err(e) = tasks::backup_ingest::ingest_backup_menus(&db, &backup_dir).await {
            tracing::error!("[BACKUP] Backup menü ingest hatası: {:?}", e);
        } else {
            tracing::info!("[BACKUP] Backup menü ingest tamamlandı.");
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!("[BACKUP] Tek seferlik yedek aktarımı tamamlandı. Çıkış yapılıyor.");
            return Ok(());
        }
    }

    if std::env::var("WORKER_FALLBACK_INGEST").is_ok() {
        tracing::info!("[FALLBACK] Tek seferlik fallback menü taraması başlatılıyor...");
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let client = reqwest::Client::builder()
            .cookie_store(true)
            .timeout(std::time::Duration::from_secs(600))
            .build()?;
        if let Err(e) = tasks::fallback_scraper::run_fallback_scrape(&db, &client, rx).await {
            tracing::error!("[FALLBACK] Fallback tarama hatası: {:?}", e);
        } else {
            tracing::info!("[FALLBACK] Fallback taraması tamamlandı.");
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!(
                "[FALLBACK] Tek seferlik fallback taraması tamamlandı. Çıkış yapılıyor."
            );
            return Ok(());
        }
    }

    if std::env::var("WORKER_DEEP_RECONCILE").is_ok() {
        tracing::info!("[RECONCILE] Tek seferlik gece derin uzlaşma taraması başlatılıyor...");
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let client = reqwest::Client::builder()
            .cookie_store(true)
            .timeout(std::time::Duration::from_secs(600))
            .build()?;
        if let Err(e) =
            tasks::fallback_scraper::run_deep_reconciliation_scrape(&db, &client, rx).await
        {
            tracing::error!("[RECONCILE] Derin uzlaşma tarama hatası: {:?}", e);
        } else {
            tracing::info!("[RECONCILE] Derin uzlaşma taraması tamamlandı.");
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!("[RECONCILE] Tek seferlik derin uzlaşma tamamlandı. Çıkış yapılıyor.");
            return Ok(());
        }
    }

    if std::env::var("WORKER_RUN_SCRAPER").is_ok() {
        tracing::info!("[SCRAPER] Tek seferlik kykyemek taraması başlatılıyor...");
        let (_tx, rx) = tokio::sync::watch::channel(false);
        let client = reqwest::Client::builder()
            .cookie_store(true)
            .timeout(std::time::Duration::from_secs(600))
            .build()?;
        if let Err(e) = tasks::scraper::run_kykyemek_scraper(&db, &client, rx).await {
            tracing::error!("[SCRAPER] Scraper hatası: {:?}", e);
        } else {
            tracing::info!("[SCRAPER] Scraper tamamlandı.");
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!("[SCRAPER] Tek seferlik tarama tamamlandı. Çıkış yapılıyor.");
            return Ok(());
        }
    }

    if std::env::var("WORKER_RECATEGORIZE").is_ok() {
        tracing::info!("[RECATEGORIZE] Yemek kategorileri yeniden sınıflandırılıyor...");
        if let Err(e) = tasks::historical_ingest::recategorize_all_dishes(&db).await {
            tracing::error!("[RECATEGORIZE] Kategori güncelleme hatası: {:?}", e);
        }
        if std::env::var("WORKER_ONESHOT").is_ok()
            && std::env::var("WORKER_HISTORICAL_INGEST").is_err()
        {
            tracing::info!(
                "[RECATEGORIZE] Tek seferlik kategori güncellemesi tamamlandı. Çıkış yapılıyor."
            );
            return Ok(());
        }
    }

    if std::env::var("WORKER_ENRICH_TAKEAWAY").is_ok() {
        tracing::info!("[TAKEAWAY] Al-Götür menüleri şablonlardan zenginleştiriliyor...");
        if let Err(e) = tasks::enrich_takeaway::enrich_all_takeaways(&db).await {
            tracing::error!("[TAKEAWAY] Al-Götür zenginleştirme hatası: {:?}", e);
        } else {
            tracing::info!("[TAKEAWAY] Al-Götür zenginleştirme tamamlandı.");
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!(
                "[TAKEAWAY] Tek seferlik Al-Götür zenginleştirme tamamlandı. Çıkış yapılıyor."
            );
            return Ok(());
        }
    }

    if std::env::var("WORKER_RECONCILE_DISHES").is_ok() {
        tracing::info!("[DISH-RECONCILE] Yemek ve alias normalizasyon uzlaşması başlatılıyor...");
        match tasks::dish_reconciler::reconcile_and_normalize_dishes(&db).await {
            Ok(report) => {
                tracing::info!(
                    "[DISH-RECONCILE] Uzlaşma tamamlandı: {} yemek güncellendi, {} yemek birleştirildi, {} alias güncellendi, {} alias birleştirildi.",
                    report.dishes_updated,
                    report.dishes_merged,
                    report.aliases_updated,
                    report.aliases_merged
                );
            }
            Err(e) => {
                tracing::error!("[DISH-RECONCILE] Uzlaşma hatası: {:?}", e);
            }
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!(
                "[DISH-RECONCILE] Tek seferlik yemek uzlaşması tamamlandı. Çıkış yapılıyor."
            );
            return Ok(());
        }
    }

    if std::env::var("WORKER_HISTORICAL_INGEST").is_ok() {
        let historical_file = std::env::var("WORKER_HISTORICAL_FILE").unwrap_or_else(|_| {
            "data/archive/historical_menus/unified/master_historical_menus.json".to_string()
        });
        tracing::info!(
            "[HISTORICAL] Tarihsel menü Worker ingest başlatılıyor: {}",
            historical_file
        );
        if let Err(e) =
            tasks::historical_ingest::ingest_historical_menus(&db, &historical_file).await
        {
            tracing::error!("[HISTORICAL] Tarihsel menü ingest hatası: {:?}", e);
        } else {
            tracing::info!("[HISTORICAL] Tarihsel menü ingest tamamlandı.");
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!(
                "[HISTORICAL] Tek seferlik tarihsel menü aktarımı tamamlandı. Çıkış yapılıyor."
            );
            return Ok(());
        }
    }

    if std::env::var("WORKER_BACKUP_EXPORT").is_ok() {
        let export_dir = std::env::var("WORKER_BACKUP_DIR")
            .unwrap_or_else(|_| "kykyemek-şmnmh-yedek-export".to_string());
        tracing::info!("[BACKUP] Backup menü export başlatılıyor: {}", export_dir);
        if let Err(e) = tasks::backup_export::export_backup_menus(&db, &export_dir).await {
            tracing::error!("[BACKUP] Backup menü export hatası: {:?}", e);
        } else {
            tracing::info!("[BACKUP] Backup menü export tamamlandı.");
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!(
                "[BACKUP] Tek seferlik yedek dışa aktarımı tamamlandı. Çıkış yapılıyor."
            );
            return Ok(());
        }
    }

    if std::env::var("WORKER_GENERATE_COMMENTS").is_ok() {
        tracing::info!("[COMMENT-GEN] Otomatik LLM yorum üretimi başlatılıyor...");
        match tasks::comment_generator::run_comment_generation(&db).await {
            Ok(count) => tracing::info!(
                "[COMMENT-GEN] {} menüye yorum üretildi ve kaydedildi.",
                count
            ),
            Err(e) => tracing::error!("[COMMENT-GEN] Yorum üretim hatası: {:?}", e),
        }
        if std::env::var("WORKER_ONESHOT").is_ok() {
            tracing::info!("[COMMENT-GEN] Tek seferlik yorum üretimi tamamlandı. Çıkış yapılıyor.");
            return Ok(());
        }
    }

    let gemini_api_key = env::var("GEMINI_API_KEY").ok();
    if gemini_api_key.is_none() {
        tracing::warn!("GEMINI_API_KEY bulunamadı. PDF ayrıştırma devre dışı bırakılacak.");
    }

    let reqwest_client = reqwest::Client::builder()
        .cookie_store(true)
        .timeout(std::time::Duration::from_secs(600))
        .build()?;

    // Gemini model erişilebilirlik kontrolü (startup)
    // gemini model kontrolü (0 rpd / 0 token harcayan saf metadata get sorgusu)
    if let Some(ref api_key) = gemini_api_key {
        // Model zinciri tek kaynaktan çözülür (bkz. parser::llm::resolve_gemini_models):
        // startup doğrulaması ile gerçek ayrıştırma çağrısı aynı listeyi kullanır;
        // birincil modelin kotası dolarsa yedek model devreye girer.
        let models = crate::parser::llm::resolve_gemini_models();
        tracing::info!(
            "Gemini model zinciri: {} | thinking_level={}",
            models.join(" -> "),
            crate::parser::llm::resolve_thinking_level()
        );

        for clean_model in &models {
            let check_url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}",
                clean_model
            );

            match reqwest_client
                .get(&check_url)
                .header("x-goog-api-key", api_key)
                .send()
                .await
            {
                Ok(res) if res.status().is_success() => {
                    tracing::info!("Gemini API ('{}') metadata doğrulandı [OK]", clean_model);
                }
                Ok(res) => {
                    tracing::warn!(
                        "Gemini API ('{}') erişilebilirlik kontrolü başarısız (HTTP {}). PDF parsing çalışmayabilir.",
                        clean_model,
                        res.status()
                    );
                }
                Err(e) => {
                    tracing::warn!(
                        "Gemini API ('{}') erişilebilirlik kontrolü başarısız: {:?}. PDF parsing çalışmayabilir.",
                        clean_model,
                        e
                    );
                }
            }
        }
    }

    // Sağlayıcı sırası: varsayılan Llama-Server (birincil) -> OpenRouter -> Gemini.
    let provider_order = crate::parser::llm::resolve_provider_order();
    tracing::info!(
        "LLM sağlayıcı sırası: {}",
        provider_order
            .iter()
            .map(|p| match p {
                crate::parser::llm::LlmProvider::LlamaServer => "llama-server",
                crate::parser::llm::LlmProvider::OpenRouter => "openrouter",
                crate::parser::llm::LlmProvider::Gemini => "gemini",
            })
            .collect::<Vec<_>>()
            .join(" -> ")
    );

    // OpenRouter erişilebilirlik kontrolü (birincil sağlayıcı).
    if let Ok(or_key) = env::var("OPENROUTER_API_KEY")
        && !or_key.trim().is_empty()
    {
        let base = env::var("OPENROUTER_BASE_URL")
            .unwrap_or_else(|_| "https://openrouter.ai/api/v1".to_string());
        let url = format!("{}/key", base.trim_end_matches('/'));
        match reqwest_client
            .get(&url)
            .header("Authorization", format!("Bearer {}", or_key))
            .send()
            .await
        {
            Ok(res) if res.status().is_success() => {
                tracing::info!("OpenRouter API anahtarı doğrulandı [OK]");
            }
            Ok(res) => {
                tracing::warn!(
                    "OpenRouter erişilebilirlik kontrolü başarısız (HTTP {}).",
                    res.status()
                );
            }
            Err(e) => {
                tracing::warn!("OpenRouter erişilebilirlik kontrolü başarısız: {:?}", e);
            }
        }
    }

    let local_interval_secs: u64 = env::var("WORKER_LOCAL_INTERVAL_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3600); // 1 saat

    let scraper_interval_secs: u64 = env::var("WORKER_SCRAPER_INTERVAL_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12 * 60 * 60); // 12 saat

    // Graceful shutdown channel
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let db_local = db.clone();
    let client_local = reqwest_client.clone();
    let gemini_key_local = gemini_api_key.clone();
    let mut rx_local = shutdown_rx.clone();

    // Lokal dosya işleme döngüsü (Excel/PDF)
    let local_task = tokio::spawn(async move {
        loop {
            if *rx_local.borrow() {
                tracing::info!("[LOKAL] Kapatma sinyali algılandı. Döngüden çıkılıyor.");
                break;
            }
            tracing::info!("--- [LOKAL] DOSYA İŞLEME DÖNGÜSÜ BAŞLIYOR ---");
            if let Err(e) = tasks::file_ingest::process_local_files(
                &db_local,
                &client_local,
                gemini_key_local.as_deref(),
            )
            .await
            {
                tracing::error!("[LOKAL] Dosya taramasında hata: {:?}", e);
            }
            tracing::info!(
                "--- [LOKAL] DÖNGÜ TAMAMLANDI. Bekleme: {}s ---",
                local_interval_secs
            );

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(local_interval_secs)) => {},
                _ = rx_local.changed() => {
                    tracing::info!("[LOKAL] Uyku sırasında kapatma sinyali alındı. Döngüden çıkılıyor.");
                    break;
                }
            }
        }
    });

    let db_scraper = db.clone();
    let client_scraper = reqwest_client.clone();
    let mut rx_scraper = shutdown_rx.clone();

    // Kykyemek Scraper döngüsü
    let scraper_task = if scraper_interval_secs == 0 {
        tracing::info!(
            "[WEB] Scraper döngüsü devre dışı bırakıldı (WORKER_SCRAPER_INTERVAL_SECS=0)."
        );
        tokio::spawn(async {})
    } else {
        tokio::spawn(async move {
            loop {
                if *rx_scraper.borrow() {
                    tracing::info!("[WEB] Kapatma sinyali algılandı. Döngüden çıkılıyor.");
                    break;
                }
                tracing::info!("--- [WEB] KYKYEMEK SCRAPER DÖNGÜSÜ BAŞLIYOR ---");
                if let Err(e) = tasks::scraper::run_kykyemek_scraper(
                    &db_scraper,
                    &client_scraper,
                    rx_scraper.clone(),
                )
                .await
                {
                    tracing::error!("[WEB] Kykyemek taramasında hata: {:?}", e);
                }
                tracing::info!(
                    "--- [WEB] DÖNGÜ TAMAMLANDI. Bekleme: {}s ---",
                    scraper_interval_secs
                );

                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(scraper_interval_secs)) => {},
                    _ = rx_scraper.changed() => {
                        tracing::info!("[WEB] Uyku sırasında kapatma sinyali alındı. Döngüden çıkılıyor.");
                        break;
                    }
                }
            }
        })
    };

    let db_notifier = db.clone();
    let mut rx_notifier = shutdown_rx.clone();

    // Öğün Bildirimi Döngüsü (Her 60 saniyede bir saat kontrolü)
    let notifier_task = tokio::spawn(async move {
        loop {
            if *rx_notifier.borrow() {
                tracing::info!("[NOTIFIER] Kapatma sinyali algılandı. Döngüden çıkılıyor.");
                break;
            }
            if let Err(e) =
                tasks::meal_notifier::check_and_dispatch_meal_notifications(&db_notifier).await
            {
                tracing::error!("[NOTIFIER] Öğün bildirimi tetiklemesinde hata: {:?}", e);
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(60)) => {},
                _ = rx_notifier.changed() => {
                    tracing::info!("[NOTIFIER] Uyku sırasında kapatma sinyali alındı. Döngüden çıkılıyor.");
                    break;
                }
            }
        }
    });

    let db_telegram = db.clone();
    let rx_telegram = shutdown_rx.clone();

    // İki Yönlü Telegram Operatör Botu Döngüsü (TELEGRAM_BOT_TOKEN varsa başlar)
    let telegram_task = tokio::spawn(async move {
        if let Err(e) = tasks::telegram_bot::run_telegram_bot_loop(&db_telegram, rx_telegram).await
        {
            tracing::error!("[TELEGRAM-BOT] Bot döngüsünde kritik hata: {:?}", e);
        }
    });

    let db_reconcile = db.clone();
    let client_reconcile = reqwest_client.clone();
    let mut rx_reconcile = shutdown_rx.clone();

    // Gece Derin Uzlaşma Döngüsü (Her 30 dakikada bir kontrol eder, gece 03:00 - 05:00 arasında çalışır)
    let reconciliation_task = tokio::spawn(async move {
        use chrono::Timelike;
        let mut last_reconcile_date: Option<chrono::NaiveDate> = None;

        loop {
            if *rx_reconcile.borrow() {
                tracing::info!("[RECONCILE] Kapatma sinyali algılandı. Döngüden çıkılıyor.");
                break;
            }

            let now = chrono::Local::now();
            let today = now.naive_local().date();
            let hour = now.hour();

            // Gece 03:00 ile 05:00 aralığında ve bugün henüz çalışmadıysa
            if (3..5).contains(&hour) && last_reconcile_date != Some(today) {
                tracing::info!("--- [RECONCILE] GECE DERİN UZLAŞMA DÖNGÜSÜ BAŞLIYOR ---");
                match tasks::fallback_scraper::run_deep_reconciliation_scrape(
                    &db_reconcile,
                    &client_reconcile,
                    rx_reconcile.clone(),
                )
                .await
                {
                    Ok(updated) => {
                        last_reconcile_date = Some(today);
                        tracing::info!(
                            "--- [RECONCILE] GECE DERİN UZLAŞMA TAMAMLANDI ({} menü güncellendi) ---",
                            updated
                        );
                    }
                    Err(e) => {
                        tracing::error!("[RECONCILE] Gece derin uzlaşma hatası: {:?}", e);
                    }
                }

                tracing::info!(
                    "--- [RECONCILE] GECE YEMEK VE ALIAS NORMALİZASYON UZLAŞMASI BAŞLIYOR ---"
                );
                match tasks::dish_reconciler::reconcile_and_normalize_dishes(&db_reconcile).await {
                    Ok(report) => {
                        tracing::info!(
                            "--- [RECONCILE] GECE YEMEK UZLAŞMASI TAMAMLANDI: {} yemek güncellendi, {} yemek birleştirildi, {} alias güncellendi, {} alias birleştirildi. ---",
                            report.dishes_updated,
                            report.dishes_merged,
                            report.aliases_updated,
                            report.aliases_merged
                        );
                    }
                    Err(e) => {
                        tracing::error!("[RECONCILE] Gece yemek uzlaşması hatası: {:?}", e);
                    }
                }

                tracing::info!("--- [RECONCILE] GECE KENDİNİ TAMİR VE ÇÖP TEMİZLEME BAŞLIYOR ---");
                if let Err(e) = tasks::sanitizer::sanitize_and_repair_database(&db_reconcile).await
                {
                    tracing::error!("[RECONCILE] Gece sistem temizleme hatası: {:?}", e);
                }

                tracing::info!(
                    "--- [RECONCILE] GECE DOSYA SAKLAMA VE ARŞİV TEMİZLEME BAŞLIYOR ---"
                );
                if let Err(e) = tasks::cleanup::clean_expired_files(false).await {
                    tracing::error!("[RECONCILE] Gece dosya saklama temizleme hatası: {:?}", e);
                }
                if let Err(e) =
                    tasks::cleanup::deactivate_expired_unconsented_accounts(&db_reconcile, false)
                        .await
                {
                    tracing::error!(
                        "[RECONCILE] Gece süresi dolmuş onaysız hesapları pasifleştirme hatası: {:?}",
                        e
                    );
                }
                if let Err(e) =
                    tasks::cleanup::clean_expired_contact_messages(&db_reconcile, false).await
                {
                    tracing::error!(
                        "[RECONCILE] Gece süresi dolmuş iletişim mesajlarını temizleme hatası: {:?}",
                        e
                    );
                }
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(1800)) => {},
                _ = rx_reconcile.changed() => {
                    tracing::info!("[RECONCILE] Uyku sırasında kapatma sinyali alındı. Döngüden çıkılıyor.");
                    break;
                }
            }
        }
    });

    // Graceful Shutdown dinleyicisi
    let shutdown_signal = async {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            let mut sigterm = signal(SignalKind::terminate()).unwrap();
            let mut sigint = signal(SignalKind::interrupt()).unwrap();
            tokio::select! {
                _ = sigterm.recv() => {
                    tracing::info!("SIGTERM (Kapatma sinyali) alındı.");
                }
                _ = sigint.recv() => {
                    tracing::info!("SIGINT (Ctrl+C sinyali) alındı.");
                }
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("Kapatma sinyali alındı.");
        }
    };

    shutdown_signal.await;
    tracing::info!(
        "Kapatma sinyali alındı. Çalışan döngüler tamamlandıktan sonra çıkış yapılacak..."
    );

    // Kapatma sinyali gönder
    let _ = shutdown_tx.send(true);

    // Görevlerin bitmesini bekle
    let _ = tokio::join!(
        local_task,
        scraper_task,
        notifier_task,
        telegram_task,
        reconciliation_task
    );
    tracing::info!("Tüm görevler başarıyla durduruldu. Worker güvenli bir şekilde kapatıldı.");

    Ok(())
}
