# HEO — HackerEngineOptimization

One Rust platform for **SEO, AEO (answer engines) and GEO (generative engines / AI search)**, with a desktop app, a full CLI and two-way MCP so AI agents can drive it and it can drive other MCP servers.

Made by **Aaditya Shah** · [LinkedIn](https://www.linkedin.com/in/skillaaditya/) · [GitHub](https://github.com/Aaditya-Shah)

> Version 0.1.0 — stage 1. See [docs/IMPLEMENTATION_ROADMAP.md](docs/IMPLEMENTATION_ROADMAP.md) for the honest feature matrix: what works, what is an adapter waiting for keys, and what is planned.

## What it does today

| Area | Works in 0.1 |
|---|---|
| **Crawler** | Async, concurrent, robots.txt (RFC 9309 incl. wildcards), crawl-delay, XML sitemaps + sitemap indexes, redirect chains and loops, live progress, cancel, SSRF protection |
| **Technical SEO audit** | 55 checks: status codes, broken internal links, redirect chains, titles/descriptions (missing, length, duplicates), H1/heading outline, thin content, near-duplicates (SimHash), canonicals (missing/elsewhere/broken), noindex, sitemap hygiene, orphans, depth, hreflang (validity + return links), Open Graph, JSON-LD (presence + errors), viewport, lang, HTTPS, mixed content, security headers, JS-only content, nofollow internal links, URL hygiene. Every finding has severity, evidence, why it matters, fix, example code, impact and how to verify |
| **AEO** | Question headings, direct-answer length, FAQ/HowTo schema, lists/tables, definitions, readability; builds FAQPage JSON-LD only from Q&A already on the page |
| **GEO readiness** | Entity data (Organization + sameAs), dates, authorship, facts/statistics, outbound sources, structured content, server-rendered text, AI bot access, llms.txt, Markdown alternate |
| **AI crawler access** | 23 known AI bots (OpenAI, Anthropic, Perplexity, Google, Apple, Microsoft, Meta, Common Crawl, ByteDance…) checked against robots.txt, search vs training purpose, Content-Signal |
| **AI visibility** | Ask real providers your prompts (OpenAI, Anthropic, Gemini, Perplexity, OpenRouter, Ollama, any OpenAI-compatible), store every answer, read **native citations** from each provider's own fields (URLs in text are labelled separately), detect brand/competitor mentions with position and a labelled heuristic sentiment, share of voice, citation rate, most-cited domains, per-provider breakdown, repeated samples |
| **llms.txt** | Generator (only links HEO actually crawled), llms-full.txt (Markdown of each page), validator (llmstxt.org; legacy "Optional" accepted, v2.1 "Base URL:" understood) |
| **Structured data** | Generator for 12 schema.org types, validator for required/recommended properties |
| **Keywords** | Import (CSV), intent and question labels, clustering, cannibalization against the latest crawl. Volume/difficulty stay empty unless a data provider fills them — no invented numbers |
| **Reports** | HTML (self-contained), Markdown, JSON, CSV |
| **MCP server** | stdio + Streamable HTTP, 30 tools with JSON schemas and validation, resources + templates, prompts, progress notifications, structured output, write-permission switch, destructive tools need `confirm=true`, session ids, Origin/Host validation, bearer token |
| **MCP client** | Connect external servers over stdio or HTTP (SSE responses parsed), list tools/resources/prompts, call tools, call log; optional **bridge** re-exposes chosen external tools through HEO's own MCP server as `ext__<server>__<tool>` |
| **Automations** | Crawl → report → llms.txt draft → AI access → visibility, every N hours, stored in the DB (survive restarts), run logs |
| **Desktop app** | macOS/Windows-style UI (light/dark, command palette Ctrl/Cmd+K, keyboard shortcuts, live progress) opened in its own app window |
| **Security** | Keys encrypted (ChaCha20-Poly1305, per-install key), token auth, loopback-only by default, DNS-rebinding + Origin checks, SSRF guard on crawler and fetches, CSP on the UI |

HEO never publishes changes to your website. It produces findings, drafts and JSON-LD for you (or your coding agent) to apply.

## Install

Windows: unzip `HEO-0.1.0-windows-x64.zip`, double-click **heo-desktop.exe** (opens the app window), or use **heo.exe** in a terminal.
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
heo mcp serve                         # stdio, for Claude Desktop / OpenCode / any MCP client
heo serve                             # REST API + UI + MCP over HTTP on 127.0.0.1:7878
heo mcp add files --command npx --args -y @modelcontextprotocol/server-filesystem C:\sites
heo mcp connect files
heo automation add --site 1 --steps crawl,audit_report,ai_access --every-hours 168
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
- No invented search volumes, difficulty, traffic or backlinks. Those need a data provider (planned adapters: DataForSEO, SerpAPI, Search Console).
- An AI answer only counts as a citation when the provider returned that URL as a source; brand mentions are tracked separately.
- llms.txt is treated as a proposed convention, not a ranking factor.

## Licence
Proprietary © Aaditya Shah. HEO is written from scratch; no code from the audited repositories was copied (see docs/LICENSE_AUDIT.md). Third-party Rust crates are used under their MIT/Apache-2.0/BSD licences.
