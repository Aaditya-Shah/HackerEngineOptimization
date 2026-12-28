# Platform architecture

```
            ┌──────────── heo-desktop.exe / heo app ─────────────┐
            │  App window (Edge/Chrome app mode) → embedded UI    │
            └───────────────────────┬────────────────────────────┘
 heo CLI ──┐                        │ REST /api + SSE /api/events
           │      ┌─────────────────▼──────────────────┐   MCP Streamable HTTP /mcp
 MCP stdio ┼────► │  crates/heo  (axum server, CLI)    │◄── AI agents (Claude, OpenCode…)
           │      └─────────────────┬──────────────────┘
           │                        │ calls
           │      ┌─────────────────▼──────────────────┐
           └────► │ crates/heo-engine — operations (App)│──► MCP client ──► external MCP servers
                  │  crawl · audit · aeo · geo · llms   │
                  │  schema · keywords · ai · visibility│──► AI providers (OpenAI, Anthropic,
                  │  report · automation · findings     │     Gemini, Perplexity, Ollama…)
                  └─────────────────┬──────────────────┘
                                    │ one SQLite database (WAL)
                                    ▼
                    sites · crawls · pages · links · findings · keywords · providers(encrypted keys)
                    prompts · vis_runs · ai_responses · mcp_servers · mcp_log · automations · automation_runs
```

## Principles
- **One operations layer.** `heo_engine::App` exposes every feature as a function returning JSON. The REST API, CLI and MCP tools all call the same functions, so results are identical everywhere.
- **One database.** SQLite with versioned migrations (`PRAGMA user_version`), WAL, foreign keys with cascade. Crawls interrupted by a crash are marked failed at start-up.
- **One findings catalogue.** `findings.rs` holds every check's severity, explanation, why, fix, example, impact and verification text.
- **Local first.** Everything runs on the user's machine; no cloud backend. AI providers and external MCP servers are optional.

## Crates
| Crate | Role |
|---|---|
| `heo-engine` | config + key vault, net (HTTP client, SSRF guard, redirect tracing), html extraction, robots parser, crawler, audits, AEO, GEO, llms.txt, schema, keywords, AI adapters, visibility, reports, automations, MCP (server dispatch, stdio transport, client, tool catalog) |
| `heo` | `heo` CLI (clap), axum HTTP server (REST, SSE, MCP HTTP, embedded UI), desktop launcher, `heo-desktop` windowless binary |
| `ui/` | Vanilla HTML/CSS/JS single-page app embedded into the binary (no build step, works offline) |

## Crawler
Frontier queue + `FuturesUnordered` with a concurrency cap. robots.txt is read first (longest-match rules, wildcards, crawl-delay honoured up to 10 s). Sitemaps (including indexes) are read up front; sitemap-only URLs are fetched after link discovery finishes so orphan pages get a status and are flagged. Each hop of a redirect is checked against the SSRF guard. Pages and links are written to SQLite as they arrive, so memory stays flat; site-wide checks run in SQL/streams afterwards.

## Security model
- API + MCP HTTP require a 192-bit bearer token (`config.json`, file mode 0600 on Unix).
- Server binds 127.0.0.1 by default; Host header must be loopback (DNS-rebinding defence); cross-site Origins are refused.
- Provider keys are sealed with ChaCha20-Poly1305 using a random per-install key (`vault.key`).
- Crawler and page fetches refuse private, loopback, link-local and CGNAT addresses unless the user allows them.
- MCP: schema validation, write switch, `confirm` for destructive tools, external results wrapped as `untrusted_external_result`.

## Why these choices
- **Hand-rolled JSON-RPC instead of the `rmcp` SDK:** full control of transports, version negotiation and the bridge with fewer moving parts; `rmcp` (Apache-2.0) remains a drop-in option later.
- **rusqlite (bundled SQLite) instead of SQLx for 0.1:** zero setup, one file, easy cross-compilation for Windows. A Postgres backend is on the roadmap for multi-user servers.
- **Edge/Chrome app window instead of Tauri for 0.1:** cross-compiles cleanly from Linux to Windows and needs no WebView2 bootstrapper; a native Tauri/wry shell is on the roadmap.
