-- 0038_cleanup_legacy_schema.sql
-- Faz 1 veritabanı temizliği: artık kullanılmayan oturum meta verileri,
-- geçici token/fonksiyon kalıntıları, etkisiz RLS politikaları ve yedekli nickname indeksleri kaldırılır.

ALTER TABLE IF EXISTS user_sessions
    DROP COLUMN IF EXISTS ip_address,
    DROP COLUMN IF EXISTS user_agent;

DROP TABLE IF EXISTS used_tokens;

DROP FUNCTION IF EXISTS merge_or_rename_dish(TEXT[], TEXT);

DROP POLICY IF EXISTS "Public profiles are viewable by everyone" ON users;
DROP POLICY IF EXISTS "Users can update own profile" ON users;
DROP POLICY IF EXISTS "Comments are viewable by everyone" ON comments;
DROP POLICY IF EXISTS "Users can insert own comments" ON comments;
DROP POLICY IF EXISTS "Users can update own comments" ON comments;
DROP POLICY IF EXISTS "Users can delete own comments" ON comments;
DROP POLICY IF EXISTS "Users can view own favorites" ON user_favorites;
DROP POLICY IF EXISTS "Favorites are viewable by everyone" ON user_favorites;
DROP POLICY IF EXISTS "Users can manage own favorites" ON user_favorites;
DROP POLICY IF EXISTS "Users can view own pinned dishes" ON user_pinned_dishes;
DROP POLICY IF EXISTS "Pinned dishes are viewable by everyone" ON user_pinned_dishes;
DROP POLICY IF EXISTS "Users can manage own pinned dishes" ON user_pinned_dishes;
DROP POLICY IF EXISTS "Users can view own projects" ON projects;
DROP POLICY IF EXISTS "Users can manage own projects" ON projects;
DROP POLICY IF EXISTS "Users can view own api keys" ON api_keys;
DROP POLICY IF EXISTS "Users can manage own api keys" ON api_keys;

ALTER TABLE IF EXISTS users DISABLE ROW LEVEL SECURITY;
ALTER TABLE IF EXISTS comments DISABLE ROW LEVEL SECURITY;
ALTER TABLE IF EXISTS user_favorites DISABLE ROW LEVEL SECURITY;
ALTER TABLE IF EXISTS user_pinned_dishes DISABLE ROW LEVEL SECURITY;
ALTER TABLE IF EXISTS api_keys DISABLE ROW LEVEL SECURITY;
ALTER TABLE IF EXISTS projects DISABLE ROW LEVEL SECURITY;

-- Büyük/küçük harfe duyarsız tekillik idx_users_nickname_lower ile sağlanır;
-- eski RENAME kalıntısı ve birebir indeks kaldırılır.
ALTER TABLE users DROP CONSTRAINT IF EXISTS users_username_key;
DROP INDEX IF EXISTS idx_users_nickname;
