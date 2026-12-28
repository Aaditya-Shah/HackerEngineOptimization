#!/usr/bin/env bash
# End-to-end test: crawls the local test site with planted SEO problems and checks HEO finds them,
# then exercises the MCP stdio server. Usage: tests/e2e.sh [path-to-heo]
set -euo pipefail
cd "$(dirname "$0")/.."
HEO=${1:-target/debug/heo}
export HEO_DATA_DIR=$(mktemp -d)
python3 tests/serve.py & SRV=$!
trap 'kill $SRV 2>/dev/null; rm -rf "$HEO_DATA_DIR"' EXIT
sleep 1
pass=0; fail=0
check() { if grep -q "$2" <<<"$OUT"; then echo "  ✔ $1"; pass=$((pass+1)); else echo "  ✘ $1"; fail=$((fail+1)); fi; }
OUT=$($HEO crawl http://127.0.0.1:8765/ --local --json)
check "server error /pricing"        '"code": "http_5xx"'
check "broken link /missing-page"    'missing-page (HTTP 404)'
check "redirect chain /old"          '"code": "redirect_chain"'
check "orphan page"                  '"code": "orphan_page"'
check "noindex in sitemap"           '"code": "noindex_in_sitemap"'
check "sitemap 404 URL"              '"code": "sitemap_non200"'
check "duplicate content"            '"code": "duplicate_content"'
check "duplicate meta description"   '"code": "meta_description_duplicate"'
check "multiple H1"                  '"code": "h1_multiple"'
check "heading skip"                 '"code": "heading_skip"'
check "missing alt"                  '"code": "img_missing_alt"'
check "nofollow internal"            '"code": "nofollow_internal"'
OUT=$($HEO geo access http://127.0.0.1:8765/ --local --json)
check "GPTBot blocked"               '"rule": "Disallow: /"'
check "llms.txt found"               '"llms_txt_found": true'
OUT=$($HEO aeo audit http://127.0.0.1:8765/ --local --json)
check "AEO questions extracted"      'What is Nimbus Notes?'
check "FAQ JSON-LD built from page"  '"FAQPage"'
OUT=$($HEO llms validate http://127.0.0.1:8765/ --local --json)
check "llms.txt valid"               '"valid": true'
OUT=$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"e2e","version":"1"}}}' '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | (cat; sleep 1) | $HEO mcp serve 2>/dev/null)
check "MCP initialize"               '"protocolVersion":"2025-06-18"'
check "MCP tools/list"               'seo_crawl_website'
echo "passed $pass, failed $fail"
[ "$fail" -eq 0 ]
