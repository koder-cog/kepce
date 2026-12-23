#!/bin/bash
# ==============================================================================
# KEPÇE - Yerel CI Simülasyonu
# ==============================================================================
# Push öncesi tüm doğrulama hattını tek komutta çalıştırır (gerçek CI ile parite):
#   1) Rust: fmt
#   2) Rust: clippy (--all-targets -- -D warnings)
#   3) Rust: test
#   4) Rust: stray binary guard
#   5) Webapp: svelte-check + vitest + production build
#   6) SSR smoke testi (gerçek node sunucusu üzerinde)
#   7) Güvenlik: cargo audit + npm audit
#
# Kullanım: ./ops/scripts/deploy/ci_local.sh
# Çıkış kodu: 0 = hepsi geçti, 1 = en az bir adım başarısız
# ==============================================================================

set -uo pipefail

RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'; BLUE='\033[0;34m'; BOLD='\033[1m'; NC='\033[0m'
PASS=0; FAIL=0
RESULTS=()

report() {
    local name="$1" ok="$2" detail="$3"
    if [ "$ok" = "true" ]; then
        PASS=$((PASS+1)); RESULTS+=("PASS | $name | $detail")
        echo -e "${GREEN}[PASS]${NC} $name ${NC}($detail)"
    else
        FAIL=$((FAIL+1)); RESULTS+=("FAIL | $name | $detail")
        echo -e "${RED}[FAIL]${NC} $name ${NC}($detail)"
    fi
}

section() { echo -e "\n${BLUE}${BOLD}=== $1 ===${NC}"; }

# ------------------------------------------------------------------------------
section "1/7 Rust: fmt"
# ------------------------------------------------------------------------------
FMT_OUT=$(cargo fmt --all -- --check 2>&1)
if [ -n "$FMT_OUT" ]; then
    report "cargo fmt" false "$(echo "$FMT_OUT" | head -3 | tr '\n' ' ')"
else
    report "cargo fmt" true "biçimlendirme temiz"
fi

# ------------------------------------------------------------------------------
section "2/7 Rust: clippy"
# ------------------------------------------------------------------------------
# Gerçek CI ile parite (ci.yml: "Run Clippy Lints"): --all-targets (test kodunu da
# lintler) + -D warnings (uyarı = hata). Böylece yerelde yeşil alıp CI'da clippy
# uyarısı yüzünden kırmızı yeme riski ortadan kalkar.
CLIPPY_OUT=$(cargo clippy --workspace --all-targets -- -D warnings 2>&1)
CLIPPY_RC=$?
if [ "$CLIPPY_RC" -ne 0 ]; then
    report "cargo clippy" false "$(echo "$CLIPPY_OUT" | grep -E '^error' | head -3 | tr '\n' ' ')"
else
    report "cargo clippy" true "0 uyarı"
fi

# ------------------------------------------------------------------------------
section "3/7 Rust: test"
# ------------------------------------------------------------------------------
TEST_OUT=$(cargo test --workspace 2>&1)
if echo "$TEST_OUT" | grep -qE "test result: .*FAILED|^error"; then
    report "cargo test" false "$(echo "$TEST_OUT" | grep -E 'FAILED|panicked' | head -3 | tr '\n' ' ')"
else
    TESTED=$(echo "$TEST_OUT" | grep -oE "[0-9]+ passed" | awk '{s+=$1} END {print s+0}')
    report "cargo test" true "${TESTED:-0} test geçti"
fi

# ------------------------------------------------------------------------------
section "4/7 Rust: stray binary guard"
# ------------------------------------------------------------------------------
# CI'daki (ci.yml: "Stray Binary Guard") ile aynı kontrol: fixtures dışında
# *.pdf/*.xlsx/*.xls/*.exe bulunmamalı, yanlışlıkla commit'lenen ikili dosyaları
# yakalar. NOT: yerelde data/ ve .scratch/ (gitignored çalışma dizinleri) PDF
# içerir; CI checkout'unda bulunmadıkları için burada hariç tutulur, aksi halde
# yanlış pozitif verir.
STRAY_FILES=$(find . -type f \( -name "*.pdf" -o -name "*.xlsx" -o -name "*.xls" -o -name "*.exe" \) \
    -not -path "*/worker/tests/fixtures/*" \
    -not -path "*/node_modules/*" \
    -not -path "*/target/*" \
    -not -path "*/.git/*" \
    -not -path "*/.svelte-kit/*" \
    -not -path "*/data/*" \
    -not -path "*/.scratch/*")
if [ -n "$STRAY_FILES" ]; then
    report "stray binary guard" false "$(echo "$STRAY_FILES" | head -3 | tr '\n' ' ')"
else
    report "stray binary guard" true "temiz"
fi

# ------------------------------------------------------------------------------
section "5/7 Webapp: fmt + check + test + build"
# ------------------------------------------------------------------------------
cd webapp || exit 1

FMT_WEB_OUT=$(npm run format:check 2>&1)
if echo "$FMT_WEB_OUT" | grep -q "All matched files use Prettier code style"; then
    report "webapp fmt" true "biçimlendirme temiz"
else
    report "webapp fmt" false "biçimlendirme hatası (npm run format çalıştırın)"
fi

CHECK_OUT=$(npm run check 2>&1)
if echo "$CHECK_OUT" | grep -q "0 errors"; then
    report "svelte-check" true "0 hata"
else
    report "svelte-check" false "$(echo "$CHECK_OUT" | grep -E 'Error|error' | head -3 | tr '\n' ' ')"
fi

VITEST_OUT=$(npm test 2>&1)
VITEST_RC=$?
# ANSI renk kodlarini temizle; "Tests N passed" satirindan test sayisini al
# (ilk eslesme "Test Files N passed" olabilir, o yuzden Tests satiri hedeflenir)
VT_PASS=$(echo "$VITEST_OUT" | sed 's/\x1b\[[0-9;]*m//g' | grep -E "Tests +[0-9]+ passed" | grep -oE "[0-9]+ passed" | head -1 | tr -dc '0-9')
if [ "$VITEST_RC" -ne 0 ] || echo "$VITEST_OUT" | grep -q "failed"; then
    report "vitest" false "$(echo "$VITEST_OUT" | grep -E 'failed|ERR_|error|not found' | head -2 | tr '\n' ' ')"
else
    report "vitest" true "${VT_PASS:-0} test geçti"
fi

BUILD_OUT=$(npm run build 2>&1)
BUILD_RC=$?
if [ "$BUILD_RC" -eq 0 ] && [ -f build/index.js ]; then
    report "webapp build" true "build/index.js üretildi"
else
    report "webapp build" false "$(echo "$BUILD_OUT" | tail -5 | tr '\n' ' ')"
fi

cd ..

# ------------------------------------------------------------------------------
section "6/7 SSR smoke testi"
# ------------------------------------------------------------------------------
SMOKE_PORT=3987
API_INTERNAL=http://127.0.0.1:59999 nohup env PORT=$SMOKE_PORT HOST=127.0.0.1 node webapp/build/index.js > /tmp/kepce-ci-smoke.log 2>&1 &
SMOKE_PID=$!
sleep 3

smoke() {
    local path="$1" expect="$2"
    local code
    code=$(curl -s -o /dev/null -w "%{http_code}" --max-time 10 "http://127.0.0.1:$SMOKE_PORT$path" 2>/dev/null || echo "000")
    [ "$code" = "$expect" ]
}

if smoke "/" 200; then report "smoke: ana sayfa" true 200; else report "smoke: ana sayfa" false "$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:$SMOKE_PORT/)"; fi
if smoke "/sss" 200; then report "smoke: statik sayfa" true 200; else report "smoke: statik sayfa" false "-"; fi
if smoke "/olmayan-rota-ci-testi" 404; then report "smoke: gerçek 404" true 404; else report "smoke: gerçek 404" false "-"; fi
if smoke "/nirvana-sehir" 404; then report "smoke: bilinmeyen şehir 404" true 404; else report "smoke: bilinmeyen şehir" false "-"; fi
if smoke "/istanbul/2026-09-04" 301; then report "smoke: gün sayfası 301 yönlendirme" true 301; else report "smoke: gün sayfası 301 yönlendirme" false "-"; fi
if smoke "/sehirler" 200; then report "smoke: sehirler dizini" true 200; else report "smoke: sehirler dizini" false "-"; fi
if smoke "/istatistikler" 404; then report "smoke: istatistikler ertelendi (404)" true 404; else report "smoke: istatistikler ertelendi (404)" false "-"; fi
if smoke "/sitemap.xml" 200; then report "smoke: sitemap" true 200; else report "smoke: sitemap" false "-"; fi
if smoke "/rss.xml" 200; then report "smoke: rss feed" true 200; else report "smoke: rss feed" false "-"; fi

kill $SMOKE_PID 2>/dev/null

# ------------------------------------------------------------------------------
section "7/7 Güvenlik: cargo audit + npm audit"
# ------------------------------------------------------------------------------
if command -v cargo-audit >/dev/null 2>&1 || cargo audit --version >/dev/null 2>&1; then
    AUDIT_OUT=$(cargo audit 2>&1)
    AUDIT_RC=$?
    if [ "$AUDIT_RC" -eq 0 ]; then
        report "cargo audit" true "0 zafiyet"
    else
        report "cargo audit" false "$(echo "$AUDIT_OUT" | grep -E 'error:|Crate:' | head -3 | tr '\n' ' ')"
    fi
else
    report "cargo audit" true "atlanıyor (cargo-audit kurulu değil)"
fi

NPM_AUDIT_OUT=$(cd webapp && npm audit --audit-level=high 2>&1)
NPM_AUDIT_RC=$?
if [ "$NPM_AUDIT_RC" -eq 0 ]; then
    report "npm audit" true "0 yüksek/kritik zafiyet"
else
    report "npm audit" false "$(echo "$NPM_AUDIT_OUT" | grep -E 'Severity:' | head -3 | tr '\n' ' ')"
fi

# ------------------------------------------------------------------------------
section "ÖZET"
# ------------------------------------------------------------------------------
for r in "${RESULTS[@]}"; do echo "  $r"; done
echo ""
if [ "$FAIL" -eq 0 ]; then
    echo -e "${GREEN}${BOLD}CI YEŞİL: $PASS kontrol geçti, 0 başarısız.${NC}"
    exit 0
else
    echo -e "${RED}${BOLD}CI KIRMIZI: $PASS geçti, $FAIL başarısız.${NC}"
    exit 1
fi
