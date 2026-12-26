-- ==============================================================================
-- KEPÇE VERİTABANI DOKÜMANTASYONU: 03_MENUS (Menüler, Yemek Eşleştirmeleri ve Fiyatlandırma)
-- ==============================================================================
-- Bu dosya KYK yurtlarının günlük tabldot menülerini, servis yuvalarını,
-- menü değişiklik geçmişini, kullanıcı menü gönderimlerini ve dinamik fiyat
-- dönemlerini tanımlar.
-- ==============================================================================

-- 1. Tipler ve Numaralandırmalar (Enums)
CREATE TYPE meal_type_enum AS ENUM ('breakfast', 'lunch', 'dinner');
CREATE TYPE menu_status_enum AS ENUM ('pending', 'approved', 'rejected');

-- 2. Günlük Menüler (Daily Menus)
CREATE TABLE menus (
    id SERIAL PRIMARY KEY,
    city_id INTEGER NOT NULL REFERENCES cities(id) ON DELETE CASCADE,
    serve_date DATE NOT NULL,
    meal_type meal_type_enum NOT NULL,
    merkle_root VARCHAR(64),
    previous_hash VARCHAR(64),
    source_type VARCHAR(50) DEFAULT 'unknown',
    submitted_by UUID REFERENCES users(id) ON DELETE SET NULL,
    status menu_status_enum NOT NULL DEFAULT 'pending',
    bot_commentary TEXT,
    notice TEXT,
    calorie_range_min INTEGER,
    calorie_range_max INTEGER,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(city_id, serve_date, meal_type)
);

-- 3. Menü Tabakları / Yuvaları (Menu Dishes - Slots & Packages)
CREATE TABLE menu_dishes (
    id SERIAL PRIMARY KEY,
    menu_id INTEGER NOT NULL REFERENCES menus(id) ON DELETE CASCADE,
    dish_alias_id INTEGER NOT NULL REFERENCES dish_aliases(id) ON DELETE RESTRICT,
    order_index INTEGER NOT NULL DEFAULT 0,
    is_alternative BOOLEAN NOT NULL DEFAULT false,
    package_name VARCHAR(50) NOT NULL DEFAULT 'NORMAL',
    amount VARCHAR(100),
    calories INTEGER,
    price NUMERIC(10, 2) DEFAULT NULL,
    UNIQUE(menu_id, dish_alias_id, package_name)
);

-- 4. Menü Değişiklik ve Kaynak Geçmişi (Audit / History Log)
CREATE TABLE menu_history (
    id SERIAL PRIMARY KEY,
    city_id INTEGER NOT NULL REFERENCES cities(id) ON DELETE CASCADE,
    serve_date DATE NOT NULL,
    meal_type VARCHAR(50) NOT NULL,
    source_type VARCHAR(50) NOT NULL,
    submitted_by UUID REFERENCES users(id) ON DELETE SET NULL,
    dishes_payload JSONB NOT NULL,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

-- 5. Topluluk Menü Başvuruları (User Menu Submissions)
CREATE TABLE menu_submissions (
    id SERIAL PRIMARY KEY,
    user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    city_slug VARCHAR(255) NOT NULL REFERENCES cities(slug) ON DELETE CASCADE,
    year INTEGER NOT NULL,
    month INTEGER NOT NULL,
    notes TEXT,
    storage_ref TEXT,
    status VARCHAR(50) NOT NULL DEFAULT 'queued',
    doc_type TEXT NOT NULL DEFAULT 'unknown',
    draft_payload JSONB,
    diagnostics TEXT,
    file_sha256 TEXT,
    attempt_count INTEGER NOT NULL DEFAULT 0,
    retry_after TIMESTAMPTZ,
    reject_kind TEXT,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

-- 6. Fiyatlandırma Dönemleri (Pricing Periods - Şehir / Tarih Bazlı)
CREATE TABLE pricing_periods (
    id SERIAL PRIMARY KEY,
    city_slug VARCHAR(255) NOT NULL REFERENCES cities(slug) ON DELETE CASCADE,
    period_start DATE NOT NULL,
    period_end DATE NOT NULL,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

-- 7. Kategori Bazlı Öğün Fiyatları (Meal Category Prices)
CREATE TABLE meal_category_prices (
    id SERIAL PRIMARY KEY,
    pricing_period_id INTEGER NOT NULL REFERENCES pricing_periods(id) ON DELETE CASCADE,
    meal_type VARCHAR(20) NOT NULL,
    category_name VARCHAR(100) NOT NULL,
    portion_amount VARCHAR(100),
    price NUMERIC(10, 2) NOT NULL,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

-- 8. Al Götür Paket ve Slot Şeması (Takeaway Packages)
CREATE TABLE takeaway_packages (
    id SERIAL PRIMARY KEY,
    city_slug VARCHAR(255) NOT NULL REFERENCES cities(slug) ON DELETE CASCADE,
    package_name VARCHAR(255) NOT NULL,
    academic_year VARCHAR(50) NOT NULL DEFAULT '2026-2027',
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(city_slug, package_name, academic_year)
);

CREATE TABLE takeaway_slots (
    id SERIAL PRIMARY KEY,
    package_id INTEGER NOT NULL REFERENCES takeaway_packages(id) ON DELETE CASCADE,
    slot_index INTEGER NOT NULL,
    slot_title VARCHAR(255),
    is_required BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(package_id, slot_index)
);

CREATE TABLE takeaway_slot_items (
    id SERIAL PRIMARY KEY,
    slot_id INTEGER NOT NULL REFERENCES takeaway_slots(id) ON DELETE CASCADE,
    dish_id INTEGER NOT NULL REFERENCES dishes(id) ON DELETE CASCADE,
    portion_override VARCHAR(255),
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(slot_id, dish_id)
);
