-- ==============================================================================
-- KEPÇE VERİTABANI DOKÜMANTASYONU: 02_IDENTITY (Kullanıcı, Yetki ve Oturumlar)
-- ==============================================================================
-- Bu dosya kullanıcı kimlik doğrulama, oturum yönetimi, kullanıcı tercihleri
-- ve rozet/başarım tablolarını tanımlar.
-- ==============================================================================

-- 1. Tipler ve Numaralandırmalar (Enums)
CREATE TYPE user_role_enum AS ENUM ('user', 'admin', 'system_bot');
CREATE TYPE account_status_enum AS ENUM ('active', 'suspended', 'banned');

-- 2. Kullanıcılar (Users)
CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    nickname VARCHAR(50) NOT NULL UNIQUE,
    password_hash VARCHAR(255) NOT NULL,
    recovery_key_hash VARCHAR(255),
    role user_role_enum NOT NULL DEFAULT 'user',
    account_status account_status_enum NOT NULL DEFAULT 'active',
    karma_score INTEGER NOT NULL DEFAULT 0,
    is_verified BOOLEAN NOT NULL DEFAULT false,
    avatar_url VARCHAR(512),
    default_city_slug VARCHAR(255) REFERENCES cities(slug) ON DELETE SET NULL,
    level INTEGER NOT NULL DEFAULT 1,
    level_progress INTEGER NOT NULL DEFAULT 0,
    token_version INTEGER NOT NULL DEFAULT 0,
    opt_out_statistics BOOLEAN NOT NULL DEFAULT false,
    pinned_badges VARCHAR(50)[] DEFAULT '{}',
    notif_replies BOOLEAN NOT NULL DEFAULT true,
    notif_interactions BOOLEAN NOT NULL DEFAULT true,
    notif_system BOOLEAN NOT NULL DEFAULT true,
    notif_breakfast_enabled BOOLEAN NOT NULL DEFAULT true,
    notif_breakfast_time VARCHAR(5) NOT NULL DEFAULT '07:30',
    notif_dinner_enabled BOOLEAN NOT NULL DEFAULT true,
    notif_dinner_time VARCHAR(5) NOT NULL DEFAULT '17:00',
    report_trust NUMERIC(5,2) NOT NULL DEFAULT 1.0,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

-- 3. Kullanıcı Oturumları (User Sessions - Stateful Refresh/Auth)
CREATE TABLE user_sessions (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    subnet_hash VARCHAR(64),
    last_used_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

-- 4. Kullanıcı Favori Yemekleri (User Favorites)
CREATE TABLE user_favorites (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    dish_id INTEGER NOT NULL REFERENCES dishes(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, dish_id)
);

-- 6. Sabitlenmiş Yemekler (User Pinned Dishes)
CREATE TABLE user_pinned_dishes (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    dish_id INTEGER NOT NULL REFERENCES dishes(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, dish_id)
);

-- 7. Engellenen Kullanıcılar (User Blocks)
CREATE TABLE user_blocks (
    blocker_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    blocked_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (blocker_id, blocked_id)
);

-- 8. Kullanıcı Uyarıları (User Warnings)
CREATE TABLE user_warnings (
    id SERIAL PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    message TEXT NOT NULL,
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

-- 9. Rozetler (Badges)
CREATE TABLE badges (
    id SERIAL PRIMARY KEY,
    name VARCHAR(100) NOT NULL UNIQUE,
    slug VARCHAR(100) UNIQUE,
    description TEXT,
    category VARCHAR(50) NOT NULL DEFAULT 'general',
    karma_reward INTEGER NOT NULL DEFAULT 0,
    icon VARCHAR(100) NOT NULL DEFAULT 'badge',
    tier VARCHAR(20) NOT NULL DEFAULT 'other',
    is_hidden BOOLEAN NOT NULL DEFAULT false,
    is_repeatable BOOLEAN NOT NULL DEFAULT false,
    icon_url VARCHAR(255),
    created_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP
);

-- 9. Kullanıcı Rozetleri (User Badges)
CREATE TABLE user_badges (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    badge_id INTEGER NOT NULL REFERENCES badges(id) ON DELETE CASCADE,
    count INTEGER NOT NULL DEFAULT 1,
    awarded_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, badge_id)
);
