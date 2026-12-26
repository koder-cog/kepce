#!/usr/bin/env bash
set -euo pipefail

# Reddedilmiş veya SHA-256 kara listesine alınmış gönderimleri listeler ve engelini kaldırır.
# Kullanım:
#   bash ops/scripts/ops/unblock_submission.sh --list-blocked
#   bash ops/scripts/ops/unblock_submission.sh --unblock-id 160
#   bash ops/scripts/ops/unblock_submission.sh --unblock-sha <sha256>

DB_CONTAINER="${DB_CONTAINER:-kepce-db}"
DB_NAME="${DB_NAME:-kepce}"

run_sql() {
  local sql="$1"
  if command -v psql >/dev/null 2>&1 && [ -n "${DATABASE_URL:-}" ]; then
    psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -c "$sql"
  elif command -v podman >/dev/null 2>&1; then
    podman exec "$DB_CONTAINER" sh -c "psql -U \"\$POSTGRES_USER\" -d \"$DB_NAME\" -v ON_ERROR_STOP=1 -c \"$sql\""
  elif command -v docker >/dev/null 2>&1; then
    docker exec "$DB_CONTAINER" sh -c "psql -U \"\$POSTGRES_USER\" -d \"$DB_NAME\" -v ON_ERROR_STOP=1 -c \"$sql\""
  else
    echo "Hata: psql, podman veya docker bulunamadı." >&2
    exit 1
  fi
}

case "${1:-}" in
  --list-blocked)
    run_sql "SELECT id, city_slug, status, COALESCE(reject_kind, '-') AS reject_kind, attempt_count, left(COALESCE(file_sha256, '-'), 16) AS sha16, left(COALESCE(diagnostics, '-'), 80) AS reason FROM menu_submissions WHERE status = 'rejected' ORDER BY id DESC LIMIT 50;"
    ;;
  --unblock-id)
    id="${2:-}"
    if ! [[ "$id" =~ ^[0-9]+$ ]]; then
      echo "Kullanım: $0 --unblock-id <SAYISAL_ID>" >&2
      exit 1
    fi
    run_sql "UPDATE menu_submissions SET status = 'queued', reject_kind = NULL, attempt_count = 0, draft_payload = NULL, diagnostics = NULL, retry_after = NULL, file_sha256 = NULL, updated_at = NOW() WHERE id = $id RETURNING id, city_slug, status;"
    ;;
  --unblock-sha)
    sha="${2:-}"
    if ! [[ "$sha" =~ ^[0-9a-fA-F]{16,64}$ ]]; then
      echo "Kullanım: $0 --unblock-sha <HEX_SHA256>" >&2
      exit 1
    fi
    run_sql "UPDATE menu_submissions SET file_sha256 = NULL, reject_kind = NULL, attempt_count = 0, updated_at = NOW() WHERE file_sha256 LIKE '${sha}%' AND status = 'rejected' RETURNING id, city_slug, status;"
    ;;
  *)
    echo "Kullanım:"
    echo "  $0 --list-blocked"
    echo "  $0 --unblock-id <ID>"
    echo "  $0 --unblock-sha <SHA256_OR_PREFIX>"
    exit 1
    ;;
esac
