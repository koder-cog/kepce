//! VLM yapılandırılmış çıktı şemaları ve belge çıkarım istemleri.

use serde_json::json;

pub fn unified_document_response_schema() -> serde_json::Value {
    let alternative_schema = json!({
        "type": "object",
        "properties": {
            "name": {
                "type": "string",
                "description": "Name of the alternative dish."
            },
            "amount": {
                "type": "string",
                "description": "Portion size or weight for this alternative dish alone (e.g. '200 g')."
            },
            "calories": {
                "type": "string",
                "description": "Calories for this alternative dish alone if listed (e.g. '164 kcal')."
            }
        },
        "required": ["name"]
    });

    let item_schema = json!({
        "type": "object",
        "properties": {
            "name": {
                "type": "string",
                "description": "Name of the dish (e.g. 'Mercimek Çorbası')."
            },
            "amount": {
                "type": "string",
                "description": "Portion size or weight if listed (e.g. '200 gr', '1 adet')."
            },
            "calories": {
                "type": "string",
                "description": "Calories for this specific item if listed."
            },
            "alternatives": {
                "type": "array",
                "description": "Alternative dish choices for the same slot.",
                "items": alternative_schema
            }
        },
        "required": ["name"]
    });

    let day_schema = json!({
        "type": "object",
        "properties": {
            "date": {
                "type": "string",
                "pattern": "^\\d{4}-\\d{2}-\\d{2}$",
                "description": "Date in strict ISO 8601 YYYY-MM-DD format."
            },
            "date_raw": {
                "type": "string",
                "description": "The date EXACTLY as written in the source document, verbatim (e.g. '01.04.2026')."
            },
            "meal_type": {
                "type": "string",
                "description": "Meal type ('breakfast', 'dinner', 'lunch')."
            },
            "is_colyak": {
                "type": "boolean",
                "description": "True if this meal is specifically a Celiac (Çölyak / Glutensiz) diet menu, false otherwise."
            },
            "calories": {
                "type": "string",
                "description": "Calories for this day (e.g. '950 kcal')."
            },
            "takeaway": {
                "type": "string",
                "description": "Takeaway package name or id if specified."
            },
            "items": {
                "type": "array",
                "description": "Dishes served on this day.",
                "items": item_schema
            }
        },
        "required": ["date", "items"]
    });

    let pricing_item_schema = json!({
        "type": "object",
        "properties": {
            "meal_type": {
                "type": "string",
                "enum": ["breakfast", "dinner", "lunch"],
                "description": "'breakfast' for Kahvalti, 'dinner' for Aksam/Yemek, 'lunch' for Ogle"
            },
            "category_name": {
                "type": "string",
                "description": "Dish, product, or category name (e.g. 'ZEYTİN', 'KAŞARLI TOST', 'ÇORBA', 'PİLAV', 'ET DÖNER')"
            },
            "portion_amount": {
                "type": "string",
                "description": "Grammage or portion amount (e.g. '30 g', '100 g Kaşar', '150 g', '1 Porsiyon')"
            },
            "price": {
                "type": "number",
                "description": "Official ceiling price in Turkish Lira (e.g. 11.0, 65.0, 120.0)"
            }
        },
        "required": ["meal_type", "category_name", "price"]
    });

    let pricing_board_schema = json!({
        "type": "object",
        "description": "Official ceiling price and grammage board data. Include ONLY if official ceiling prices in TL are explicitly present in the source document. Do NOT include if source is a dining menu without monetary prices.",
        "properties": {
            "period_start": {
                "type": "string",
                "description": "Valid from date (YYYY-MM-DD), usually 'YYYY-09-01'."
            },
            "period_end": {
                "type": "string",
                "description": "Valid to date (YYYY-MM-DD), usually 'YYYY-08-31'."
            },
            "items": {
                "type": "array",
                "description": "All price items listed on the board.",
                "items": pricing_item_schema
            }
        },
        "required": ["items"]
    });

    let takeaway_item_schema = json!({
        "type": "object",
        "properties": {
            "dish_name": {
                "type": "string",
                "description": "Item or food choice (e.g. 'Kaşarlı Soğuk Sandviç', 'Ayran (300 ml)', 'Elma')"
            },
            "portion": {
                "type": "string",
                "description": "Portion override or size if specified (e.g. '100 g', '200 ml')"
            }
        },
        "required": ["dish_name"]
    });

    let takeaway_slot_schema = json!({
        "type": "object",
        "properties": {
            "slot_index": {
                "type": "integer",
                "description": "Slot index (1, 2, 3, 4, 5)"
            },
            "slot_title": {
                "type": "string",
                "description": "Slot description (e.g. 'Ana Sandviç', 'İçecek', 'Meyve/Tatlı', 'Çay / Su')"
            },
            "is_required": {
                "type": "boolean",
                "description": "Whether this slot is required."
            },
            "items": {
                "type": "array",
                "description": "Available choices for this slot.",
                "items": takeaway_item_schema
            }
        },
        "required": ["slot_index", "items"]
    });

    let takeaway_package_schema = json!({
        "type": "object",
        "properties": {
            "package_name": {
                "type": "string",
                "description": "Package name (e.g. 'Al Götür Menü 1', 'Al Götür Menü 2')"
            },
            "slots": {
                "type": "array",
                "description": "Selection slots in this package.",
                "items": takeaway_slot_schema
            }
        },
        "required": ["package_name", "slots"]
    });

    let takeaway_schedule_schema = json!({
        "type": "object",
        "properties": {
            "date": {
                "type": "string",
                "description": "Date in YYYY-MM-DD format."
            },
            "date_raw": {
                "type": "string",
                "description": "Original date text as printed on the table (e.g. '17.09.2026')."
            },
            "packages": {
                "type": "array",
                "description": "Takeaway package names or numbers served on this date (e.g. ['AL GÖTÜR MENÜ 1', 'AL GÖTÜR MENÜ 2']).",
                "items": { "type": "string" }
            },
            "note": {
                "type": "string",
                "description": "Optional note printed in that day's cell (e.g. 'MERCİMEK ÇORBA')."
            }
        },
        "required": ["date", "packages"]
    });

    let takeaway_schema = json!({
        "type": "object",
        "description": "Al Götür packages and choice slots. Include ONLY if takeaway packages are explicitly present in the source document. Do NOT include if source is a dining menu without takeaway packages.",
        "properties": {
            "packages": {
                "type": "array",
                "description": "List of takeaway packages.",
                "items": takeaway_package_schema
            },
            "daily_schedule": {
                "type": "array",
                "description": "If a calendar/date table on the same page lists which takeaway packages are served on each date, extract every dated cell here.",
                "items": takeaway_schedule_schema
            }
        },
        "required": ["packages"]
    });

    json!({
        "type": "object",
        "description": "Polymorphic schema for Turkish dining menus, price lists, and takeaway packages.",
        "properties": {
            "document_type": {
                "type": "string",
                "enum": ["daily_menu", "official_pricing", "takeaway_package", "compound"],
                "description": "Classification of the document."
            },
            "is_colyak": {
                "type": "boolean",
                "description": "True if the entire document is specifically a Celiac (Çölyak / Glutensiz) diet menu."
            },
            "city": {
                "type": "string",
                "description": "City name if identifiable (e.g. 'istanbul', 'ankara')."
            },
            "academic_year": {
                "type": "string",
                "description": "Academic year if mentioned (e.g. '2026-2027')."
            },
            "period": {
                "type": "string",
                "description": "Menu period or month-year (e.g. 'Ekim 2026')."
            },
            "days": {
                "type": "array",
                "description": "MANDATORY when document_type is 'daily_menu' or 'compound'. Must contain all calendar dates and meal rows found in the table. Must never be empty if a menu table is present.",
                "items": day_schema
            },
            "pricing_board": pricing_board_schema,
            "takeaway": takeaway_schema
        },
        "required": ["document_type"]
    })
}

pub const MENU_EXTRACTION_PROMPT: &str = "Bu KYK yurt menüsü belgesindeki tüm günleri, tarihleri, öğün türlerini (Kahvaltı -> breakfast, Akşam Yemeği -> dinner, Öğle -> lunch), yemek adlarını, gramajları, kalorileri ve alternatifleri eksiksiz çıkar.
- Belgede birden fazla öğün tablosu (ör. Kahvaltı ve Akşam Yemeği) varsa ilk tablodan sonra durma, tüm tabloları ayrı ayrı 'days' dizisine ekle.
- Her gün için 'date' alanını ISO 8601 (YYYY-MM-DD), 'date_raw' alanını ise belgede yazılı olduğu haliyle (ör. '01.04.2026') yaz. Gün ve ay sırasını değiştirme (Türkçe belgelerde GG.AA.YYYY).
- Aynı öğünde '/' veya 'veya' ile ayrılan alternatif yemeklerin ilkini ana alana, diğerlerini 'alternatives' dizisine kendi gramaj ve kalorileriyle koy. Garnitür ve soslar ana yemeğin parçasıdır, ayrı alternatif yapma.
- Gramaj sütunu boş olsa bile yemek adının içinde geçen miktarı (ör. 'Çeyrek Ekmek' -> amount: '1/4 adet', '500 ml Su' -> amount: '500 ml', '1 Bardak Çay' -> amount: '1 bardak') mutlaka 'amount' alanına aktar, asla silme.
- Ekmek hem satırda hem dipnotta geçiyorsa yalnızca bir kez ekle.
- Yalnızca istenen JSON şemasına uygun çıktı ver, görselde olmayan hiçbir şeyi ekleme.";

pub const UNIFIED_EXTRACTION_PROMPT: &str = "Bu KYK belgesini oku ve türünü belirle:
- 'daily_menu': Tarihli kahvaltı, öğle veya akşam yemeği tablosu (parasal TL fiyatı yoksa her zaman daily_menu seç).
- 'official_pricing': TL cinsinden resmi kantin tavan fiyat ve gramaj listesi.
- 'takeaway_package': Al Götür paket ve seçim yuvaları listesi.
- 'compound': Aynı belgede birden fazla tür (ör. aylık menü + al götür veya fiyat listesi).

Kurallar:
1. daily_menu: Tablodaki tüm günleri atlamadan 'days' dizisine çıkar ({\"date\":\"YYYY-MM-DD\",\"date_raw\":\"GG.AA.YYYY\",\"meal_type\":\"breakfast|dinner|lunch\",\"items\":[{\"name\":\"...\",\"amount\":\"...\",\"calories\":\"...\"}]}). Gramaj sütunu boş olsa bile yemek adında geçen miktarı (ör. 'Çeyrek Ekmek' -> amount: '1/4 adet', '500 ml Su' -> amount: '500 ml') mutlaka 'amount' alanına yaz, asla atma. Belgede yoksa 'takeaway' veya 'pricing_board' ekleme.
2. official_pricing: Her satırı 'pricing_board.items' içine (meal_type, category_name, portion_amount, TL cinsinden sayısal price) çıkar. 'days' veya 'takeaway' ekleme.
3. takeaway_package: Her paketi 'takeaway.packages' içine (package_name, slots: slot_index, slot_title, is_required, items) çıkar. Tarihli yemek tablosunu asla takeaway_package yapma.
4. compound: Mevcut tüm blokları ilgili alanlara birlikte çıkar.
5. Yalnızca geçerli JSON döndür, görselde olmayan hiçbir şeyi ekleme.";

pub const TABLE_GRID_EXTRACTION_PROMPT: &str = "Bu menü tablosunu CSV formatına dönüştür.
Sütunlar: Tarih,Gün,Yemek / Ürün,Gramaj,Enerji
Kurallar:
1. Her yemek kalemini kendi satırında göster.
2. Tablodaki tüm günleri (1'den 31'e kadar) eksiksiz aktar.
3. Varsa tablonun altındaki dipnot ve idari kuralları en sona ekle.
4. Sadece CSV tablosunu sun.";

pub const TAGGED_GRID_EXTRACTION_PROMPT: &str = r#"Bu sayfadaki menü, paket veya fiyat tablosunu yapılandırılmış etiketli metin blokları olarak aktar.

1. Sayfanın en başına belge türünü belirten tek satırlık başlık koy:
   [BELGE_TURU: AKŞAM] veya [BELGE_TURU: KAHVALTI] veya [BELGE_TURU: AL_GÖTÜR] veya [BELGE_TURU: FIYAT_LISTESI]

2. Standart menü tablosu varsa [TABLO] bloğu altına CSV formatında yaz:
   [TABLO]
   Tarih,Gün,Öğün,Yemek / Ürün,Gramaj,Kalori / Enerji,Günlük Toplam Kalori
   - Tablodaki her bir yemek/ürün satırını ayrı satır olarak yaz.
   - Alternatifli yemekleri varsa '/' ile veya 'veya' ile ayrıldığı gibi yaz.
   - Yemeklerin kendi gramaj ve kalorisi varsa Gramaj ve Kalori sütununa yaz.
   - Günlük toplam kalori belirtilmişse (ör. 1178 kcal) Günlük Toplam Kalori sütununa yaz.

3. Al götür / paket menü tanımları (Paket reçeteleri / Menü 1-4 vb.) varsa [PAKETLER] bloğu altına yaz:
   [PAKETLER]
   Paket No / Adı: ...
   İçerik / Yuvalar:
   - 1. Ürün / Seçenekler: ... (Gramaj)
   - 2. Ürün / Seçenekler: ... (Gramaj)

4. Paket menünün takvim dağılımı (hangi gün hangi paket verilecek) varsa [TAKVİM] bloğu altına CSV olarak yaz:
   [TAKVİM]
   Tarih,Gün,Paket Adı / No,Ekstralar / Notlar

5. Sayfada yer alan dipnotlar, idari kurallar, piknik paket veya diyet notları varsa [DIPNOTLAR] bloğu altına yaz:
   [DIPNOTLAR]
   - ...

Kurallar:
- Sadece bu etiketli blokları ([BELGE_TURU], [TABLO], [PAKETLER], [TAKVİM], [DIPNOTLAR]) kullan.
- Sohbet veya açıklama metni ekleme."#;

pub fn build_csv_to_menu_prompt(csv_content: &str) -> String {
    format!(
        r#"Aşağıdaki menü CSV tablosunu belirtilen JSON şemasına dönüştür.

CSV Verisi:
```csv
{}
```

Kurallar:
1. Her günü 'days' dizisinde ISO formatında (YYYY-MM-DD) tarih, date_raw, meal_type ve o güne ait yemek kalemleri ('items': name, amount, calories, alternatives) ile listele. Tablodaki tüm günleri eksiksiz aktar, hiçbir günü atlama.
2. Belge kahvaltı menüsü ise meal_type='breakfast', akşam yemeği ise meal_type='dinner' yap.
3. Varsa dipnotlardaki alternatif kurallarını (örn. tulum peynirine alternatif beyaz peynir) ilgili günün yemek kalemlerine alternatif olarak ekle.
4. Sadece JSON çıktısı ver."#,
        csv_content
    )
}

pub fn build_tagged_grid_to_payload_prompt(grid_content: &str) -> String {
    format!(
        r#"Aşağıdaki yapılandırılmış etiketli menü/fiyat verisini belirtilen JSON şemasına dönüştür.

Girdi Verisi:
```text
{}
```

Kurallar:
1. Belge Türü Tespiti (document_type):
   - Girdide [TABLO] bloğu varsa ve parasal fiyat içermeyen yemek listesi ise document_type KESİNLİKLE 'daily_menu' (veya paketler de varsa 'compound') olmalıdır.
   - Eğer sadece paket/al götür reçeteleri varsa 'takeaway_package'.
   - Eğer fiyat listesi / gramaj panosu ise 'official_pricing'.

2. Günlük Menü Zorunluluğu (days dizisi - KRİTİK):
   - document_type 'daily_menu' veya 'compound' ise 'days' dizisi KESİNLİKLE ZORUNLUDUR. ASLA boş dizi [] veya null bırakılamaz.
   - Tablodaki TÜM günleri (1. günden son güne kadar, 30/31 gün) eksiksiz olarak 'days' dizisine aktaracaksın. Herhangi bir günü veya satırı atlamak kesinlikle yasaktır.
   - Her günü ISO 8601 YYYY-MM-DD formatında 'date', kaynak metindeki haliyle 'date_raw' ve 'meal_type' ('breakfast' / 'dinner' / 'lunch') ile aktar.
   - Tabloda veya dipnotta o güne ait günlük toplam kalori varsa 'calories' alanına yaz (ör. '1178 kcal').
   - Her yemek kalemini 'items' dizisinde: 'name', 'amount' (gramaj), 'calories' (yemek kalorisi) olarak ayıkla.
   - Alternatif seçenekler varsa (örn. Çorba alternatifi veya Meyve/Tatlı alternatifi) 'alternatives' dizisine ekle.

3. Olmayan Alanları Dahil Etmeme (Negatif Kısıt):
   - Girdide al götür / paket reçetesi yoksa 'takeaway' alanını JSON çıktısına HİÇ EKLEME (boş nesne veya boş dizi olarak dahi koyma).
   - Girdide parasal tavan fiyat listesi yoksa 'pricing_board' alanını JSON çıktısına HİÇ EKLEME.

4. Sadece JSON formatında çıktı ver."#,
        grid_content
    )
}

pub fn daily_menu_table_response_schema() -> serde_json::Value {
    let item_schema = json!({
        "type": "object",
        "properties": {
            "name": {
                "type": "string",
                "description": "Standardized Turkish name of the food item."
            },
            "amount": {
                "type": "string",
                "description": "Portion size or grammage if explicitly present in table (e.g. '250 g', '1 Adet')."
            },
            "calories": {
                "type": "string",
                "description": "Calories if explicitly present in table (e.g. '350 kcal', '120-160')."
            },
            "alternatives": {
                "type": "array",
                "description": "List of alternative options if this dish offers choices (e.g. 'Tavuk Sote / Kuru Fasulye').",
                "items": { "type": "string" }
            }
        },
        "required": ["name"]
    });

    let day_schema = json!({
        "type": "object",
        "properties": {
            "date": {
                "type": "string",
                "description": "Strict ISO 8601 date string (YYYY-MM-DD)."
            },
            "date_raw": {
                "type": "string",
                "description": "Verbatim date text as written in the source table (e.g. '01.09.2026')."
            },
            "meal_type": {
                "type": "string",
                "enum": ["breakfast", "dinner", "lunch"],
                "description": "'breakfast' for Kahvalti, 'dinner' for Aksam/Yemek, 'lunch' for Ogle."
            },
            "items": {
                "type": "array",
                "description": "Dishes served on this day.",
                "items": item_schema
            }
        },
        "required": ["date", "items"]
    });

    json!({
        "type": "object",
        "description": "Schema for daily menu table extraction.",
        "properties": {
            "document_type": {
                "type": "string",
                "enum": ["daily_menu"]
            },
            "period": {
                "type": "string",
                "description": "Period or month name if present (e.g. 'Eylül 2026')."
            },
            "is_colyak": {
                "type": "boolean",
                "description": "True only if this is specifically a Celiac/Glutensiz menu."
            },
            "days": {
                "type": "array",
                "description": "Every single row of daily meals extracted from the CSV table.",
                "items": day_schema
            }
        },
        "required": ["document_type", "days"]
    })
}

pub fn visual_gate_response_schema() -> serde_json::Value {
    json!({
        "type": "object",
        "properties": {
            "is_relevant": {
                "type": "boolean",
                "description": "True only for an actual dormitory/cafeteria multi-day menu table, takeaway package list (al gotur), or official food pricing board. False for app screenshots, promotional banners, ads, memes, or single-dish photos."
            },
            "document_type": {
                "type": "string",
                "enum": ["daily_menu", "takeaway", "official_pricing", "unrelated"]
            },
            "reason": {
                "type": "string",
                "description": "Short 1-sentence Turkish explanation of why the image was classified this way."
            }
        },
        "required": ["is_relevant", "document_type", "reason"]
    })
}

/// Ön kapının tespit ettiği belge türüne özel daraltılmış ve zorunlu alanlı JSON şeması üretir.
///
/// Birleşik şemada `days`/`pricing_board`/`takeaway` isteğe bağlı kaldığı için model
/// bazen `days` alanını tamamen atlayabiliyor; türe özel şema bunu dilbilgisi düzeyinde engeller.
pub fn focused_response_schema_for_gate(doc_type: &str) -> serde_json::Value {
    let mut full = unified_document_response_schema();
    let Some(props) = full.get_mut("properties").and_then(|p| p.as_object_mut()) else {
        return full;
    };

    match doc_type.trim().to_lowercase().as_str() {
        "daily_menu" => {
            let days = props
                .remove("days")
                .unwrap_or_else(|| json!({"type": "array"}));
            json!({
                "type": "object",
                "properties": {
                    "document_type": { "type": "string", "enum": ["daily_menu"] },
                    "is_colyak": props.remove("is_colyak").unwrap_or_else(|| json!({"type": "boolean"})),
                    "city": props.remove("city").unwrap_or_else(|| json!({"type": "string"})),
                    "period": props.remove("period").unwrap_or_else(|| json!({"type": "string"})),
                    "days": days
                },
                "required": ["document_type", "days"]
            })
        }
        "official_pricing" => {
            let pricing = props
                .remove("pricing_board")
                .unwrap_or_else(|| json!({"type": "object"}));
            json!({
                "type": "object",
                "properties": {
                    "document_type": { "type": "string", "enum": ["official_pricing"] },
                    "city": props.remove("city").unwrap_or_else(|| json!({"type": "string"})),
                    "academic_year": props.remove("academic_year").unwrap_or_else(|| json!({"type": "string"})),
                    "period": props.remove("period").unwrap_or_else(|| json!({"type": "string"})),
                    "pricing_board": pricing
                },
                "required": ["document_type", "pricing_board"]
            })
        }
        "takeaway" | "takeaway_package" => {
            let takeaway = props
                .remove("takeaway")
                .unwrap_or_else(|| json!({"type": "object"}));
            json!({
                "type": "object",
                "properties": {
                    "document_type": { "type": "string", "enum": ["takeaway_package"] },
                    "city": props.remove("city").unwrap_or_else(|| json!({"type": "string"})),
                    "academic_year": props.remove("academic_year").unwrap_or_else(|| json!({"type": "string"})),
                    "period": props.remove("period").unwrap_or_else(|| json!({"type": "string"})),
                    "takeaway": takeaway
                },
                "required": ["document_type", "takeaway"]
            })
        }
        _ => unified_document_response_schema(),
    }
}
