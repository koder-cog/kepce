#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests {
    use chrono::NaiveDate;
    use std::collections::HashMap;
    use worker::domain::models::MenuComponent;
    use worker::domain::models::MenuDatabase;
    use worker::pipeline::{
        DateOrderResolution, DateTokenOrder, ParseDiagnostics, SheetGrid, parse_date_with_order,
        parse_grid_with_order, resolve_file_date_order,
    };
    fn parse_grid(sheet: &SheetGrid, db: &mut MenuDatabase, file_name_hint: &str) {
        let resolution = resolve_file_date_order(std::slice::from_ref(sheet), file_name_hint);
        let mut diag = ParseDiagnostics::default();
        parse_grid_with_order(
            sheet,
            db,
            file_name_hint,
            resolution.order_or_default(),
            &mut diag,
        );
    }
    use worker::quality::takeaway::{TAKEAWAY_CACHE, parse_takeaway_menu};
    use worker::sources::kykyemek::{parse_kykyemek_html, parse_turkish_date};

    #[test]
    fn test_resolve_file_date_order_anchors() {
        // T1: Tabloda 15.06.2026 hücresi var -> p1 > 12 -> kesinlikle DayMonth
        let grid_standard = SheetGrid {
            name: "Menu".to_string(),
            rows: vec![vec![
                "01.06.2026".into(),
                "04.06.2026".into(),
                "15.06.2026".into(),
            ]],
        };
        assert_eq!(
            resolve_file_date_order(&[grid_standard], "dosya.xlsx"),
            DateOrderResolution::Resolved(DateTokenOrder::DayMonth)
        );

        // T1: Tabloda 06.15.2026 hücresi var -> p2 > 12 -> kesinlikle MonthDay
        let grid_inverted = SheetGrid {
            name: "Menu".to_string(),
            rows: vec![vec![
                "06.01.2026".into(),
                "06.04.2026".into(),
                "06.15.2026".into(),
            ]],
        };
        assert_eq!(
            resolve_file_date_order(&[grid_inverted], "dosya.xlsx"),
            DateOrderResolution::Resolved(DateTokenOrder::MonthDay)
        );
    }

    #[test]
    fn test_resolve_file_date_order_variance_without_anchors() {
        // T2: Tüm sayılar <= 12 (örn. ayın ilk 5 günü): p1 (1..=5) artıyor, p2 (6) sabit -> DayMonth
        let grid_small_dm = SheetGrid {
            name: "Menu".to_string(),
            rows: vec![vec![
                "01.06.2026".into(),
                "02.06.2026".into(),
                "03.06.2026".into(),
                "04.06.2026".into(),
            ]],
        };
        assert_eq!(
            resolve_file_date_order(&[grid_small_dm], "bilinmeyen.xlsx"),
            DateOrderResolution::Resolved(DateTokenOrder::DayMonth)
        );

        // T2 ters format: p1 (6) sabit, p2 (1..=4) artıyor -> MonthDay
        let grid_small_md = SheetGrid {
            name: "Menu".to_string(),
            rows: vec![vec![
                "06.01.2026".into(),
                "06.02.2026".into(),
                "06.03.2026".into(),
                "06.04.2026".into(),
            ]],
        };
        assert_eq!(
            resolve_file_date_order(&[grid_small_md], "bilinmeyen.xlsx"),
            DateOrderResolution::Resolved(DateTokenOrder::MonthDay)
        );
    }

    /// T1: hem p1 hem p2 için >12 çapa varsa ÇELİŞKİ (karantina sinyali).
    #[test]
    fn test_resolve_file_date_order_conflict_both_anchors() {
        let grid = SheetGrid {
            name: "Menu".to_string(),
            rows: vec![vec!["15.06.2026".into(), "06.20.2026".into()]],
        };
        assert!(matches!(
            resolve_file_date_order(&[grid], "dosya.xlsx"),
            DateOrderResolution::Conflict(_)
        ));
    }

    /// T2: hem p1 hem p2 çok değerliyse ÇELİŞKİ.
    #[test]
    fn test_resolve_file_date_order_conflict_both_varying() {
        let grid = SheetGrid {
            name: "Menu".to_string(),
            rows: vec![vec![
                "01.06.2026".into(),
                "02.07.2026".into(),
                "03.06.2026".into(),
                "04.08.2026".into(),
            ]],
        };
        assert!(matches!(
            resolve_file_date_order(&[grid], "dosya.xlsx"),
            DateOrderResolution::Conflict(_)
        ));
    }

    /// T3: tek tarih ve ipucu yoksa karar ZAYIF (WEAK_DATE_ORDER kuyruğa düşer).
    #[test]
    fn test_resolve_file_date_order_weak_single_date() {
        let grid = SheetGrid {
            name: "Menu".to_string(),
            rows: vec![vec!["05.04.2026".into()]],
        };
        assert_eq!(
            resolve_file_date_order(&[grid], "YENI_LISTE.xlsx"),
            DateOrderResolution::Weak(DateTokenOrder::DayMonth)
        );
    }

    /// T4: tek tarihli dosyada beyan edilen ay yalnızca bir okumayla uyuşuyorsa
    /// karar Resolved'a terfi eder.
    #[test]
    fn test_resolve_file_date_order_month_cross_validation() {
        let grid = SheetGrid {
            name: "Menu".to_string(),
            rows: vec![vec!["05.04.2026".into()]],
        };
        // Dosya adı Nisan: DMY okuması ay=4 (uyuşur), MDY okuması ay=5 (uyuşmaz)
        assert_eq!(
            resolve_file_date_order(std::slice::from_ref(&grid), "Nisan_2026_Menusu.xlsx"),
            DateOrderResolution::Resolved(DateTokenOrder::DayMonth)
        );
        // Dosya adı Mayıs: MDY okuması ay=5 (uyuşur), DMY ay=4 (uyuşmaz)
        assert_eq!(
            resolve_file_date_order(std::slice::from_ref(&grid), "Mayis_2026_Menusu.xlsx"),
            DateOrderResolution::Resolved(DateTokenOrder::MonthDay)
        );
        // Dosya adı Haziran: hiçbir okumayla uyuşmaz -> ÇELİŞKİ
        assert!(matches!(
            resolve_file_date_order(std::slice::from_ref(&grid), "Haziran_2026_Menusu.xlsx"),
            DateOrderResolution::Conflict(_)
        ));
    }

    /// T5: yıl asla takas edilmez; sayfa adındaki ay da çapraz doğrulamada kullanılır.
    #[test]
    fn test_resolve_file_date_order_uses_sheet_name_hint() {
        let grid = SheetGrid {
            name: "NİSAN AYI".to_string(),
            rows: vec![vec!["05.04.2026".into()]],
        };
        assert_eq!(
            resolve_file_date_order(&[grid], "isimsiz.xlsx"),
            DateOrderResolution::Resolved(DateTokenOrder::DayMonth)
        );
    }

    #[test]
    fn test_date_inference_ignores_manipulated_filename() {
        // Yanıltıcı dosya adı "Agustos_Menusu.xlsx" ama içerikte açıkça Haziran (06) tarihleri var
        let grid = SheetGrid {
            name: "AKSAM".to_string(),
            rows: vec![
                vec![
                    "01.06.2026".into(),
                    "04.06.2026".into(),
                    "20.06.2026".into(),
                ],
                vec![
                    "Mercimek Çorbası".into(),
                    "Ezogelin Çorbası".into(),
                    "Yayla Çorbası".into(),
                ],
            ],
        };
        let mut db = MenuDatabase::new();
        parse_grid(&grid, &mut db, "Agustos_Menusu.xlsx");

        // Ground truth (Haziran) baz alınmalı, dosya adındaki Ağustos tarihi ezmemeli
        assert!(db.contains_key("2026-06-01"));
        assert!(db.contains_key("2026-06-04"));
        assert!(db.contains_key("2026-06-20"));
        assert!(!db.contains_key("2026-08-01"));

        // parse_date_with_order doğrudan testleri
        assert_eq!(
            parse_date_with_order("04.06.2026", DateTokenOrder::DayMonth),
            Some("2026-06-04".to_string())
        );
        assert_eq!(
            parse_date_with_order("06.04.2026", DateTokenOrder::MonthDay),
            Some("2026-06-04".to_string())
        );
        // KRİTİK: sessiz takas KALDIRILDI (D-3d). Seçilen sırayla imkansız ay/gün
        // artık None döner; çağıran taraf bunu şüphe olarak kaydeder.
        assert_eq!(
            parse_date_with_order("15.06.2026", DateTokenOrder::MonthDay),
            None
        );
        // Takvimde olmayan gün de None döner (31 Nisan)
        assert_eq!(
            parse_date_with_order("31.04.2026", DateTokenOrder::DayMonth),
            None
        );
    }

    #[test]
    fn test_parse_grid_long_format() {
        // LLM üretimi "Tarih | Yemek | Gramaj" uzun formatı: tarih ve yemek
        // aynı satırda yatay dizilir (Nisan_2026_Kahvaltı_LLM.xlsx vakası).
        let grid = SheetGrid {
            name: "KAHVALTI".to_string(),
            rows: vec![
                vec!["Tarih".into(), "Yemek".into(), "Gramaj".into()],
                vec![
                    String::new(),
                    String::new(),
                    "01.04.2026".into(),
                    String::new(),
                    "Patates Kızartması".into(),
                    String::new(),
                ],
                vec![
                    String::new(),
                    String::new(),
                    "01.04.2026".into(),
                    String::new(),
                    "Haşlanmış Yumurta".into(),
                    "1 adet L boy".into(),
                ],
                vec![
                    String::new(),
                    String::new(),
                    "02.04.2026".into(),
                    String::new(),
                    "Kaşarlı Omlet".into(),
                    String::new(),
                ],
            ],
        };
        let mut db = MenuDatabase::new();
        parse_grid(&grid, &mut db, "Nisan_2026_Kahvaltı_LLM.xlsx");

        let day = db.get("2026-04-01").expect("01.04 günü bulunamadı");
        assert_eq!(day.normal.breakfast.len(), 2, "01.04 iki yemek içermeli");
        assert_eq!(
            day.normal.breakfast[0].alternatives[0].name,
            "Patates Kızartması"
        );
        assert_eq!(
            day.normal.breakfast[1].alternatives[0].name,
            "Haşlanmış Yumurta"
        );
        // Betimsel gramaj ("1 adet L boy") sayısal olmadığı için amount
        // alınmaz - wide formatındaki validate_numeric_value davranışıyla tutarlı.
        assert_eq!(day.normal.breakfast[1].alternatives[0].amount, None);

        let day2 = db.get("2026-04-02").expect("02.04 günü bulunamadı");
        assert_eq!(day2.normal.breakfast.len(), 1);
        assert_eq!(
            day2.normal.breakfast[0].alternatives[0].name,
            "Kaşarlı Omlet"
        );
    }

    #[test]
    fn test_parse_turkish_date() {
        assert_eq!(
            parse_turkish_date("14 Temmuz 2026 Salı"),
            Some(NaiveDate::from_ymd_opt(2026, 7, 14).unwrap())
        );
        assert_eq!(
            parse_turkish_date("1 Ocak 2025"),
            Some(NaiveDate::from_ymd_opt(2025, 1, 1).unwrap())
        );
        assert_eq!(
            parse_turkish_date("31 Aralık 2300 Cuma"),
            Some(NaiveDate::from_ymd_opt(2300, 12, 31).unwrap())
        );
        assert_eq!(parse_turkish_date("invalid date format"), None);
    }

    #[test]
    fn test_parse_kykyemek_html_basic() {
        let html = r#"
            <div class="cardStyle">
                <div class="card-header">
                    <span class="date">14 Temmuz 2026 Salı</span>
                </div>
                <div class="card-body">
                    <p>Mercimek Çorbası</p>
                    <p>Tavuk Döner / Pilav</p>
                    <p>Salata / Ayran</p>
                    <p>450 kcal</p>
                </div>
            </div>
        "#;

        let results = parse_kykyemek_html(html, "ankara", "dinner");
        assert_eq!(results.len(), 1);
        let menu = &results[0];
        assert_eq!(menu.date, NaiveDate::from_ymd_opt(2026, 7, 14).unwrap());

        // Assert dishes structure (splits by / and trims)
        assert_eq!(menu.dishes.len(), 3);
        assert_eq!(menu.dishes[0], vec!["Mercimek Çorbası"]);
        assert_eq!(menu.dishes[1], vec!["Tavuk Döner", "Pilav"]);
        assert_eq!(menu.dishes[2], vec!["Salata", "Ayran"]);
    }

    #[test]
    fn test_parse_takeaway_menu_cached() {
        // Pre-populate TAKEAWAY_CACHE to simulate loaded config
        let key = "eskisehir_dinner".to_string();
        let mut mock_slots = HashMap::new();
        mock_slots.insert(
            1,
            worker::quality::takeaway::TakeawayParsedPackage {
                name: "Al Götür 1".to_string(),
                slots: vec![
                    vec![MenuComponent::from("Ekmek Arası Köfte")],
                    vec![MenuComponent::from("Ayran")],
                ],
            },
        );
        mock_slots.insert(
            2,
            worker::quality::takeaway::TakeawayParsedPackage {
                name: "Al Götür 2".to_string(),
                slots: vec![
                    vec![MenuComponent::from("Ekmek Arası Tavuk")],
                    vec![MenuComponent::from("Meyve Suyu")],
                ],
            },
        );

        {
            let mut cache = TAKEAWAY_CACHE.write().unwrap();
            cache.insert(key, mock_slots);
        }

        // Test matching package 1
        let result = parse_takeaway_menu("Al Götür Paket 1", "eskisehir", "dinner");
        assert!(result.is_some());
        let packages = result.unwrap();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].0, "Al Götür 1");
        assert_eq!(
            packages[0].1,
            vec![
                vec![MenuComponent::from("Ekmek Arası Köfte")],
                vec![MenuComponent::from("Ayran")]
            ]
        );

        // Test matching both packages
        let result_both = parse_takeaway_menu("Al Götür 1 ve 2. Paketler", "eskisehir", "dinner");
        assert!(result_both.is_some());
        let packages_both = result_both.unwrap();
        assert_eq!(packages_both.len(), 2);
        assert_eq!(packages_both[0].0, "Al Götür 1");
        assert_eq!(packages_both[1].0, "Al Götür 2");
    }

    #[test]
    fn test_parse_takeaway_menu_city_integrity() {
        // İstanbul konfigürasyonundan gerçek paketleri okur
        let result_ist = parse_takeaway_menu("Al Götür 1", "istanbul", "breakfast");
        assert!(result_ist.is_some());
        let pkgs = result_ist.unwrap();
        assert_eq!(pkgs.len(), 1);
        assert_eq!(pkgs[0].0, "1. Soğuk Sandviç");
        assert!(!pkgs[0].1.is_empty());
        // Su kaleminin yalın ad ve gramaj ayrımını doğrula
        let has_clean_water = pkgs[0].1.iter().any(|slot| {
            slot.iter()
                .any(|c| c.name == "Su" && c.amount.as_deref() == Some("500 ml"))
        });
        assert!(
            has_clean_water,
            "Su kalemi yalın 'Su' ve '500 ml' gramajına sahip olmalı"
        );

        // Konfigürasyonu olmayan bir il (örn: Bayburt) için uydurma veri üretilmez (None döner)
        let result_bayburt = parse_takeaway_menu("Al Götür 1", "bayburt", "breakfast");
        assert!(result_bayburt.is_none());
    }

    #[test]
    fn test_parse_fast_menu_foods_html() {
        let sample_html = r#"
            <div class="pb-1">1 Adet Kaşarlı Soğuk Sandviç(Sandviç Ekmeği+70 G Kaşar)Veya 1 Adet Kaşarlı Salamlı Soğuk Sandviç(Sandviç Ekmeği+50 G Kaşar)</div>
            <div class="pb-1">1 Paket Süt(200 Ml)Veya 1 Paket Meyve Suyu(200 Ml)Veya 1 Paket Ayran(270-330 Ml)</div>
            <div class="pb-1">1 Adet Meyve(150-200 G)Veya 1 Paket Kek(En Az 35 G)</div>
            <div class="pb-1">1 Adet Çay</div>
            <div class="pb-1">1 Adet 500 Ml Su</div>
        "#;

        let slots = worker::quality::takeaway::parse_fast_menu_foods_html(sample_html);
        assert_eq!(slots.len(), 5);
        assert_eq!(slots[0].len(), 2);
        assert_eq!(slots[0][0].name, "1 Adet Kaşarlı Soğuk Sandviç");
        assert_eq!(
            slots[0][0].amount.as_deref(),
            Some("Sandviç Ekmeği+70 G Kaşar")
        );
        assert_eq!(slots[1].len(), 3);
        assert_eq!(slots[1][0].name, "1 Paket Süt");
        assert_eq!(slots[1][0].amount.as_deref(), Some("200 Ml"));
        assert_eq!(slots[3][0].name, "1 Adet Çay");
        assert_eq!(slots[3][0].amount, None);
    }

    #[test]
    fn test_parse_kykyemek_html_with_data_fastmenus() {
        let card_html = r#"
            <div class="card cardStyle">
                <p class="cardDate">3 Haziran 2026 Çarşamba</p>
                <div class="card-body">
                    <div>
                        <p>Peynirli Omlet</p>
                        <p>Kaşar Peyniri</p>
                        <p data-fastmenus='[{"id":"8f64a9ef","name":"Al Götür Menü 2"},{"id":"d03fe329","name":"Al Götür Menü 1"}]' onclick="showFastMenuGroup(this)">
                            Al Götür Menü
                        </p>
                    </div>
                </div>
            </div>
        "#;

        let parsed =
            worker::sources::kykyemek::parse_kykyemek_html(card_html, "istanbul", "breakfast");
        assert_eq!(parsed.len(), 1);
        let menu = &parsed[0];
        assert_eq!(menu.takeaways.len(), 2);
        assert!(
            menu.takeaways[0].0.contains("Gözleme")
                || menu.takeaways[0].0.contains("Al Götür 2")
                || menu.takeaways[0].0.contains("Al Götür Menü 2")
        );
        assert!(
            menu.takeaways[1].0.contains("Soğuk Sandviç")
                || menu.takeaways[1].0.contains("Al Götür 1")
                || menu.takeaways[1].0.contains("Al Götür Menü 1")
        );
    }

    #[test]
    fn test_extract_fastmenu_items() {
        let html = r#"
            <div class="card cardStyle">
                <p data-fastmenus='[{"id":"uuid-1","name":"Al Götür 1"},{"id":"uuid-2","name":"Al Götür 2"}]'></p>
            </div>
            <div class="card cardStyle">
                <p data-fastmenus='[{"id":"uuid-1","name":"Al Götür 1"}]'></p>
            </div>
        "#;

        let items = worker::sources::kykyemek::extract_fastmenu_items(html);
        assert_eq!(items.len(), 2);
        let ids: std::collections::HashSet<String> = items.into_iter().map(|(id, _)| id).collect();
        assert!(ids.contains("uuid-1"));
        assert!(ids.contains("uuid-2"));
    }

    #[test]
    fn test_parse_kykyemek_html_with_dynamic_fastmenu_cache() {
        let test_uuid = "dyn-uuid-test-123";
        let mock_slots = vec![
            vec![worker::domain::models::MenuComponent {
                name: "Özel Dinamik Börek".to_string(),
                amount: Some("1 Porsiyon".to_string()),
                calories: None,
                category: None,
            }],
            vec![worker::domain::models::MenuComponent {
                name: "Kutu Ayran".to_string(),
                amount: Some("300 ml".to_string()),
                calories: None,
                category: None,
            }],
        ];

        worker::quality::takeaway::insert_cached_fastmenu(
            test_uuid.to_string(),
            Some("Dinamik Paket 1".to_string()),
            mock_slots,
        );

        let card_html = format!(
            r#"
            <div class="card cardStyle">
                <p class="cardDate">18 Eylül 2026 Cuma</p>
                <div class="card-body">
                    <div>
                        <p>Mercimek Çorbası</p>
                        <p data-fastmenus='[{{"id":"{}","name":"Dinamik Paket 1"}}]' onclick="showFastMenuGroup(this)">
                            Al Götür Menü
                        </p>
                    </div>
                </div>
            </div>
            "#,
            test_uuid
        );

        let parsed =
            worker::sources::kykyemek::parse_kykyemek_html(&card_html, "trabzon", "breakfast");
        assert_eq!(parsed.len(), 1);
        let menu = &parsed[0];
        assert_eq!(menu.takeaways.len(), 1);
        assert_eq!(menu.takeaways[0].0, "Dinamik Paket 1");
        assert_eq!(menu.takeaways[0].1.len(), 2);
        assert_eq!(menu.takeaways[0].1[0][0].name, "Özel Dinamik Börek");
        assert_eq!(menu.takeaways[0].1[1][0].name, "Kutu Ayran");
    }

    #[test]
    fn test_parse_kykyemek_html_no_cache_no_static_config() {
        let card_html = r#"
            <div class="card cardStyle">
                <p class="cardDate">18 Eylül 2026 Cuma</p>
                <div class="card-body">
                    <div>
                        <p>Mercimek Çorbası</p>
                        <p data-fastmenus='[{"id":"non-cached-uuid","name":"Al Götür Menü 99"}]' onclick="showFastMenuGroup(this)">
                            Al Götür Menü
                        </p>
                    </div>
                </div>
            </div>
        "#;

        // "yozgat" için statik config yok, önbellek de yok -> uydurma veri üretilmemeli
        let parsed =
            worker::sources::kykyemek::parse_kykyemek_html(card_html, "yozgat", "breakfast");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].takeaways.len(), 0);
    }

    #[test]
    fn test_takeaway_persistent_json_cache_roundtrip() {
        let test_uuid = "unit-test-persist-uuid-42";
        let mock_slots = vec![vec![worker::domain::models::MenuComponent {
            name: "Özel Sandviç".to_string(),
            amount: Some("1 Adet".to_string()),
            calories: None,
            category: None,
        }]];

        worker::quality::takeaway::insert_cached_fastmenu(
            test_uuid.to_string(),
            Some("Persist Test Paketi".to_string()),
            mock_slots,
        );

        // 1. Slot okuması
        let cached_slots = worker::quality::takeaway::get_cached_fastmenu(test_uuid);
        assert!(cached_slots.is_some());
        assert_eq!(cached_slots.unwrap()[0][0].name, "Özel Sandviç");

        // 2. Detaylı öge okuması (isim + zaman)
        let cached_item = worker::quality::takeaway::get_cached_fastmenu_item(test_uuid);
        assert!(cached_item.is_some());
        let item = cached_item.unwrap();
        assert_eq!(item.name, Some("Persist Test Paketi".to_string()));
        assert!(item.updated_at.is_some());
    }

    #[test]
    fn test_split_outside_parens_independent_brackets() {
        let text = "Kuru Fasulye (Etli / Acılı) / Pirinç Pilavı [Tereyağlı / Sade] / Ayran";
        let parts = shared::domain::quality::normalizer::split_outside_parens(text, '/');
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], "Kuru Fasulye (Etli / Acılı)");
        assert_eq!(parts[1], "Pirinç Pilavı [Tereyağlı / Sade]");
        assert_eq!(parts[2], "Ayran");
    }

    #[test]
    fn test_parse_real_mayis_colyak_excel() {
        let path = "data/menuler/admin/bekleyen/istanbul/MAYIS_MENÜLERİ_GÜNCEL.xlsx";
        if !std::path::Path::new(path).exists() {
            return;
        }
        let mut db = worker::domain::models::MenuDatabase::new();
        let diag = worker::pipeline::l0_router::excel::parse_excel_with_diagnostics(path, &mut db)
            .unwrap();
        println!("Parse diag: {:?}", diag);
        println!("Total days: {}", db.len());

        let mut normal_b = 0;
        let mut normal_d = 0;
        let mut colyak_b = 0;
        let mut colyak_d = 0;

        for day in db.values() {
            if !day.normal.breakfast.is_empty() {
                normal_b += 1;
            }
            if !day.normal.dinner.is_empty() {
                normal_d += 1;
            }
            if !day.colyak.breakfast.is_empty() {
                colyak_b += 1;
            }
            if !day.colyak.dinner.is_empty() {
                colyak_d += 1;
            }
        }

        println!(
            "normal_b: {}, normal_d: {}, colyak_b: {}, colyak_d: {}",
            normal_b, normal_d, colyak_b, colyak_d
        );

        assert_eq!(db.len(), 31);
        assert_eq!(normal_b, 31);
        assert_eq!(normal_d, 31);
        assert_eq!(colyak_b, 31);
        assert_eq!(colyak_d, 31);

        // Örnek bir günün çölyak menüsü içeriğini kontrol et (örn: 2026-05-01)
        let may1 = db.get("2026-05-01").expect("2026-05-01 olmali");
        assert!(!may1.colyak.breakfast.is_empty());
        assert!(!may1.colyak.dinner.is_empty());

        let colyak_dinner_dishes: Vec<String> = may1
            .colyak
            .dinner
            .iter()
            .flat_map(|it| it.alternatives.iter().map(|c| c.name.clone()))
            .collect();
        println!("2026-05-01 Colyak Dinner: {:?}", colyak_dinner_dishes);
        assert!(!colyak_dinner_dishes.is_empty());
    }
}
