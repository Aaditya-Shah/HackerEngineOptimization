# HEO and MCP

HEO speaks the Model Context Protocol in both directions. JSON-RPC 2.0 is implemented directly (no SDK), with
protocol negotiation for revisions 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05 (the client's revision is echoed when supported, otherwise the newest).

## HEO as a server
- **stdio:** `heo mcp serve` (newline-delimited JSON on stdin/stdout; logs never touch stdout). This is also the plain-MCP shape Nex Hub expects (`<exe> mcp serve`).
- **Streamable HTTP:** `heo serve` (or `heo mcp serve --transport http`) → `POST http://127.0.0.1:7878/mcp`
  - `Authorization: Bearer <token>` (`heo token`), `Mcp-Session-Id` returned by `initialize`, `DELETE /mcp` ends a session.
  - Replies with `application/json`; when the client accepts `text/event-stream` and passes `_meta.progressToken`, the reply is an SSE stream of `notifications/progress` followed by the response.
  - `GET /mcp` returns 405 (no server-initiated stream). Host and Origin are validated; loopback-only by default.
- **Capabilities:** tools (40), resources (`heo://sites`, `heo://crawls/{id}/findings|pages|report.md`, `heo://visibility/{id}`) with templates, prompts (`full_site_audit`, `ai_visibility_plan`), logging/setLevel, ping.
- **Safety:** every call is schema-validated; tools that change data obey Settings → "MCP allow writes"; `seo_delete_site` needs `confirm: true`; keys are never returned; every call is logged (MCP Hub → Log).

### Claude Desktop
```json
{ "mcpServers": { "heo": { "command": "C:\\Tools\\HEO\\heo.exe", "args": ["mcp", "serve"] } } }
```
### OpenCode
```json
{ "mcp": { "heo": { "type": "local", "command": ["C:\\Tools\\HEO\\heo.exe", "mcp", "serve"], "enabled": true } } }
```
`heo mcp config` prints these with the right path.

## HEO as a client
```bash
heo mcp add fs --command npx --args -y @modelcontextprotocol/server-filesystem ./site
heo mcp add remote --url https://mcp.example.test/mcp --header "Authorization: Bearer XYZ"
heo mcp connect fs            # initialize + tools/resources/prompts
heo mcp call fs read_file --args '{"path":"./site/index.html"}'
```
Or MCP Hub → External servers in the app. Results from external servers are shown as untrusted data.

### Bridge
Mark a server **expose** (`--expose`) and its tools appear in HEO's own MCP server as `ext__<server>__<tool>`, so one agent connected to HEO can use SEO tools and, for example, a filesystem or Git server through one connection. Bridged calls also obey "MCP allow writes" and are logged.

## Tool catalog
`heo mcp tools` lists all of them: seo_list_sites, seo_add_site, seo_delete_site, seo_crawl_website, seo_get_findings, seo_check_broken_links, seo_audit_page, seo_analyze_metadata, seo_analyze_schema, seo_analyze_robots, seo_generate_sitemap, seo_keyword_add, seo_keyword_cluster, seo_keyword_cannibalization, aeo_audit_page, aeo_generate_faq, geo_audit_page, geo_generate_prompts, geo_add_prompts, geo_run_visibility_test, geo_get_visibility, geo_list_providers, llms_generate, llms_validate, content_generate_structured_data, report_generate, automation_list, automation_create, automation_run, mcp_list_external_tools, seo_core_web_vitals, seo_track_rankings, seo_rank_overview, seo_serp_competitors, seo_keyword_data, seo_compare_crawls, analytics_search_performance, analytics_traffic, analytics_bing_queries, integrations_status, content_analyze, content_generate, content_list_documents, content_get_document, content_find_internal_links, seo_backlink_refresh, seo_backlinks, seo_backlink_gap, seo_link_monitor, cms_list_items, cms_get_item, cms_propose_change, cms_list_changes, cms_publish_change, cms_rollback_change, agent_playbooks, agent_playbook, agent_site_snapshot, agent_optimization_plan, client_list, client_get, client_create, client_add_targets, client_estimate, client_opportunities, client_progress, client_add_change_request, client_update_change_request, client_requests_from_plan, alerts_check, alerts_list, plugins_list, seo_crawl_pause, seo_crawl_resume, brand_mentions_scan, brand_mentions_list, delivery_list, delivery_send_report, local_locations, local_location_add, local_location_schema, local_seo_audit, and one `plugin__<id>__<workflow>` per enabled plugin workflow.

### Playbooks for your agent
Prompts `heo_system`, `heo_full_site_optimization`, `heo_ai_search`, `heo_client_delivery`, `heo_content_and_pr`, `heo_publishing_safety` and `optimize_site` (needs `site_id`), and resources `heo://playbooks/<name>`. `heo agent setup --dir <project>` writes AGENTS.md and opencode.json.

### Team servers
On a team server (`heo serve --bind 0.0.0.0`), `/mcp` accepts the owner's API token or an **admin** user's sign-in token; editors and viewers can't use MCP.

### Publishing safety
Agents can always **propose** a CMS change (`cms_propose_change`); it waits in HEO's Publishing screen with a before/after diff. `cms_publish_change` and `cms_rollback_change` are refused unless the user turns on **Settings → Let MCP clients publish approved changes** and the call passes `confirm=true`. Before writing, HEO re-reads the live value and refuses if it changed since the proposal.
