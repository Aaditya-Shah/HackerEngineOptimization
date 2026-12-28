#!/usr/bin/env bash
# End-to-end test: crawls the local test site with planted SEO problems and checks HEO finds them,
# then exercises the MCP stdio server. Usage: tests/e2e.sh [path-to-heo]
set -euo pipefail
cd "$(dirname "$0")/.."
HEO=${1:-target/debug/heo}
export HEO_DATA_DIR=$(mktemp -d)
python3 tests/serve.py & SRV=$!
python3 tests/mock_ai.py & AI=$!
python3 tests/mock_wp.py & WP=$!
trap 'kill $SRV $AI $WP 2>/dev/null; rm -rf "$HEO_DATA_DIR"' EXIT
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
# ---- stage 3 ----
SITE=$($HEO site list --json | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["id"])')
$HEO keyword add --site $SITE "nimbus notes pricing" "what is nimbus notes" "nimbus notes app" >/dev/null
OUT=$($HEO content analyze http://127.0.0.1:8765/ --keyword "nimbus notes" --site $SITE --local --json)
check "content: keyword placement"   '"in_title": true'
check "content: related keywords"    'nimbus notes pricing'
check "content: entities"            '"entity": "Nimbus Notes"'
printf '# Nimbus Notes guide\n\nNimbus Notes is a fast notes app. Nimbus Notes syncs everywhere.\n' > "$HEO_DATA_DIR/d.md"
OUT=$($HEO content analyze "$HEO_DATA_DIR/d.md" --file --keyword "nimbus notes" --json)
check "content: markdown analysis"   '"word_count": 1'
PID=$($HEO provider add --kind openai_compatible --name Mock --model mock --base-url http://127.0.0.1:8766/v1 --key test --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
OUT=$($HEO content write brief --provider $PID --site $SITE --keyword "nimbus notes" --json)
check "content: AI brief saved"      '"ai_generated": true'
OUT=$($HEO content list --site $SITE --json)
check "content: document listed"     '"kind": "brief"'
OUT=$($HEO backlinks refresh --site $SITE --json 2>&1 || true)
check "backlinks: honest no-provider" 'never invents backlinks'
$HEO backlinks monitor-add --site $SITE http://127.0.0.1:8765/blog/post-1.html >/dev/null
OUT=$($HEO backlinks monitor-check --site $SITE --local --json)
check "link monitor: link live"      '"status": "live"'
WP_SECRET='abcd efgh' $HEO cms connect --site $SITE --kind wordpress --url http://127.0.0.1:8767 --user tester --secret-env WP_SECRET >/dev/null
OUT=$($HEO cms test --site $SITE --json)
check "cms: WordPress sign-in"       'Signed in to WordPress as Tester'
CID=$($HEO cms propose --site $SITE --item 1 --field title --value "New title" --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
OUT=$(curl -s http://127.0.0.1:8767/_state)
check "cms: propose leaves site"     '"title": "Old title"'
OUT=$($HEO cms publish $CID 2>&1 || true)
check "cms: publish needs --yes"     'run again with --yes'
OUT=$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"e2e","version":"1"}}}' "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"cms_publish_change\",\"arguments\":{\"change_id\":$CID,\"confirm\":true}}}" | (cat; sleep 1) | $HEO mcp serve 2>/dev/null)
check "cms: MCP publish off by default" 'do not let MCP clients publish'
$HEO cms publish $CID --yes >/dev/null
OUT=$(curl -s http://127.0.0.1:8767/_state)
check "cms: published"               '"title": "New title"'
$HEO cms rollback $CID --yes >/dev/null
OUT=$(curl -s http://127.0.0.1:8767/_state)
check "cms: rolled back"             '"title": "Old title"'
CID=$($HEO cms propose --site $SITE --item 1 --field title --value "Third" --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
curl -s -X POST -d '{"title":"Edited in WordPress"}' -H 'Content-Type: application/json' http://127.0.0.1:8767/_set/1 >/dev/null
OUT=$($HEO cms publish $CID --yes 2>&1 || true)
check "cms: refuses stale change"    'changed since this change was proposed'
CID=$($HEO cms propose --site $SITE --field new_draft --title "Draft post" --file "$HEO_DATA_DIR/d.md" --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
$HEO cms publish $CID --yes >/dev/null
OUT=$(curl -s http://127.0.0.1:8767/_state)
check "cms: new draft is a draft"    '"status": "draft"'
check "cms: markdown to HTML"        '<h1>Nimbus Notes guide</h1>'
# ---- stage 4 ----
OUT=$($HEO agent playbooks --json)
check "agent: playbooks"             'full_site_optimization'
OUT=$($HEO agent playbook system)
check "agent: system tool map"       'client_estimate'
OUT=$($HEO agent plan --site $SITE --json)
check "agent: plan from findings"    '"code": "http_5xx"'
OUT=$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"e2e","version":"1"}}}' '{"jsonrpc":"2.0","id":2,"method":"prompts/list"}' '{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"heo://playbooks/ai_search"}}' | (cat; sleep 1) | $HEO mcp serve 2>/dev/null)
check "agent: MCP playbook prompts"  '"name":"heo_system"'
check "agent: MCP playbook resource" 'AI search (AEO + GEO) playbook'
CL=$($HEO client add "Nimbus Co" --site $SITE --rate 60 --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["id"])')
$HEO client targets $CL "nimbus notes" "best notes app" --position 3 >/dev/null
OUT=$($HEO client estimate $CL --json)
check "client: estimate"             '"price_low"'
OUT=$($HEO client from-plan $CL --json)
check "client: requests from plan"   '"created": [1-9]'
OUT=$($HEO client opportunities $CL --json)
check "client: opportunity labelled" 'not a probability'
$HEO client report $CL -o "$HEO_DATA_DIR/r.html" >/dev/null
OUT=$(cat "$HEO_DATA_DIR/r.html")
check "client: HTML report"          'SEO progress: Nimbus Co'
$HEO backlinks monitor-add --site $SITE http://127.0.0.1:8765/robots.txt >/dev/null
$HEO backlinks monitor-check --site $SITE --local >/dev/null
OUT=$($HEO alerts check --site $SITE --json)
check "alerts: missing link alert"   'Link missing on http://127.0.0.1:8765/robots.txt'
OUT=$($HEO content write social_post --provider $PID --site $SITE --keyword "nimbus notes" --json)
check "marketing: social draft"      '"kind": "social_post"'
$HEO plugin install examples/plugins/local-seo-starter.json >/dev/null
OUT=$($HEO plugin run local-seo-starter location-page-check --input url=http://127.0.0.1:8765/ 2>&1 || true)
check "plugin: disabled by default"  'is disabled'
$HEO plugin enable local-seo-starter >/dev/null
OUT=$($HEO plugin run local-seo-starter location-page-check --input url=http://127.0.0.1:8765/ --local --json)
check "plugin: workflow ran"         '"structured_data"'
echo '{"id":"evil","name":"Evil","permissions":["read","write"],"workflows":[{"id":"x","steps":[{"tool":"cms_publish_change","args":{}}]}]}' > "$HEO_DATA_DIR/evil.json"
OUT=$($HEO plugin install "$HEO_DATA_DIR/evil.json" 2>&1 || true)
check "plugin: publish blocked"      'may not call cms_publish_change'
(cd examples/plugins && python3 -c "import zipfile; z=zipfile.ZipFile('$HEO_DATA_DIR/onb.zip','w'); z.write('new-client-onboarding.json','plugin.json'); z.close()")
$HEO plugin install "$HEO_DATA_DIR/onb.zip" >/dev/null && $HEO plugin enable new-client-onboarding >/dev/null
OUT=$($HEO plugin run new-client-onboarding onboard --input url=http://127.0.0.1:8765/ --input max_pages=15 --local --json)
check "plugin: zip + chained steps"  '"total_effort_hours_estimate"'
OUT=$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"e2e","version":"1"}}}' '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | (cat; sleep 1) | $HEO mcp serve 2>/dev/null)
check "plugin: MCP tool listed"      'plugin__local-seo-starter__location-page-check'
echo "passed $pass, failed $fail"
[ "$fail" -eq 0 ]
