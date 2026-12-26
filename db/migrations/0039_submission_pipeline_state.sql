-- 0039_submission_pipeline_state.sql
-- Tek PostgreSQL kuyruğu ve taslak (draft_payload) modeli.
-- Disk karantinası (_karantina/ + .meta.json) yerine tüm yaşam döngüsü
-- menu_submissions satırında yürür; kısmi/şüpheli çıktılar canlı menus tablosunu
-- ezmeden draft_payload JSONB alanında onay bekler.

ALTER TABLE menu_submissions
    ADD COLUMN IF NOT EXISTS doc_type TEXT NOT NULL DEFAULT 'unknown',
    ADD COLUMN IF NOT EXISTS draft_payload JSONB,
    ADD COLUMN IF NOT EXISTS diagnostics TEXT,
    ADD COLUMN IF NOT EXISTS file_sha256 TEXT,
    ADD COLUMN IF NOT EXISTS attempt_count INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS retry_after TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS reject_kind TEXT;

CREATE INDEX IF NOT EXISTS idx_menu_submissions_queue
    ON menu_submissions (status, retry_after, created_at);

CREATE INDEX IF NOT EXISTS idx_menu_submissions_sha256
    ON menu_submissions (file_sha256)
    WHERE file_sha256 IS NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS uq_menu_submissions_active_sha256
    ON menu_submissions (file_sha256)
    WHERE file_sha256 IS NOT NULL
      AND status IN ('queued', 'processing', 'needs_review', 'queued_retry', 'approved');
