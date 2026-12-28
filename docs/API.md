# HEO REST API (v1)

Base: `http://127.0.0.1:<port>/api`. Every request sends `Authorization: Bearer <token>`.
The desktop/web UI gets the token from `window.HEO_TOKEN` (the server injects it into index.html when bound to loopback).
Errors: HTTP 4xx/5xx with `{"error": "message"}`. All bodies are JSON unless noted. Ids are integers. Times are RFC 3339 strings (UTC).

Live events: `GET /api/events?token=<token>` is Server-Sent Events. Each event is `data: {"kind": "...", ...}`.
Kinds: `crawl_progress {crawl_id, pages_done, queued, errors, status}`, `crawl_done {crawl_id}`, `visibility_progress {run_id, done, total}`, `visibility_done {run_id}`, `automation_run {automation_id, run_id, status}`, `log {level, message}`.

## Overview
- `GET /api/health` → `{ok:true, version}`
- `GET /api/about` → `{name, version, author, linkedin, github, data_dir, db_path}`
- `GET /api/overview` → `{sites, crawls, pages, issues:{critical,high,medium,low,info}, latest_crawls:[Crawl], visibility_runs, providers, mcp_servers, automations, recent_findings:[Finding] (max 10, highest severity first)}`

## Sites
- `GET /api/sites` → `[Site]`
- `POST /api/sites` `{url, name?, brand?, competitors?:[string], aliases?:[string]}` → `Site`
- `PUT /api/sites/:id` same body → `Site`
- `DELETE /api/sites/:id` → `{ok:true}`
- `Site = {id, url, host, name, brand, competitors:[string], aliases:[string], created_at, last_crawl_id|null, last_score|null}`

## Crawls (crawler + technical audit)
- `POST /api/crawls` `{site_id, max_pages?:500, max_depth?:10, concurrency?:8, delay_ms?:0, respect_robots?:true, allow_private?:false, user_agent?:string}` → `Crawl`
- `GET /api/crawls?site_id=` → `[Crawl]` newest first
- `GET /api/crawls/:id` → `Crawl`
- `POST /api/crawls/:id/cancel` → `{ok:true}`
- `GET /api/crawls/:id/pages?limit=&offset=&q=` → `{total, items:[Page]}`
- `GET /api/crawls/:id/findings?severity=&code=` → `{summary:{critical,high,medium,low,info}, items:[Finding]}`
- `GET /api/crawls/:id/report?format=html|md|json|csv` → file body (Content-Type set; `Content-Disposition: attachment`)
- `Crawl = {id, site_id, start_url, status:"queued"|"running"|"done"|"cancelled"|"failed", pages_done, queued, errors, score|null, started_at, finished_at|null, settings:{...}, error|null}`
- `Page = {id, url, final_url, status, depth, redirect_chain:[{url,status}], content_type, bytes, load_ms, title, meta_description, h1:[string], canonical, robots_meta, indexable:bool, word_count, inlinks, outlinks_internal, outlinks_external, images, images_missing_alt, schema_types:[string], lang, hreflang:[{lang,url}], og:{title,description,image}, in_sitemap:bool}`
- `Finding = {id, code, category:"crawl"|"technical"|"content"|"links"|"schema"|"security"|"aeo"|"geo"|"ai-access", severity:"critical"|"high"|"medium"|"low"|"info", url, title, explanation, evidence, why, fix, example, auto_fix:bool, impact, verify}`
- Score note: `score` is HEO's own health score (0-100), not a Google metric. Show that label in the UI.

## Single-page analysis (no crawl needed)
- `POST /api/analyze/page` `{url, allow_private?}` → `{url, status, load_ms, page:Page-like, seo:{score, findings:[Finding]}, aeo:AeoReport, geo:GeoReport}`
- `POST /api/aeo/audit` `{url}` → `AeoReport = {url, score, questions:[{question, answer|null, answer_words}], has_faq_schema, has_howto_schema, lists, tables, definitions, readability:{flesch, grade_label}, findings:[Finding], faq_jsonld|null}`
- `POST /api/geo/readiness` `{url}` → `GeoReport = {url, score, signals:[{name, ok:bool, detail}], ai_access:AiAccess, findings:[Finding]}`
- `POST /api/ai-access` `{url}` → `AiAccess = {robots_url, robots_found, llms_txt_found, llms_full_found, bots:[{bot, owner, purpose, allowed:bool, rule|null}], content_signal|null}`

## llms.txt
- `POST /api/llms/generate` `{site_id? , crawl_id?, url?, full?:bool}` → `{llms_txt, llms_full_txt|null, pages_used}` (needs a finished crawl of the site, or crawls `url` quickly with max 50 pages)
- `POST /api/llms/validate` `{url?|text?}` → `{valid:bool, errors:[string], warnings:[string], sections:[{name, links}]}`

## Schema (structured data)
- `GET /api/schema/types` → `[{type, required:[string], recommended:[string]}]`
- `POST /api/schema/generate` `{type, fields:{...}}` → `{jsonld:object, script_tag:string, warnings:[string]}`
- `POST /api/schema/validate` `{url?|jsonld?}` → `{items:[{type, errors:[string], warnings:[string], raw:object}]}`

## Keywords
- `GET /api/keywords?site_id=` → `[Keyword]`
- `POST /api/keywords` `{site_id, keywords:[string], group?}` → `[Keyword]`
- `POST /api/keywords/import` `{site_id, csv}` (first column keyword; optional `group` column) → `{imported}`
- `DELETE /api/keywords/:id`
- `POST /api/keywords/cluster` `{site_id}` → `{clusters:[{label, keywords:[string]}]}`
- `GET /api/keywords/cannibalization?site_id=` → `[{keyword, pages:[url]}]` (uses the site's latest crawl)
- `Keyword = {id, site_id, keyword, group, intent:"informational"|"commercial"|"transactional"|"navigational"|"local", is_question:bool, volume|null, difficulty|null, source:"manual"|"import"|provider name}`  — volume/difficulty stay null unless a data provider filled them. Never show made-up numbers.

## AI providers
- `GET /api/providers` → `[Provider]` (never includes the key; has `has_key:bool`)
- `POST /api/providers` `{name, kind:"openai"|"openai_compatible"|"anthropic"|"gemini"|"ollama"|"openrouter"|"perplexity", base_url?, model, api_key?, web_search?:bool}` → `Provider`
- `DELETE /api/providers/:id`
- `POST /api/providers/:id/test` → `{ok, latency_ms, sample|null, error|null}`
- `GET /api/providers/presets` → `[{kind, name, base_url, default_model, needs_key, supports_citations}]`

## Prompts & AI visibility (GEO)
- `GET /api/prompts?site_id=` → `[Prompt]`
- `POST /api/prompts` `{site_id, texts:[string], category?}` → `[Prompt]`
- `POST /api/prompts/generate` `{site_id, category, topics?:[string], location?}` → `{suggestions:[string]}` (template based, not saved until POST /api/prompts)
- `DELETE /api/prompts/:id`
- `Prompt = {id, site_id, text, category, created_at}`
- `POST /api/visibility/runs` `{site_id, provider_ids:[int], prompt_ids:[int], samples?:1}` → `VisibilityRun`
- `GET /api/visibility/runs?site_id=` → `[VisibilityRun]`
- `GET /api/visibility/runs/:id` → `VisibilityRun & {responses:[AiResponse], metrics:Metrics}`
- `VisibilityRun = {id, site_id, status, total, done, created_at, finished_at|null}`
- `AiResponse = {id, prompt, provider, model, sample, text, error|null, latency_ms, citations:[{url, domain, source:"native"|"text"}], mentions:[{name, is_brand:bool, position, sentiment:"positive"|"neutral"|"negative"}], brand_mentioned:bool, brand_cited:bool}`
- `Metrics = {responses, brand_mention_rate, brand_citation_rate, share_of_voice:[{name, mentions, share}], top_cited_domains:[{domain, count}], by_provider:[{provider, responses, mention_rate, citation_rate}]}`

## MCP hub
- `GET /api/mcp/catalog` → `[{name, title, description, read_only:bool, destructive:bool, input_schema}]` (HEO's own MCP tools)
- `GET /api/mcp/servers` → `[McpServer]`
- `POST /api/mcp/servers` `{name, transport:"stdio"|"http", command?, args?:[string], url?, headers?:{}, expose?:bool}` → `McpServer`
- `DELETE /api/mcp/servers/:id`
- `POST /api/mcp/servers/:id/connect` → `{ok, server_info, protocol_version, tools:[{name, description, input_schema}], resources:[{uri,name}], prompts:[{name}], error|null}`
- `POST /api/mcp/servers/:id/call` `{tool, arguments:{}}` → `{ok, result|null, error|null, ms}`
- `GET /api/mcp/log?limit=50` → `[{id, direction:"in"|"out", server, tool, ok, ms, at, summary}]`
- `GET /api/mcp/config` → `{stdio_command, http_url, token_hint, claude_desktop_json, opencode_json}` (copy-paste snippets)
- `McpServer = {id, name, transport, command, args, url, expose, last_status|null, tool_count|null}`

## Automations
- `GET /api/automations` → `[Automation]`
- `POST /api/automations` `{name, site_id, steps:["crawl","audit_report","llms","ai_access","visibility"], every_hours:int, provider_ids?:[int], enabled?:true}` → `Automation`
- `PUT /api/automations/:id` `{enabled?, every_hours?, steps?, name?}`
- `DELETE /api/automations/:id`
- `POST /api/automations/:id/run` → `{run_id}`
- `GET /api/automations/:id/runs` → `[{id, status, started_at, finished_at|null, log:[string]}]`
- `Automation = {id, name, site_id, steps, every_hours, enabled, next_run_at, last_run_at|null, last_status|null}`

## Settings
- `GET /api/settings` → `{data_dir, api_port, allow_private_default, mcp_allow_writes, user_agent}`
- `PUT /api/settings` partial body of the above (except data_dir)

## Stage 2 additions (0.2.0)
- Integrations: `GET /api/integrations` → `[{name, title, gives, help, cost, fields:[{name,label,secret,set,value|null}], configured, connected, meta}]` · `PUT /api/integrations/:name` `{field: value}` · `DELETE /api/integrations/:name` · `POST /api/integrations/:name/test` → `{ok, message, ms}`. Names: pagespeed, dataforseo, serpapi, google, bing (lighthouse, browser are detected, read-only).
- Google: `POST /api/integrations/google/auth-url` → `{auth_url}`; the browser returns to `GET /oauth/google/callback` (state-checked). `GET /api/google/gsc-sites`, `GET /api/google/ga4-properties`, `GET /api/bing/sites`.
- Site links: `GET|PUT /api/sites/:id/links` `{gsc_property, ga4_property, bing_site}`.
- Analytics: `POST /api/analytics/gsc` `{site_id, dimension, days, limit}` · `POST /api/analytics/ga4` `{site_id, days}` · `POST /api/analytics/bing` `{site_id}`.
- Core Web Vitals: `POST /api/cwv` `{url, strategy: mobile|desktop, source: auto|pagespeed|lighthouse}` · `GET /api/cwv?site_id=|url=` (history).
- Ranks: `POST /api/ranks/check` `{site_id, keywords?, location?, language?, device?, provider?}` · `GET /api/ranks?site_id=` · `GET /api/ranks/competitors?site_id=`.
- Keyword data: `POST /api/keywords/data` `{site_id, location?, language?}`.
- Compare: `GET /api/crawls/compare?before=&after=`.
- Reports: `format` also accepts `xlsx` and `pdf`. Crawls accept `render_js: true`.

## Stage 3 additions (0.3.0)
| Method | Path | Body / query | Notes |
|---|---|---|---|
| POST | /api/content/analyze | `{url \| html \| text, keyword?, site_id?}` | Offline analysis |
| POST | /api/content/generate | `{kind: brief\|outline\|draft\|rewrite\|metadata\|faq, provider_id, site_id?, keyword?, source_text?, instruction?, url?}` | Saves a document |
| GET/POST | /api/content/docs | `?site_id=` / `{id?, body, title?, keyword?, status?, note?}` | List / create or save a version |
| GET/DELETE | /api/content/docs/{id} | | With versions |
| GET | /api/content/versions/{id} | | One version's text |
| POST | /api/content/html | `{markdown}` | Markdown → HTML |
| GET | /api/backlinks?site_id= | | Stored data, no API call |
| POST | /api/backlinks/refresh | `{site_id, limit?}` | DataForSEO (paid) |
| POST | /api/backlinks/gap | `{site_id, competitors?[]}` | DataForSEO (paid) |
| GET/POST | /api/link-monitor | `?site_id=` / `{site_id, urls[] \| csv}` | |
| DELETE | /api/link-monitor/{id} | | |
| POST | /api/link-monitor/check | `{site_id}` | Free |
| GET/DELETE | /api/cms/{site} | | Status / disconnect |
| POST | /api/cms/connect | `{site_id, kind: wordpress\|shopify, base_url, username?, app_password?, access_token?}` | Sealed in the vault |
| POST | /api/cms/{site}/test | | |
| GET | /api/cms/{site}/items | `?type=post\|page\|product&search=` | |
| GET | /api/cms/{site}/item | `?type=&id=` | Current field values |
| GET | /api/cms/{site}/changes | `?status=` | |
| POST | /api/cms/changes | `{site_id, item_type, item_id, field, value, note?}` or `{site_id, field: "new_draft", title, value}` | Proposes; never publishes |
| GET | /api/cms/changes/{id} | | Includes `diff` |
| POST | /api/cms/changes/{id}/reject | | |
| POST | /api/cms/changes/{id}/publish | `{confirm: true, force?}` | Refuses a stale change unless `force` |
| POST | /api/cms/changes/{id}/rollback | `{confirm: true}` | |

## Stage 4 additions (0.4.0)
| Method | Path | Notes |
|---|---|---|
| GET | /api/agent/playbooks, /api/agent/playbooks/{name} | Plugin playbooks use `plugin~name` |
| GET | /api/agent/setup | AGENTS.md text and MCP config snippets |
| GET | /api/agent/snapshot?site_id=, /api/agent/plan?site_id= | |
| GET/POST | /api/clients | `{name, url? \| site_id?, contact?, hourly_rate?, currency?, notes?}` |
| GET/PUT/DELETE | /api/clients/{id} | |
| POST | /api/clients/{id}/targets | `{keywords[], target_position?, engines?[]}` |
| DELETE | /api/clients/targets/{id} | |
| POST | /api/clients/{id}/estimate | `{hourly_rate?, months?, monthly_hours?}` |
| GET | /api/clients/{id}/opportunities, /progress, /report.html | |
| POST | /api/clients/{id}/requests, /requests-from-plan | |
| PUT/DELETE | /api/requests/{id} | `{status: open\|in_progress\|done\|cancelled, actual_hours?, ...}` |
| GET | /api/alerts?site_id=&unread=1 | |
| POST | /api/alerts/check `{site_id}`, /api/alerts/read `{ids?}` | |
| GET/POST | /api/plugins | POST `{manifest}` (object or JSON text) or `{zip_base64}`; installs disabled |
| GET/DELETE | /api/plugins/{id} | |
| POST | /api/plugins/{id}/enable `{enabled}`, /api/plugins/{id}/run/{workflow} `{inputs…}` | |
| GET | /api/plugins/{id}/runs | |

## Stage 5 additions (0.5.0)
| Method | Path | Notes |
|---|---|---|
| POST | /api/crawls/{id}/pause, /api/crawls/{id}/resume | `/cancel` on a paused crawl finishes it with the pages crawled so far |
| GET | /api/mentions?site_id=&unlinked=1 | |
| POST | /api/mentions/scan | `{site_id, queries?[], location?, check_links?}` (DataForSEO or SerpApi) |
| GET/POST | /api/deliveries | email: `{kind:"email", name, to, from, smtp_host, smtp_port?, username?, password?, tls?: starttls\|tls\|none, events?}`; webhook: `{kind:"webhook", name, url, format?: generic\|slack\|discord\|teams, events?}` |
| DELETE | /api/deliveries/{id} | |
| POST | /api/deliveries/{id}/enable `{enabled}`, /api/deliveries/{id}/test | |
| POST | /api/deliveries/send-report `{site_id}` | |
| POST | /api/cms/connect | also `kind: "ghost"` (`base_url`, `access_token` = Admin API key) and `kind: "webflow"` (`base_url` = site ID, `access_token`) |

## Stage 6 additions (0.6.0)
| Method | Path | What |
|---|---|---|
| POST | `/api/providers/models` | Live model list: `{provider_id}` or `{kind, base_url?, api_key?}` |
| PUT | `/api/providers/{id}` | Change a provider's model, name or web-search flag |
| GET | `/api/sites/{id}/locations` | Business locations |
| POST | `/api/locations` | Add a location `{site_id, name, business_type, street, city, region, postal_code, country, phone, page_url, lat, lng, hours:[{days,opens,closes}], price_range}` |
| GET/PUT/DELETE | `/api/locations/{id}` | One location |
| GET | `/api/locations/{id}/schema` | LocalBusiness JSON-LD and script tag |
| POST | `/api/sites/{id}/local-audit` | Location pages + NAP consistency `{max_pages}` |
| GET | `/api/auth/status` | `{team, loopback}` (no token needed) |
| POST | `/api/auth/login` | `{email, password}` → `{token, expires_at, user}` (no token needed) |
| POST | `/api/auth/logout` | Ends the current sign-in |
| GET | `/api/auth/me` | `{user, role}` |
| GET/POST | `/api/team/users` | Users (admin only) |
| PUT/DELETE | `/api/team/users/{id}` | `{role?, disabled?, name?, password?}` |
| GET | `/api/team/activity?limit=&actor=` | Activity log |

Roles: **admin** everything; **editor** everything except publishing/rollback, settings, keys (providers, integrations, CMS connections, delivery, plugins, MCP servers), deleting sites, team and `/mcp`; **viewer** read-only. Refusals return 403 and are logged.
