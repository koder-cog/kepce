//! 20 gerçek dosyalık izole PostgreSQL (`kepce_test`) uçtan uca alım matrisi.
//!
//! Canlı `kepce` veritabanına ASLA dokunmaz (`TEST_DATABASE_URL` içinde `test`
//! geçmiyorsa reddeder) ve 20 kaynak test dosyasına yazmaz (salt okunur kopyalar).
//!
//! Çalıştırma:
//! TEST_DATABASE_URL=postgresql://user:pass@127.0.0.1:5432/kepce_test \
//! PDFIUM_LIB_PATH=.scratch/lib/pdfium/lib/libpdfium.so \
//! cargo test -p worker --test ingest_matrix -- --ignored --nocapture

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, Database, EntityTrait, QueryFilter, Set,
};
use shared::entities::menu_submissions;
use uuid::Uuid;
use worker::jobs::ingestion::ingest::{process_submission_queue, queue};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn collect_20_fixtures(root: &Path) -> Vec<(String, PathBuf)> {
    let base = root.join(".scratch/parsing-test-20261031/inputs/menuler/bekleyen");
    let mut out = Vec::new();
    let entries = std::fs::read_dir(&base)
        .unwrap_or_else(|e| panic!("Test klasörü okunamadı ({}): {e}", base.display()));
    for city_entry in entries.flatten() {
        let city_path = city_entry.path();
        if !city_path.is_dir() {
            continue;
        }
        let city_slug = city_entry.file_name().to_string_lossy().to_string();
        for file_entry in std::fs::read_dir(&city_path).unwrap().flatten() {
            let p = file_entry.path();
            if p.is_file() {
                out.push((city_slug.clone(), p));
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

fn assert_no_legacy_quarantine_files(dir: &Path) {
    if !dir.exists() {
        return;
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        for entry in std::fs::read_dir(&cur).into_iter().flatten().flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            assert_ne!(name, "_karantina", "Diskte _karantina klasörü oluştu!");
            assert!(
                !name.ends_with(".meta.json"),
                "Diskte eski .meta.json yan dosyası oluştu: {}",
                p.display()
            );
            if p.is_dir() {
                stack.push(p);
            }
        }
    }
}

#[tokio::test]
#[ignore = "İzole TEST_DATABASE_URL (kepce_test), libpdfium.so ve 20 kaynak dosya gerektirir"]
async fn run_20_file_ingest_matrix_on_isolated_db() {
    dotenvy::dotenv().ok();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let db_url = std::env::var("TEST_DATABASE_URL")
        .expect("TEST_DATABASE_URL ayarlanmalı (canlı kepce DB yerine kepce_test kullanın)");
    assert!(
        db_url.contains("test"),
        "Güvenlik kilidi: TEST_DATABASE_URL içinde 'test' geçmiyor ({db_url})"
    );

    let db = Database::connect(&db_url)
        .await
        .expect("kepce_test veritabanına bağlanılamadı");

    // 0039 şema sütunlarının mevcut olduğunu doğrula.
    db.execute_unprepared(
        "SELECT doc_type, draft_payload, diagnostics, file_sha256, attempt_count, retry_after FROM menu_submissions LIMIT 0",
    )
    .await
    .expect("0039_submission_pipeline_state.sql migration'ı kepce_test üzerinde uygulanmamış");

    let root = workspace_root();
    let mut fixtures = collect_20_fixtures(&root);
    let filter = std::env::var("MATRIX_FILTER")
        .ok()
        .filter(|s| !s.trim().is_empty());
    if let Some(ref pat) = filter {
        let patterns: Vec<&str> = pat
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        fixtures.retain(|(_, p)| {
            let s = p.to_string_lossy();
            patterns.iter().any(|k| s.contains(k))
        });
        assert!(
            !fixtures.is_empty(),
            "MATRIX_FILTER='{pat}' ile eşleşen dosya yok"
        );
    } else {
        assert_eq!(
            fixtures.len(),
            20,
            "Beklenen 20 kaynak dosya, bulunan: {}",
            fixtures.len()
        );
    }

    // Geçici, izole yükleme dizini (kaynak dosyalara dokunulmaz).
    let run_id = Uuid::new_v4();
    let temp_uploads = std::env::temp_dir().join(format!("kepce_matrix_{run_id}"));
    std::fs::create_dir_all(&temp_uploads).expect("Geçici yükleme dizini oluşturulamadı");
    // SAFETY: Test tek iş parçacığında çalışır (--test-threads=1 veya tek test).
    // Test koşusu canlı Telegram sohbetine bildirim göndermesin diye token temizlenir.
    unsafe {
        std::env::set_var("MENU_SUBMISSIONS_DIR", temp_uploads.to_str().unwrap());
        std::env::remove_var("TELEGRAM_BOT_TOKEN");
        std::env::remove_var("TELEGRAM_CHAT_ID");
    }

    // Önceki test koşusundan kalan kuyruk kayıtlarını temizle.
    db.execute_unprepared("DELETE FROM menu_submissions")
        .await
        .expect("menu_submissions temizlenemedi");

    let mut inserted_ids = Vec::with_capacity(fixtures.len());
    for (city_slug, src_path) in &fixtures {
        let storage_ref = Uuid::new_v4().to_string();
        let dest_dir = temp_uploads.join(city_slug).join("2026").join(&storage_ref);
        std::fs::create_dir_all(&dest_dir).unwrap();
        let fname = src_path.file_name().unwrap().to_string_lossy().to_string();
        std::fs::copy(src_path, dest_dir.join(&fname)).unwrap();

        let sub = menu_submissions::ActiveModel {
            city_slug: Set(city_slug.clone()),
            year: Set(2026),
            month: Set(10),
            notes: Set(Some(format!("matrix: {fname}"))),
            storage_ref: Set(Some(storage_ref)),
            status: Set(queue::STATUS_QUEUED.to_string()),
            doc_type: Set("unknown".to_string()),
            attempt_count: Set(0),
            ..Default::default()
        }
        .insert(&db)
        .await
        .expect("menu_submissions kaydı açılamadı");

        inserted_ids.push((sub.id, city_slug.clone(), fname));
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .unwrap();
    let gemini_key = std::env::var("GEMINI_API_KEY").ok();

    let t0 = Instant::now();
    let processed = process_submission_queue(&db, &client, gemini_key.as_deref())
        .await
        .expect("process_submission_queue hata verdi");
    let total_secs = t0.elapsed().as_secs_f32();

    println!(
        "\n=== 20 DOSYALIK İZOLE KEPCE_TEST MATRİSİ ({processed} işlendi, {total_secs:.1}s) ==="
    );
    let mut excel_approved = 0usize;
    let mut bad_request_errors = 0usize;

    for (id, city, fname) in &inserted_ids {
        let row = menu_submissions::Entity::find()
            .filter(menu_submissions::Column::Id.eq(*id))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        let diag = row.diagnostics.as_deref().unwrap_or("-");
        if diag.contains("400 Bad Request") || diag.contains("application/pdf gönderilemez") {
            bad_request_errors += 1;
        }
        if fname.ends_with(".xlsx") && row.status == queue::STATUS_APPROVED {
            excel_approved += 1;
        }
        println!(
            "  #{id:<3} | {city:<14} | {fname:<48} | {:<12} | {:<10} | {diag}",
            row.status, row.doc_type
        );
    }

    assert_no_legacy_quarantine_files(&temp_uploads);
    let _ = std::fs::remove_dir_all(&temp_uploads);

    if filter.is_none() {
        assert_eq!(excel_approved, 3, "3/3 Excel dosyası approved olmalıydı");
    }
    assert_eq!(
        bad_request_errors, 0,
        "Ham PDF / 400 Bad Request hatası oluşmamalıydı"
    );
}
