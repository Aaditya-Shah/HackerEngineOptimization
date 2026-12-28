# Implementation roadmap and feature matrix

Legend: ✅ works and tested · 🧪 works, tested only against local test servers · 🔌 adapter needs your key/data · ⏳ planned

## Stage 1 (0.1.0, delivered)
| Feature | Status | Notes |
|---|---|---|
| Crawler (robots, sitemaps, redirects, concurrency, cancel, progress) | ✅ | e2e test site with planted issues (`tests/e2e.sh`, 19/19). Public sites could not be crawled from the build sandbox (its network blocks most hosts) |
| 55 technical/content/link/schema/security checks + HEO health score | ✅ | |
| Single-page SEO+AEO+GEO analysis | ✅ | |
| AEO audit + FAQPage JSON-LD from page content | ✅ | |
| GEO readiness (12 signals) | ✅ | |
| AI crawler access (23 bots) + llms.txt presence | ✅ | |
| llms.txt / llms-full.txt generator + validator | ✅ | |
| JSON-LD generator (12 types) + validator | ✅ | |
| Keywords: import, intent, questions, clustering, cannibalization | ✅ | No volumes without a provider |
| AI visibility runs, citations, mentions, share of voice | 🧪 🔌 | Verified end to end against a local OpenAI/Perplexity-compatible test endpoint; untested with real keys (needs yours) |
| AI providers: OpenAI (chat + Responses web search), Anthropic (+web search), Gemini (+Google Search grounding), Perplexity, OpenRouter, Ollama, OpenAI-compatible | 🔌 | |
| Reports: HTML, Markdown, JSON, CSV | ✅ | |
| MCP server stdio + Streamable HTTP (tools, resources, prompts, progress) | ✅ | |
| MCP client stdio + HTTP, call log, bridge | ✅ | Tested by connecting HEO to a second HEO over stdio and HTTP |
| Automations (persistent schedule, run logs) | ✅ | |
| REST API (token, Host/Origin checks) + SSE events | ✅ | |
| Desktop UI (14 sections, light/dark, command palette) | 🧪 | API endpoints all verified; the window itself not opened on a real Windows PC yet |
| Windows x64 build (heo.exe, heo-desktop.exe) | 🧪 | Cross-compiled; not run on Windows yet |

## Stage 2 (0.2.0, delivered)
| Feature | Status | Notes |
|---|---|---|
| Core Web Vitals via PageSpeed Insights (CrUX field + Lighthouse lab + opportunities) | 🔌 | The build sandbox reached Google's API but the shared keyless quota was used up; parsing is unit-tested. Works with your free API key |
| Local Lighthouse CLI adapter | 🔌 | Used automatically when installed (`npm i -g lighthouse`) |
| Rank tracking (DataForSEO, SerpApi): positions, SERP features, history, change, SERP competitors | 🔌 | Response parsing unit-tested; needs your provider account |
| Search volume, CPC, difficulty (DataForSEO) | 🔌 | |
| Google Search Console + GA4 (OAuth loopback + PKCE), AI-assistant referral traffic | 🔌 | Consent URL and callback state check tested; data calls need your Google account |
| Bing Webmaster Tools queries | 🔌 | |
| JavaScript rendering with installed Edge/Chrome | 🔌 | No browser in the build sandbox; works where Edge/Chrome is installed (every Windows 11 PC has Edge) |
| Crawl comparison | ✅ | Tested on the planted-issue site |
| Excel export | ✅ | Valid .xlsx produced |
| PDF export | 🔌 | Printed by installed Edge/Chrome |
| New screens: Integrations, Performance, Rank Tracker, Search & Traffic, Compare | 🧪 | API calls verified; screens not yet seen in a real window |
| 10 new MCP tools, new CLI commands, automation steps (rank_check, cwv, keyword_data) | ✅ | |

## Stage 3 (0.3.0, delivered)
| Feature | Status | Notes |
|---|---|---|
| Content analysis (keyword placement, readability, related keyword/question coverage, entities, internal links, near-duplicates) | ✅ | Tested on the planted-issue site and a Markdown file |
| AI writing: brief, outline, draft, rewrite, metadata, FAQ; documents with versions | ✅ / 🔌 | Pipeline tested with a test-only fake AI endpoint; real output depends on your provider |
| Backlinks from DataForSEO: summary, list, new/lost, anchors, domains, reclamation, spam score, competitor gap | 🔌 | Needs your DataForSEO account; without it HEO says so and shows nothing invented |
| Free link monitor (live / missing / rel / anchor) | ✅ | Tested |
| WordPress publishing: propose → diff → publish → rollback, stale-change guard, new drafts from Markdown | ✅ / 🔌 | Whole flow tested against a test-only fake WordPress REST API; not yet against a real WordPress site |
| Shopify publishing (products incl. SEO title/description, pages) | 🔌 | Built on the Admin REST API; not tested against a real store |
| MCP: 15 new tools; publishing over MCP off by default (setting + confirm=true) | ✅ | Refusal tested |
| Screens: Content Studio, Backlinks, Publishing; CLI `heo content`, `heo backlinks`, `heo cms` | 🧪 / ✅ | API calls verified; screens not yet seen in a real window |

## Stage 4 (0.4.0, delivered)
| Feature | Status | Notes |
|---|---|---|
| Agent playbooks as MCP prompts/resources + tools; AGENTS.md / OpenCode / Claude setup | ✅ | Tested over MCP stdio |
| Site snapshot and prioritised optimization plan from stored data | ✅ | Tested on the planted-issue site |
| Clients: targets + baselines, estimator, change requests (manual / from plan), opportunity scores, progress, HTML report | ✅ | Prices are estimates from HEO's effort table; adjust before sending |
| Marketing & PR drafts (marketing plan, press release, PR pitch, outreach, social, newsletter) | ✅ / 🔌 | Tested with the fake AI endpoint; real output depends on your provider |
| Alerts (ranks, health, new issues, backlinks, monitored links, AI visibility) + automation steps | ✅ | Missing-link alert tested; rank/visibility alerts need two real measurements |
| Plugin system: manifest/zip import, permissions, workflows as MCP tools, playbooks, prompts, optional MCP server | ✅ | Two example plugins tested; publish/delete blocked |
| Screens: Agent Hub, Clients, Alerts, Plugins (drag and drop) | 🧪 | API calls verified; screens not yet seen in a real window |

## Stage 5 (0.5.0, delivered)
| Feature | Status | Notes |
|---|---|---|
| Crawl pause / resume / finish-now, frontier saved in the database, works across processes | ✅ | Tested: a crawl paused from another process resumes and fetches every page once |
| Interrupted-crawl detection by heartbeat (fixes the CLI marking the desktop app's running crawl as failed) | ✅ | |
| Report and alert delivery: email (SMTP), Slack, Discord, Teams, generic webhook; automation steps | ✅ / 🔌 | Tested with a local test SMTP server and webhook; real providers untested |
| Brand-mention tracking with link check | 🔌 | Needs DataForSEO or SerpApi |
| Ghost publishing (Admin API JWT; posts/pages; meta fields; drafts; rollback) | ✅ / 🔌 | Tested against a fake Ghost Admin API; not yet a real Ghost site |
| Webflow publishing (CMS item text fields, live updates, rollback) | 🔌 | Built on the Data API v2; not tested against a real site |
| Screens: Brand Mentions, Report Delivery; pause/resume buttons; Ghost and Webflow in Publishing | 🧪 | |

## Next
- ⏳ Native window shell (Tauri/wry), signed Windows installer, macOS build
- ⏳ Local SEO (NAP consistency, LocalBusiness per location, review APIs)
- ⏳ PostgreSQL backend + users/roles for self-hosted team servers
- ⏳ Local SEO (NAP consistency, LocalBusiness generator per location, review APIs)
- ⏳ Visual workflow builder, webhooks, approval gates, notifications
- ⏳ Plugin SDK with permission manifests (WASM sandbox)
- ⏳ PostgreSQL backend + users/roles for self-hosted servers; Docker image published
- ⏳ Native window shell (Tauri/wry), signed Windows installer, macOS build

## Known limits
- No search volume, traffic, backlink or ranking data without a provider — by design, nothing is invented.
- The health score is HEO's own; it is not a Google metric.
