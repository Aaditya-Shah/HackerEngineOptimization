# Changelog

## 0.6.0 — 2026-12-28
**Fixes**
- Every screen added since 0.3 (Content Studio, Backlinks, Publishing, Agent Hub, Clients, Alerts, Plugins, Brand Mentions, Report Delivery) stopped with "Could not load this — append is not defined". Fixed, and all 35 screens plus the local-audit and model-picker dialogs are now opened by an automated test in a real headless Chrome, in dark and light themes, on every build.
- MCP Hub showed "[object Object]" instead of the Claude Desktop and OpenCode config; six time labels showed "[object HTMLTimeElement]"; Agent Hub and Compare crawls tabs could fail to draw.

**New**
- **App logo and icon** on the app window, taskbar, Start menu, installer and README.
- **Live AI model lists.** "Refresh models" while adding a provider, and "Change" on any provider, load the provider's current models: OpenRouter (with context length and prices), OpenAI, Anthropic, Gemini, Ollama and any OpenAI-compatible server.
- **Native Windows window** (WebView2) with an Edge app-window fallback.
- **Windows installer** `heo-setup.exe`: installs just for you without admin rights, adds Start menu and desktop shortcuts, an entry in Settings › Apps, the `heo` command on PATH, and an uninstaller that keeps your data.
- **Local SEO:** business locations, LocalBusiness JSON-LD, location-page audit (NAP, tap-to-call, schema match, map, hours), NAP consistency across the site, and review-reply drafts in Content Studio.
- **Team server:** admin, editor and viewer accounts, sign-in page, activity log; `heo serve --bind 0.0.0.0`.
- 4 new MCP tools (82 in total), `heo local …` and `heo team …` commands, end-to-end tests 83/83.

**Not yet tested** on a real Windows PC: the native window and the installer (both cross-compiled). The installer isn't code-signed, so SmartScreen asks you to confirm.

## 0.5.0
Crawl pause/resume across processes, email/Slack/Discord/Teams/webhook delivery, brand mentions, Ghost and Webflow publishing.

## 0.4.0
Agent Hub (playbooks, AGENTS.md, optimization plan), Clients (estimates, change requests, progress), marketing and PR drafts, alerts, plugins.

## 0.3.0
Content Studio, Backlinks with link monitor, WordPress and Shopify publishing with review and rollback.

## 0.2.0
Core Web Vitals, rank tracking, Search Console, GA4, Bing, JavaScript rendering, PDF and Excel reports, crawl comparison.

## 0.1.0
Crawler with 55 checks, AEO, GEO readiness, AI crawler access, llms.txt, structured data, keywords, AI visibility, reports, MCP server and client, automations, desktop UI, CLI.
