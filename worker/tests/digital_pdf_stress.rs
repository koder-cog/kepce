//! Dijital PDF (L0 hızlı yol) gerçek + sentetik 'insanlık hali' doğrulama testi.
//!
//! Çalıştırma:
//! PDFIUM_LIB_PATH=.scratch/lib/pdfium/lib/libpdfium.so \
//! cargo test -p worker --test digital_pdf_stress -- --ignored --nocapture

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use worker::domain::models::MenuDatabase;
use worker::pipeline::l0_router::digital_pdf::parse_digital_pdf_with_diagnostics;
use worker::pipeline::l0_router::excel::parse_excel_with_diagnostics;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn summarize_db(db: &MenuDatabase) -> (usize, usize, usize) {
    let mut days = 0usize;
    let mut breakfasts = 0usize;
    let mut dinners = 0usize;
    for day in db.values() {
        let has_b = !day.normal.breakfast.is_empty();
        let has_d = !day.normal.dinner.is_empty();
        if has_b || has_d {
            days += 1;
        }
        if has_b {
            breakfasts += 1;
        }
        if has_d {
            dinners += 1;
        }
    }
    (days, breakfasts, dinners)
}

#[test]
#[ignore = "Yerel .scratch/lib/pdfium/lib/libpdfium.so ve test PDF'leri gerektirir"]
fn verify_scanned_pdfs_fall_through_to_vision() {
    let root = workspace_root();
    let inputs = root.join(".scratch/parsing-test-20261031/inputs/menuler/bekleyen");

    // Depodaki 6 gerçek PDF'in tamamı gömülü metin içermeyen (taranmış/görsel) PDF'tir;
    // L0 dijital PDF çıkarıcı bunları <50ms'de tanıyıp Ok(None) ile L1 görsel hatta devretmelidir.
    let image_only_pdfs = [
        "istanbul/Ekim_2026_Menuler.pdf",
        "istanbul/Nisan_2026_Akşam_Yemeği.pdf",
        "istanbul/Nisan_2026_Kahvaltı.pdf",
        "bursa/menu_bursa.pdf",
        "erzincan/20261003_141633_CCF_000290.pdf",
        "erzincan/20261003_153616_CCF_000292.pdf",
    ];
    println!("\n=== METİNSİZ / TARANMIŞ PDF'LER (L1'E DÜŞMELİ) ===");
    for rel in image_only_pdfs {
        let path = inputs.join(rel);
        let mut db = MenuDatabase::new();
        let t0 = Instant::now();
        let res = parse_digital_pdf_with_diagnostics(&path, &mut db)
            .unwrap_or_else(|e| panic!("{rel} hata: {e:#}"));
        let elapsed_ms = t0.elapsed().as_millis();
        println!(
            "  {rel:<42} | {elapsed_ms:>4} ms | digital_hit={}",
            res.is_some()
        );
        assert!(
            res.is_none(),
            "{rel} metinsiz PDF olmasına rağmen L0'da çözüldü"
        );
    }
}

#[test]
#[ignore = "Yerel libpdfium.so ve generate_digital_pdf_stress.py çıktıları gerektirir"]
fn verify_synthetic_human_imperfect_digital_pdfs() {
    let root = workspace_root();
    let inputs = root.join(".scratch/parsing-test-20261031/inputs/menuler/bekleyen/istanbul");
    let stress_dir = root.join(".scratch/digital-pdf-stress/pdfs");

    let sources = [
        ("haziran", "Haziran_Ayı_Kahvaltı-Akşam_Yemek_Menüleri.xlsx"),
        ("mayis", "MAYIS_MENÜLERİ_GÜNCEL.xlsx"),
        ("mart", "Son Hali -MART AYI KAHVALTI VE AKSAM YEMEGI.xlsx"),
    ];
    let modes = [
        "clean_1to1",
        "portrait_overflow",
        "narrow_wrap",
        "header_notes",
        "ebys_signature",
        "scaled_margins",
    ];

    println!("\n=== SENTETİK 'İNSANLIK HALİ' DİJİTAL PDF STRES TESTİ ===");
    let mut failures = Vec::new();

    for (short, xlsx_name) in sources {
        let xlsx_path = inputs.join(xlsx_name);
        let mut gt = MenuDatabase::new();
        parse_excel_with_diagnostics(xlsx_path.to_str().unwrap(), &mut gt)
            .unwrap_or_else(|e| panic!("XLSX altın gerçek hatası ({xlsx_name}): {e:#}"));
        let (gt_days, gt_b, gt_d) = summarize_db(&gt);
        let gt_keys: BTreeSet<String> = gt.keys().cloned().collect();
        println!("\n[ALTIN GERÇEK] {short} ({xlsx_name}): gün={gt_days} (K:{gt_b}, A:{gt_d})");

        for mode in modes {
            let pdf_path = stress_dir.join(format!("{short}_{mode}.pdf"));
            assert!(
                pdf_path.exists(),
                "Eksik sentetik PDF: {}",
                pdf_path.display()
            );

            let mut db = MenuDatabase::new();
            let t0 = Instant::now();
            let res = parse_digital_pdf_with_diagnostics(&pdf_path, &mut db)
                .unwrap_or_else(|e| panic!("{short}_{mode}.pdf hata: {e:#}"));
            let elapsed_ms = t0.elapsed().as_millis();
            let (days, b, d) = summarize_db(&db);
            let pdf_keys: BTreeSet<String> = db.keys().cloned().collect();
            let matched = gt_keys.intersection(&pdf_keys).count();
            let recall_pct = if gt_keys.is_empty() {
                0.0
            } else {
                (matched as f64 / gt_keys.len() as f64) * 100.0
            };

            println!(
                "  {mode:<18} | {elapsed_ms:>4} ms | gün={days:>2}/{gt_days:<2} (K:{b:>2}/{gt_b:<2}, A:{d:>2}/{gt_d:<2}) | eşleşme={recall_pct:>5.1}% | order={:?}",
                res.as_ref().and_then(|x| x.date_order.as_ref())
            );

            if res.is_none() || recall_pct < 85.0 {
                failures.push(format!(
                    "{short}_{mode}: eşleşme={recall_pct:.1}% ({days}/{gt_days} gün)"
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "Başarısız dijital PDF senaryoları:\n{}",
        failures.join("\n")
    );
}
