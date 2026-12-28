<div align="center">

<img src="assets/logo-256.png" width="128" height="128" alt="HEO logo">

# HEO — HackerEngineOptimization

**One fast Rust app for SEO, answer engines (AEO) and AI search (GEO).**
Crawl and audit a site, see how ChatGPT, Gemini, Perplexity and Claude talk about your brand, fix pages safely, and let your own AI agent drive all of it over MCP.

![Rust](https://img.shields.io/badge/built%20with-Rust-orange?logo=rust) ![Platforms](https://img.shields.io/badge/Windows%20%C2%B7%20Linux%20%C2%B7%20macOS-desktop%20app-blue) ![MCP](https://img.shields.io/badge/MCP-82%20tools%2C%20two--way-purple) ![Version](https://img.shields.io/badge/version-0.6.0-green) ![Data](https://img.shields.io/badge/data-local%20first-lightgrey)

Made by **Aaditya Shah** · [LinkedIn](https://www.linkedin.com/in/skillaaditya/) · [GitHub](https://github.com/Aaditya-Shah)

![HEO overview](docs/screenshots/overview.png)

</div>

## Why HEO

- **All three kinds of search in one place.** Classic Google SEO, answer-engine optimisation and visibility inside AI assistants, measured side by side.
- **Honest numbers only.** No invented search volumes, rankings, backlinks or citations. Every score says what it is, and every external number says where it came from.
- **Built for agents.** 82 MCP tools, playbooks as MCP prompts, an AGENTS.md generator, and an MCP client so HEO can use other MCP servers too. Point OpenCode, Claude Code or Cursor at it and ask for a full-site plan.
- **Never changes a website behind your back.** Every edit to WordPress, Shopify, Ghost or Webflow is a proposed change with a diff; you publish it and can roll it back.
- **Your data stays on your computer.** One small binary, SQLite storage, encrypted keys. Bring your own AI and data-provider keys.

## Screenshots

All screenshots use a made-up demo site (`nimbusnotes.example`) and a local demo AI; no real sites or data.

| | |
|---|---|
| ![Crawl report](docs/screenshots/crawl-report.png) **Crawl report** with 55 checks, health score and exports | ![AI visibility](docs/screenshots/ai-visibility.png) **AI visibility**: ask assistants your customers' questions |
| ![Local SEO](docs/screenshots/local-seo.png) **Local SEO**: NAP consistency, LocalBusiness schema, location pages | ![Model picker](docs/screenshots/model-picker.png) **Live model lists** from OpenRouter, OpenAI, Anthropic, Gemini, Ollama |
| ![Content Studio](docs/screenshots/content-studio.png) **Content Studio**: analyse and write with your own AI | ![Clients](docs/screenshots/clients.png) **Clients**: targets, estimates, change requests, progress |
| ![Team](docs/screenshots/team.png) **Team server**: accounts, roles and activity log | |

## Download

Get the latest build from the [Releases page](https://github.com/Aaditya-Shah/HackerEngineOptimization/releases).

- **Windows:** run **heo-setup.exe** (installs just for you, no admin rights; adds HEO to the Start menu and Settings › Apps). Or unzip the Windows zip and double-click **heo-desktop.exe**. The builds aren't code-signed yet, so Windows SmartScreen may ask you to confirm (More info › Run anyway).
- **Linux:** unzip, then `./heo-desktop` or `./heo --help`.
- **From source:** `cargo build --release` (Rust 1.80+). See [QUICKSTART.md](QUICKSTART.md).

> Version 0.6.0. See [CHANGELOG.md](CHANGELOG.md) for what changed and [docs/IMPLEMENTATION_ROADMAP.md](docs/IMPLEMENTATION_ROADMAP.md) for the honest feature matrix: what works, what needs your keys, and what is planned.

## What it does today

| Area | Works in 0.6 |
|---|---|
| **Crawler** | Async, concurrent, pause/resume, robots.txt (RFC 9309 incl. wildcards), crawl-delay, XML sitemaps + sitemap indexes, redirect chains and loops, live progress, cancel, SSRF protection |
| **Technical SEO audit** | 55 checks: status codes, broken internal links, redirect chains, titles/descriptions (missing, length, duplicates), H1/heading outline, thin content, near-duplicates (SimHash), canonicals (missing/elsewhere/broken), noindex, sitemap hygiene, orphans, depth, hreflang (validity + return links), Open Graph, JSON-LD (presence + errors), viewport, lang, HTTPS, mixed content, security headers, JS-only content, nofollow internal links, URL hygiene. Every finding has severity, evidence, why it matters, fix, example code, impact and how to verify |
| **AEO** | Question headings, direct-answer length, FAQ/HowTo schema, lists/tables, definitions, readability; builds FAQPage JSON-LD only from Q&A already on the page |
| **GEO readiness** | Entity data (Organization + sameAs), dates, authorship, facts/statistics, outbound sources, structured content, server-rendered text, AI bot access, llms.txt, Markdown alternate |
| **AI crawler access** | 23 known AI bots (OpenAI, Anthropic, Perplexity, Google, Apple, Microsoft, Meta, Common Crawl, ByteDance…) checked against robots.txt, search vs training purpose, Content-Signal |
| **AI visibility** | Ask real providers your prompts (OpenAI, Anthropic, Gemini, Perplexity, OpenRouter, Ollama, any OpenAI-compatible), store every answer, read **native citations** from each provider's own fields (URLs in text are labelled separately), detect brand/competitor mentions with position and a labelled heuristic sentiment, share of voice, citation rate, most-cited domains, per-provider breakdown, repeated samples |
| **llms.txt** | Generator (only links HEO actually crawled), llms-full.txt (Markdown of each page), validator (llmstxt.org; legacy "Optional" accepted, v2.1 "Base URL:" understood) |
| **Structured data** | Generator for 12 schema.org types, validator for required/recommended properties |
| **Keywords** | Import (CSV), intent and question labels, clustering, cannibalization against the latest crawl. Volume/difficulty stay empty unless a data provider fills them — no invented numbers |
| **Core Web Vitals** | Real-user CrUX field data (LCP, INP, CLS, FCP, TTFB, 75th percentile) and Lighthouse lab scores with the biggest opportunities, via PageSpeed Insights or the local Lighthouse CLI; history per URL |
| **Rank tracking** | Google organic positions (top 100), SERP features (featured snippet, People Also Ask, local pack, AI Overview, video…), history, change, SERP competitors, through DataForSEO or SerpApi with your key |
| **Keyword data** | Search volume, CPC and difficulty from DataForSEO (only when connected) |
| **Search Console / GA4 / Bing** | Google sign-in (your OAuth client, PKCE, loopback): clicks, impressions, CTR, position by query/page/date/country/device vs the previous period; GA4 sessions by source with **AI assistant referrals** (ChatGPT, Perplexity, Gemini, Copilot, Claude…), daily AI trend and AI landing pages; Bing queries |
| **JavaScript rendering** | Optional crawl mode that renders pages with the installed Edge/Chrome and flags content that only appears after JavaScript |
| **Crawl comparison** | Fixed vs new issues, score change, pages added/removed, status changes |
| **Content studio** | Analyse a URL, HTML or Markdown draft for a target keyword (placement, density, readability, outline, coverage of your related keywords and questions, entities, internal link ideas from your crawl, near-duplicates, stale years) offline; write briefs (using your real rank-tracker top 10), outlines, drafts, rewrites, titles/descriptions and FAQs with your own AI provider; documents with version history, Markdown → HTML. AI output is always labelled as a draft |
| **Backlinks** | DataForSEO backlink summary and top 1,000 links, new and lost since the last refresh, anchors, top referring domains, links to broken pages (reclamation), spam score (labelled as DataForSEO's), competitor gap. Free **link monitor** checks pages you know link to you (live, missing, rel, anchor) |
| **Publishing** | WordPress (posts, pages, new drafts; application password), Shopify (products incl. SEO title/description, pages; Admin API token), Ghost (posts and pages incl. meta title/description, new drafts; Admin API key) and Webflow (text fields of CMS items; site API token). Every edit is a **proposed change** with a before/after diff; you publish it, HEO re-reads the live value first and refuses if someone changed it, and one click rolls it back. MCP agents can propose; publishing over MCP is off unless you turn it on |
| **Agent Hub** | Built for your own agent (OpenCode, Claude Code, Claude Desktop, Cursor…): six playbooks served as MCP prompts and resources (system, full-site optimization, AI search, client delivery, content & PR, publishing safety) with HEO's full tool map and rules; one-click AGENTS.md + opencode.json; a **site snapshot** (what data exists, what is missing and which tool fills it) and a **prioritised optimization plan** built from your stored data with effort estimates |
| **Clients** | Client projects with target keywords and baselines, **price and effort estimator** from the site's real findings and gaps, change requests (manual or from the plan), opportunity scores (labelled heuristic), progress (baseline vs now, health and AI-visibility history), HTML client report, history log |
| **Marketing & PR** | AI-drafted 90-day marketing plan from HEO's data, press releases, PR pitches, outreach emails, social posts and newsletters — always drafts; HEO never sends or posts |
| **Alerts** | Rank drops and gains, health-score drops, new critical issues, lost backlinks, missing partner links, AI mention/citation changes; scheduled with automations, plus saved client reports |
| **Plugins** | Drag-and-drop `plugin.json` / `.zip`: agent instructions, playbooks, prompts and workflows that chain HEO tools (become MCP tools `plugin__id__workflow`), optional external MCP server. Install disabled, run no code inside HEO, can never publish or delete. See `examples/plugins` |
| **Brand mentions** | Pages naming your brand outside your site, from Google results via DataForSEO or SerpApi, with a check of which already link to you; unlinked mentions are listed as outreach opportunities |
| **Report delivery** | Alerts and site reports to your own email (your SMTP server) or Slack, Discord, Teams or any webhook, on a schedule through automations |
| **Crawl pause/resume** | Pause a crawl and resume it later, even after closing HEO or from another HEO window; or finish it with the pages crawled so far |
| **Local SEO** | Business locations (name, address, phone, page, hours), LocalBusiness JSON-LD generated only from what you entered, location-page audit (NAP on the page, tap-to-call, schema match, map, hours), NAP consistency across the site (phone numbers and business schema that match no location), review-reply drafts with your AI. Google Business Profile isn't read (its API needs Google's approval per business) |
| **Team server** | User accounts with admin, editor and viewer roles, sign-in page, salted password hashes, 12-hour sign-in tokens, an activity log of every change and sign-in; editors can't publish, change settings or keys; viewers can only look. Run `heo serve --bind 0.0.0.0` behind HTTPS |
| **AI models** | Refresh button and model picker that fetch the live model list from OpenRouter (with context size and prices), OpenAI, Anthropic, Gemini, Ollama and any OpenAI-compatible server |
| **Reports** | HTML (self-contained), PDF (printed by your Edge/Chrome), Excel (Summary, Findings, Pages), Markdown, JSON, CSV |
| **MCP server** | stdio + Streamable HTTP, 82 tools (plus one per enabled plugin workflow) with JSON schemas and validation, resources + templates, prompts, progress notifications, structured output, write-permission switch, destructive tools need `confirm=true`, session ids, Origin/Host validation, bearer token |
| **MCP client** | Connect external servers over stdio or HTTP (SSE responses parsed), list tools/resources/prompts, call tools, call log; optional **bridge** re-exposes chosen external tools through HEO's own MCP server as `ext__<server>__<tool>` |
| **Automations** | Crawl → report → llms.txt draft → AI access → visibility, every N hours, stored in the DB (survive restarts), run logs |
| **Desktop app** | macOS/Windows-style UI (light/dark, command palette Ctrl/Cmd+K, keyboard shortcuts, live progress). On Windows it's a native window (WebView2, the engine behind Edge), falling back to an Edge app window; a per-user installer adds Start menu and desktop shortcuts and an uninstaller |
| **Security** | Keys encrypted (ChaCha20-Poly1305, per-install key), token auth, loopback-only by default, DNS-rebinding + Origin checks, SSRF guard on crawler and fetches, CSP on the UI |

HEO never changes your website on its own. Edits to WordPress, Shopify, Ghost or Webflow are proposed changes that wait for you to press Publish (or `heo cms publish ID --yes`), and each one can be rolled back.

## Install

Windows: unzip `HEO-0.5.0-windows-x64.zip`, double-click **heo-desktop.exe** (opens the app window), or use **heo.exe** in a terminal.
Linux: unzip, run `./heo app` or `./heo --help`.
From source: `cargo build --release` (Rust 1.80+). See [QUICKSTART.md](QUICKSTART.md).

## CLI at a glance

```bash
heo init
heo site add https://example.com --brand "Example" --competitors "Rival One,Rival Two"
heo crawl https://example.com --max-pages 500 --fail-on high      # exit code 3 = CI gate
heo findings 1 --severity high
heo report 1 --format html -o audit.html
heo audit https://example.com/pricing                              # one page: SEO + AEO + GEO
heo aeo audit https://example.com/faq
heo geo audit https://example.com
heo geo access https://example.com                                 # AI bots vs robots.txt
heo llms generate --site 1 -o llms.txt --full
heo llms validate https://example.com/llms.txt
heo schema generate --type Organization --field name=Example --field url=https://example.com
heo keyword import --site 1 keywords.csv && heo keyword cluster --site 1
heo provider add --kind perplexity --key-env PPLX_API_KEY
heo geo prompts generate --site 1 --category "project management software"
heo geo visibility run --site 1 --provider 1 --samples 2
heo cwv https://example.com --strategy mobile                  # Core Web Vitals
heo integration set dataforseo --field login=you@example.com --field-env password=DFS_PASSWORD
heo rank check --site 1 --location "United States" --device mobile
heo rank show --site 1 && heo rank competitors --site 1
heo keyword data --site 1                                          # volume, CPC, difficulty
heo integration set google --field client_id=... --field-env client_secret=GOOGLE_SECRET
heo google connect && heo google sites && heo site link 1 --gsc sc-domain:example.com --ga4 properties/123
heo gsc 1 --dimension page --days 90 && heo ga4 1
heo compare 1 2 && heo report 2 --format xlsx -o audit.xlsx
heo crawl https://spa.example.com --render-js
heo mcp serve                         # stdio, for Claude Desktop / OpenCode / any MCP client
heo serve                             # REST API + UI + MCP over HTTP on 127.0.0.1:7878
heo mcp add files --command npx --args -y @modelcontextprotocol/server-filesystem C:\sites
heo mcp connect files
heo automation add --site 1 --steps crawl,audit_report,ai_access --every-hours 168
heo local add --site 1 --name "Example Dental" --type Dentist --street "1 Main St" --city Springfield --phone "+1 555 010 0000" --page https://example.com/contact --hours "Mo-Fr 09:00-17:00"
heo local audit --site 1                                           # NAP + location pages
ADMIN_PW=... heo team add-user --email you@example.com --role admin --password-env ADMIN_PW
heo serve --bind 0.0.0.0                                           # team server (put HTTPS in front)
heo completions powershell > heo.ps1
```
Global flags: `--json`, `--quiet`, `--data-dir`, `--local` (allow private/loopback targets for local dev sites).

## Connect an AI agent (MCP)

Claude Desktop / OpenCode: run `heo mcp config` and paste the snippet. HTTP clients: `POST http://127.0.0.1:7878/mcp` with `Authorization: Bearer <heo token>`.
See [docs/MCP.md](docs/MCP.md).

## Docs
- [QUICKSTART.md](QUICKSTART.md) · [docs/API.md](docs/API.md) · [docs/MCP.md](docs/MCP.md)
- [docs/PLATFORM_ARCHITECTURE.md](docs/PLATFORM_ARCHITECTURE.md) · [docs/IMPLEMENTATION_ROADMAP.md](docs/IMPLEMENTATION_ROADMAP.md)
- Research: [docs/REPOSITORY_AUDIT.md](docs/REPOSITORY_AUDIT.md) · [docs/LICENSE_AUDIT.md](docs/LICENSE_AUDIT.md) · [docs/FEATURE_INVENTORY.md](docs/FEATURE_INVENTORY.md)
- [SECURITY.md](SECURITY.md) · [CONTRIBUTING.md](CONTRIBUTING.md)

## Honesty rules built into HEO
- Scores are HEO's own weighted summaries, labelled as such — never presented as Google metrics.
- No invented search volumes, difficulty, traffic or backlinks. Those come only from a data provider you connect (DataForSEO, SerpApi, Search Console, GA4, Bing).
- An AI answer only counts as a citation when the provider returned that URL as a source; brand mentions are tracked separately.
- llms.txt is treated as a proposed convention, not a ranking factor.

## Licence
Proprietary © Aaditya Shah. HEO is written from scratch; no code from the audited repositories was copied (see docs/LICENSE_AUDIT.md). Third-party Rust crates are used under their MIT/Apache-2.0/BSD licences.
