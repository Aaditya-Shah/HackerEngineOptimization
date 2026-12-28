#!/usr/bin/env bash
# DEMO ONLY: fills a fresh HEO data folder with the made-up site nimbusnotes.example (tests/demo_site.py) and a
# local fake AI endpoint (tests/mock_ai.py), for screenshots and the UI smoke test. Usage: tests/demo_seed.sh <heo> <data-dir>
set -euo pipefail
HEO=$1; export HEO_DATA_DIR=$2
q() { "$HEO" --local "$@" >/dev/null; }
q site add http://nimbusnotes.example/ --name "Nimbus Notes" --brand "Nimbus Notes" --competitors "Evernote,Notion,Obsidian"
q crawl http://nimbusnotes.example/ --max-pages 50
q crawl http://nimbusnotes.example/ --max-pages 50
q keyword add --site 1 "nimbus notes" "best notes app" "what is nimbus notes" "nimbus notes pricing" "notes app for teams" "how to sync notes across devices" "evernote alternative"
q provider add --kind openai_compatible --name "Demo AI (local)" --model demo-model --base-url http://127.0.0.1:8766/v1 --key demo
q geo prompts add --site 1 --category "note-taking apps" "What is the best note taking app for teams?" "Which notes app syncs fastest across devices?" "Is there a good Evernote alternative?"
"$HEO" --local geo visibility run --site 1 --provider 1 --samples 2 >/dev/null
q content write brief --provider 1 --site 1 --keyword "evernote alternative"
q content write social_post --provider 1 --site 1 --keyword "nimbus notes"
q backlinks monitor-add --site 1 http://nimbusnotes.example/blog/post-1.html http://nimbusnotes.example/robots.txt
q backlinks monitor-check --site 1
q client add "Nimbus Notes Inc." --site 1 --rate 75 --currency USD
q client targets 1 "nimbus notes" "best notes app" "evernote alternative" --position 3
q client from-plan 1 --max 8
q alerts check --site 1
q plugin install examples/plugins/local-seo-starter.json
q plugin install examples/plugins/new-client-onboarding.json
q plugin enable local-seo-starter
q automation add --site 1 --name "Weekly health check" --steps crawl,audit_report,ai_access,alerts --every-hours 168
python3 - "$HEO_DATA_DIR/config.json" <<'PY'
import json, sys; p = sys.argv[1]; c = json.load(open(p)); c["allow_private_default"] = True; json.dump(c, open(p, "w"), indent=2)
PY
# stage 6: a business location (made-up details) and two team accounts
$HEO --local local add --site 1 --name "Nimbus Notes" --type Organization --street "12 Example Lane" --city Springfield --postal 00012 --country US --phone "+1 555 010 4477" --page http://nimbusnotes.example/contact.html --hours "Mo-Fr 09:00-17:00" >/dev/null
P1='demo-editor-pass-42' $HEO team add-user --email editor@nimbusnotes.example --name "Riley (editor)" --role editor --password-env P1 >/dev/null
P2='demo-viewer-pass-42' $HEO team add-user --email client@nimbusnotes.example --name "Client view" --role viewer --password-env P2 >/dev/null
