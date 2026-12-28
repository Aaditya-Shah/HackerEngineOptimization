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

## Stage 2 (next)
- ⏳ Search Console + GA4 + Bing Webmaster (OAuth) → clicks, impressions, CTR, positions, AI referral traffic
- ⏳ DataForSEO / SerpAPI adapters → search volume, CPC, difficulty, SERP features, rank tracking with history and alerts
- ⏳ PageSpeed Insights / Lighthouse adapter → Core Web Vitals (LCP, CLS, INP) field + lab data
- ⏳ Headless Chromium rendering for JavaScript sites (optional, uses an installed Chrome/Edge)
- ⏳ Crawl comparison (new/fixed issues between crawls), pause/resume
- ⏳ PDF and XLSX report export, scheduled report delivery
- ⏳ AI content studio: briefs, outlines, rewrites, metadata suggestions with preview/approval (uses your providers)

## Stage 3
- ⏳ Backlink provider adapters (clearly labelled third-party data), brand-mention monitoring
- ⏳ CMS connectors (WordPress, Shopify, Webflow, Ghost) with preview → approve → publish → rollback
- ⏳ Local SEO (NAP consistency, LocalBusiness generator per location, review APIs)
- ⏳ Visual workflow builder, webhooks, approval gates, notifications
- ⏳ Plugin SDK with permission manifests (WASM sandbox)
- ⏳ PostgreSQL backend + users/roles for self-hosted servers; Docker image published
- ⏳ Native window shell (Tauri/wry), signed Windows installer, macOS build

## Known limits
- No search volume, traffic, backlink or ranking data without a provider — by design, nothing is invented.
- JavaScript-rendered sites are detected (`js_only_content`) but not rendered yet.
- The health score is HEO's own; it is not a Google metric.
