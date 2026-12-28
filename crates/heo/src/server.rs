//! HTTP server: REST API, live events (SSE), the embedded UI and the MCP Streamable HTTP endpoint.
use axum::{
    body::Body,
    extract::{Path, Query, Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{sse::{Event, KeepAlive, Sse}, IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use futures::stream::Stream;
use heo_engine::{app::{err_status, App}, mcp};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashMap, convert::Infallible, net::SocketAddr, sync::Arc};

const INDEX: &str = include_str!("../../../ui/index.html");
const CSS: &str = include_str!("../../../ui/app.css");
const JS: &str = include_str!("../../../ui/app.js");

#[derive(Clone)]
pub struct Ctx { pub app: App, pub loopback: bool, pub sessions: Arc<parking_lot::Mutex<std::collections::HashSet<String>>> }

type R = Result<Response, Response>;

fn qi(q: &HashMap<String, String>, k: &str) -> Option<i64> { q.get(k).and_then(|s| s.parse().ok()) }

fn fail(e: anyhow::Error) -> Response {
    let code = StatusCode::from_u16(err_status(&e)).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (code, Json(json!({"error": e.to_string()}))).into_response()
}

fn j<T: serde::Serialize>(r: anyhow::Result<T>) -> R { r.map(|v| Json(serde_json::to_value(v).unwrap_or(Value::Null)).into_response()).map_err(fail) }

pub fn router(ctx: Ctx) -> Router {
    let api = Router::new()
        .route("/health", get(|| async { Json(json!({"ok": true, "version": heo_engine::VERSION})) }))
        .route("/about", get(|State(c): State<Ctx>| async move { Json(c.app.about()) }))
        .route("/overview", get(|State(c): State<Ctx>| async move { j(c.app.overview()) }))
        .route("/settings", get(|State(c): State<Ctx>| async move { Json(c.app.settings()) }).put(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.update_settings(&b)) }))
        .route("/sites", get(|State(c): State<Ctx>| async move { j(c.app.list_sites()) }).post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.create_site(&b)) }))
        .route("/sites/{id}", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.get_site(id)) })
            .put(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.update_site(id, &b)) })
            .delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_site(id)) }))
        .route("/crawls", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.list_crawls(q.get("site_id").and_then(|s| s.parse().ok()))) })
            .post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.start_crawl(&b)) }))
        .route("/crawls/{id}", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.get_crawl(id)) }))
        .route("/crawls/{id}/cancel", post(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.cancel_crawl(id)) }))
        .route("/crawls/{id}/pages", get(|State(c): State<Ctx>, Path(id): Path<i64>, Query(q): Query<HashMap<String, String>>| async move {
            j(c.app.pages(id, q.get("limit").and_then(|s| s.parse().ok()).unwrap_or(200), q.get("offset").and_then(|s| s.parse().ok()).unwrap_or(0), q.get("q").map(|s| s.as_str()))) }))
        .route("/crawls/{id}/findings", get(|State(c): State<Ctx>, Path(id): Path<i64>, Query(q): Query<HashMap<String, String>>| async move {
            j(c.app.findings(id, q.get("severity").map(|s| s.as_str()), q.get("code").map(|s| s.as_str()))) }))
        .route("/crawls/{id}/report", get(report))
        .route("/analyze/page", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.analyze_page(b["url"].as_str().unwrap_or(""), b["allow_private"].as_bool()).await) }))
        .route("/aeo/audit", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.aeo_audit(b["url"].as_str().unwrap_or("")).await) }))
        .route("/geo/readiness", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.geo_readiness(b["url"].as_str().unwrap_or("")).await) }))
        .route("/ai-access", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.ai_access(b["url"].as_str().unwrap_or("")).await) }))
        .route("/llms/generate", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.llms_generate(&b).await) }))
        .route("/llms/validate", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.llms_validate(&b).await) }))
        .route("/schema/types", get(|State(c): State<Ctx>| async move { Json(c.app.schema_types()) }))
        .route("/schema/generate", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.schema_generate(&b)) }))
        .route("/schema/validate", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.schema_validate(&b).await) }))
        .route("/keywords", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.list_keywords(q.get("site_id").and_then(|s| s.parse().ok()).unwrap_or(0))) })
            .post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.create_keywords(&b)) }))
        .route("/keywords/import", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.import_keywords(&b)) }))
        .route("/keywords/cluster", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.cluster_keywords(b["site_id"].as_i64().unwrap_or(0))) }))
        .route("/keywords/cannibalization", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.cannibalization(q.get("site_id").and_then(|s| s.parse().ok()).unwrap_or(0))) }))
        .route("/keywords/{id}", delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_keyword(id)) }))
        .route("/providers", get(|State(c): State<Ctx>| async move { j(c.app.list_providers()) }).post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.create_provider(&b)) }))
        .route("/providers/presets", get(|State(c): State<Ctx>| async move { Json(c.app.presets()) }))
        .route("/providers/{id}", delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_provider(id)) })
            .put(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.update_provider(id, &b)) }))
        .route("/providers/models", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.provider_models(&b).await) }))
        .route("/providers/{id}/test", post(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.test_provider(id).await) }))
        .route("/prompts", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.list_prompts(q.get("site_id").and_then(|s| s.parse().ok()).unwrap_or(0))) })
            .post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.create_prompts(&b)) }))
        .route("/prompts/generate", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.generate_prompts(&b)) }))
        .route("/prompts/{id}", delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_prompt(id)) }))
        .route("/visibility/runs", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.list_runs(q.get("site_id").and_then(|s| s.parse().ok()))) })
            .post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.start_visibility(&b)) }))
        .route("/visibility/runs/{id}", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.get_run(id, true)) }))
        .route("/mcp/catalog", get(|| async { Json(mcp::tools::catalog()) }))
        .route("/mcp/config", get(mcp_config))
        .route("/mcp/servers", get(|State(c): State<Ctx>| async move { j(c.app.list_mcp_servers()) }).post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.create_mcp_server(&b)) }))
        .route("/mcp/servers/{id}", delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_mcp_server(id).await) }))
        .route("/mcp/servers/{id}/connect", post(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.connect_mcp_server(id).await) }))
        .route("/mcp/servers/{id}/call", post(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move {
            j(c.app.call_mcp_tool(id, b["tool"].as_str().unwrap_or(""), b.get("arguments").unwrap_or(&json!({}))).await) }))
        .route("/mcp/log", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.mcp_log(q.get("limit").and_then(|s| s.parse().ok()).unwrap_or(50))) }))
        .route("/automations", get(|State(c): State<Ctx>| async move { j(c.app.list_automations()) }).post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.create_automation(&b)) }))
        .route("/automations/{id}", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.get_automation(id)) })
            .put(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.update_automation(id, &b)) })
            .delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_automation(id)) }))
        .route("/automations/{id}/run", post(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.run_automation_now(id)) }))
        .route("/automations/{id}/runs", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.automation_runs(id)) }))
        .route("/events", get(events))
        .route("/integrations", get(|State(c): State<Ctx>| async move { j(c.app.list_integrations()) }))
        .route("/integrations/{name}", axum::routing::put(|State(c): State<Ctx>, Path(n): Path<String>, Json(b): Json<Value>| async move { j(c.app.set_integration(&n, &b)) })
            .delete(|State(c): State<Ctx>, Path(n): Path<String>| async move { j(c.app.delete_integration(&n)) }))
        .route("/integrations/{name}/test", post(|State(c): State<Ctx>, Path(n): Path<String>| async move { j(c.app.test_integration(&n).await) }))
        .route("/integrations/google/auth-url", post(google_auth_url))
        .route("/google/gsc-sites", get(|State(c): State<Ctx>| async move { j(heo_engine::google::gsc_sites(&c.app).await) }))
        .route("/google/ga4-properties", get(|State(c): State<Ctx>| async move { j(c.app.ga4_properties().await) }))
        .route("/bing/sites", get(|State(c): State<Ctx>| async move { j(heo_engine::google::bing_sites(&c.app).await) }))
        .route("/sites/{id}/links", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.site_links(id)) })
            .put(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.set_site_links(id, &b)) }))
        .route("/analytics/gsc", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.gsc_performance(&b).await) }))
        .route("/analytics/ga4", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.ga4_traffic(&b).await) }))
        .route("/analytics/bing", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.bing_queries(&b).await) }))
        .route("/cwv", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.cwv_history(q.get("site_id").and_then(|s| s.parse().ok()), q.get("url").map(|s| s.as_str()))) })
            .post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.core_web_vitals(&b).await) }))
        .route("/ranks/check", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.check_ranks(&b).await) }))
        .route("/ranks", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.rank_overview(q.get("site_id").and_then(|s| s.parse().ok()).unwrap_or(0))) }))
        .route("/ranks/competitors", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.serp_competitors(q.get("site_id").and_then(|s| s.parse().ok()).unwrap_or(0))) }))
        .route("/keywords/data", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.keyword_data(&b).await) }))
        .route("/crawls/compare", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move {
            j(c.app.compare_crawls(q.get("before").and_then(|s| s.parse().ok()).unwrap_or(0), q.get("after").and_then(|s| s.parse().ok()).unwrap_or(0))) }))
        // ---- stage 3: content studio ----
        .route("/content/analyze", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.content_analyze(&b).await) }))
        .route("/content/generate", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.content_generate(&b).await) }))
        .route("/content/docs", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.list_docs(qi(&q, "site_id"))) })
            .post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.save_doc(&b)) }))
        .route("/content/docs/{id}", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.get_doc(id)) })
            .delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_doc(id)) }))
        .route("/content/versions/{id}", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.doc_version(id)) }))
        .route("/content/html", post(|Json(b): Json<Value>| async move { Json(json!({"html": heo_engine::content::markdown_to_html(b["markdown"].as_str().unwrap_or(""))})) }))
        // ---- backlinks ----
        .route("/backlinks", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.backlinks_overview(qi(&q, "site_id").unwrap_or(0))) }))
        .route("/backlinks/refresh", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.backlinks_refresh(&b).await) }))
        .route("/backlinks/gap", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.backlink_gap(&b).await) }))
        .route("/link-monitor", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.link_monitor_list(qi(&q, "site_id").unwrap_or(0))) })
            .post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.link_monitor_add(&b)) }))
        .route("/link-monitor/{id}", delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.link_monitor_remove(id)) }))
        .route("/link-monitor/check", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.link_monitor_check(b["site_id"].as_i64().unwrap_or(0)).await) }))
        // ---- stage 5 ----
        .route("/crawls/{id}/pause", post(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.pause_crawl(id)) }))
        .route("/crawls/{id}/resume", post(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.resume_crawl(id)) }))
        .route("/mentions", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.list_mentions(qi(&q, "site_id").unwrap_or(0), q.get("unlinked").map(|s| s == "1" || s == "true").unwrap_or(false))) }))
        .route("/mentions/scan", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.scan_mentions(&b).await) }))
        .route("/deliveries", get(|State(c): State<Ctx>| async move { j(c.app.list_deliveries()) }).post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.create_delivery(&b)) }))
        .route("/deliveries/{id}", delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_delivery(id)) }))
        .route("/deliveries/{id}/enable", post(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.set_delivery_enabled(id, b["enabled"] != false)) }))
        .route("/deliveries/{id}/test", post(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.test_delivery(id).await) }))
        .route("/deliveries/send-report", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move {
            let sid = b["site_id"].as_i64().unwrap_or(0);
            match c.app.site_digest(sid) { Ok((s, t, h)) => j(c.app.deliver("reports", &s, &t, Some(&h), &json!({"site_id": sid})).await), Err(e) => Err(fail(e)) } }))
        // ---- stage 4: agent layer ----
        .route("/agent/playbooks", get(|State(c): State<Ctx>| async move { Json(json!(c.app.playbooks())) }))
        .route("/agent/playbooks/{name}", get(|State(c): State<Ctx>, Path(name): Path<String>| async move { j(c.app.playbook(&name.replace("~", "/")).map(|t| json!({"name": name, "text": t}))) }))
        .route("/agent/setup", get(|State(c): State<Ctx>| async move { let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "heo".into()); j(c.app.agent_setup(&exe)) }))
        .route("/agent/snapshot", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.site_snapshot(qi(&q, "site_id").unwrap_or(0))) }))
        .route("/agent/plan", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.optimization_plan(qi(&q, "site_id").unwrap_or(0))) }))
        // ---- clients ----
        .route("/clients", get(|State(c): State<Ctx>| async move { j(c.app.list_clients()) }).post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.create_client(&b)) }))
        .route("/clients/{id}", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.client(id)) })
            .put(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.update_client(id, &b)) })
            .delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_client(id)) }))
        .route("/clients/{id}/targets", post(|State(c): State<Ctx>, Path(id): Path<i64>, Json(mut b): Json<Value>| async move { b["client_id"] = json!(id); j(c.app.client_add_targets(&b)) }))
        .route("/clients/targets/{id}", delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.client_remove_target(id)) }))
        .route("/clients/{id}/estimate", post(|State(c): State<Ctx>, Path(id): Path<i64>, Json(mut b): Json<Value>| async move { b["client_id"] = json!(id); j(c.app.client_estimate(&b)) }))
        .route("/clients/{id}/opportunities", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.client_opportunities(id)) }))
        .route("/clients/{id}/progress", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.client_progress(id)) }))
        .route("/clients/{id}/report.html", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move {
            match c.app.client_report_html(id) { Ok(h) => Ok(([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CONTENT_DISPOSITION, "attachment; filename=\"client-report.html\"")], h).into_response()), Err(e) => Err(fail(e)) } }))
        .route("/clients/{id}/requests", post(|State(c): State<Ctx>, Path(id): Path<i64>, Json(mut b): Json<Value>| async move { b["client_id"] = json!(id); j(c.app.add_change_request(&b)) }))
        .route("/clients/{id}/requests-from-plan", post(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.change_requests_from_plan(id, b["max"].as_u64().unwrap_or(10) as usize)) }))
        .route("/requests/{id}", axum::routing::put(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.update_change_request(id, &b)) })
            .delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_change_request(id)) }))
        // ---- alerts ----
        .route("/alerts", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.list_alerts(qi(&q, "site_id"), q.get("unread").map(|s| s == "1" || s == "true").unwrap_or(false))) }))
        .route("/alerts/check", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.check_alerts(b["site_id"].as_i64().unwrap_or(0))) }))
        .route("/alerts/read", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.mark_alerts_read(b["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_i64()).collect()))) }))
        // ---- plugins ----
        .route("/plugins", get(|State(c): State<Ctx>| async move { j(c.app.list_plugins()) })
            .post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.install_plugin(&b)) }).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)))
        .route("/plugins/{id}", get(|State(c): State<Ctx>, Path(id): Path<String>| async move { j(c.app.plugin(&id)) })
            .delete(|State(c): State<Ctx>, Path(id): Path<String>| async move { j(c.app.uninstall_plugin(&id).await) }))
        .route("/plugins/{id}/enable", post(|State(c): State<Ctx>, Path(id): Path<String>, Json(b): Json<Value>| async move { j(c.app.set_plugin_enabled(&id, b["enabled"] != false).await) }))
        .route("/plugins/{id}/run/{wf}", post(|State(c): State<Ctx>, Path((id, wf)): Path<(String, String)>, Json(b): Json<Value>| async move { j(c.app.run_workflow(&id, &wf, &b).await) }))
        .route("/plugins/{id}/runs", get(|State(c): State<Ctx>, Path(id): Path<String>| async move { j(c.app.plugin_runs(&id)) }))
        // ---- CMS publishing (propose → preview → publish → rollback) ----
        .route("/cms/{site}", get(|State(c): State<Ctx>, Path(site): Path<i64>| async move { j(c.app.cms_status(site)) })
            .delete(|State(c): State<Ctx>, Path(site): Path<i64>| async move { j(c.app.cms_disconnect(site)) }))
        .route("/cms/connect", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.cms_connect(&b)) }))
        .route("/cms/{site}/test", post(|State(c): State<Ctx>, Path(site): Path<i64>| async move { j(c.app.cms_test(site).await) }))
        .route("/cms/{site}/items", get(|State(c): State<Ctx>, Path(site): Path<i64>, Query(q): Query<HashMap<String, String>>| async move {
            j(c.app.cms_items(site, q.get("type").map(|s| s.as_str()).unwrap_or("post"), q.get("search").map(|s| s.as_str())).await) }))
        .route("/cms/{site}/item", get(|State(c): State<Ctx>, Path(site): Path<i64>, Query(q): Query<HashMap<String, String>>| async move {
            j(c.app.cms_item(site, q.get("type").map(|s| s.as_str()).unwrap_or("post"), q.get("id").map(|s| s.as_str()).unwrap_or("")).await) }))
        .route("/cms/{site}/changes", get(|State(c): State<Ctx>, Path(site): Path<i64>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.cms_changes(site, q.get("status").map(|s| s.as_str()))) }))
        .route("/cms/changes", post(|State(c): State<Ctx>, Json(mut b): Json<Value>| async move { b["proposed_by"] = json!("user"); j(c.app.cms_propose(&b).await) }))
        .route("/cms/changes/{id}", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.cms_change(id)) }))
        .route("/cms/changes/{id}/reject", post(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.cms_reject(id)) }))
        .route("/cms/changes/{id}/publish", post(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move {
            if b["confirm"] != true { return j::<Value>(Err(heo_engine::app::bad("publishing needs {\"confirm\": true}"))); }
            j(c.app.cms_publish(id, b["force"] == true).await) }))
        .route("/auth/status", get(|State(c): State<Ctx>| async move { j(c.app.team_has_users().map(|u| json!({"team": u, "loopback": c.loopback}))) }))
        .route("/auth/login", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move {
            let email = b["email"].as_str().unwrap_or("").to_string();
            let r = c.app.login(&email, b["password"].as_str().unwrap_or(""));
            c.app.log_activity(&email, "POST", "/api/auth/login", if r.is_ok() { 200 } else { 401 }, "");
            j(r) }))
        .route("/auth/logout", post(|State(c): State<Ctx>, headers: HeaderMap| async move { j(c.app.logout(&bearer(&headers))) }))
        .route("/auth/me", get(|axum::Extension(a): axum::Extension<Actor>| async move { Json(json!({"user": a.0, "role": a.1})) }))
        .route("/team/users", get(|State(c): State<Ctx>| async move { j(c.app.list_users()) }).post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.add_user(&b)) }))
        .route("/team/users/{id}", axum::routing::put(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.update_user(id, &b)) })
            .delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_user(id)) }))
        .route("/team/activity", get(|State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>| async move { j(c.app.list_activity(qi(&q, "limit").unwrap_or(200), q.get("actor").map(|s| s.as_str()))) }))
        .route("/sites/{id}/locations", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.list_locations(id)) }))
        .route("/sites/{id}/local-audit", post(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.local_audit(id, b["max_pages"].as_u64().unwrap_or(30) as usize).await) }))
        .route("/locations", post(|State(c): State<Ctx>, Json(b): Json<Value>| async move { j(c.app.add_location(&b)) }))
        .route("/locations/{id}", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.location(id)) })
            .put(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move { j(c.app.update_location(id, &b)) })
            .delete(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.delete_location(id)) }))
        .route("/locations/{id}/schema", get(|State(c): State<Ctx>, Path(id): Path<i64>| async move { j(c.app.location_schema(id)) }))
        .route("/cms/changes/{id}/rollback", post(|State(c): State<Ctx>, Path(id): Path<i64>, Json(b): Json<Value>| async move {
            if b["confirm"] != true { return j::<Value>(Err(heo_engine::app::bad("rollback needs {\"confirm\": true}"))); }
            j(c.app.cms_rollback(id).await) }));

    Router::new()
        .nest("/api", api)
        .route("/mcp", post(mcp_post).get(|| async { (StatusCode::METHOD_NOT_ALLOWED, "HEO does not open server-initiated SSE streams; POST JSON-RPC messages to /mcp") }).delete(mcp_delete))
        .route("/oauth/google/callback", get(google_callback))
        .route("/", get(index))
        .route("/app.css", get(|| async { ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], CSS) }))
        .route("/app.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], JS) }))
        .layer(middleware::from_fn_with_state(ctx.clone(), guard))
        .with_state(ctx)
}

/// Host/Origin validation (DNS-rebinding protection) and bearer-token auth for /api and /mcp.
async fn guard(State(c): State<Ctx>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("").to_lowercase();
    let hostname = host.rsplit_once(':').map(|(h, _)| h.to_string()).unwrap_or(host.clone());
    let local_host = matches!(hostname.as_str(), "127.0.0.1" | "localhost" | "[::1]");
    if c.loopback && !local_host { return (StatusCode::FORBIDDEN, "Host not allowed").into_response(); }
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok()) {
        let o = origin.to_lowercase();
        let ok_origin = o == format!("http://{host}") || o == format!("https://{host}") || (c.loopback && (o.starts_with("http://127.0.0.1") || o.starts_with("http://localhost")));
        if !ok_origin { return (StatusCode::FORBIDDEN, Json(json!({"error": "Origin not allowed"}))).into_response(); }
    }
    let path = req.uri().path().to_string();
    if path.starts_with("/api/") || path == "/mcp" {
        if path == "/api/health" || path == "/api/auth/login" || path == "/api/auth/status" { return next.run(req).await; }
        let token = c.app.config.read().api_token.clone();
        let bearer = headers.get(header::AUTHORIZATION).and_then(|h| h.to_str().ok()).and_then(|h| h.strip_prefix("Bearer ")).map(|s| s.trim().to_string());
        let qtok = if path == "/api/events" { req.uri().query().and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("token=")).map(|s| s.to_string())) } else { None };
        let given = bearer.or(qtok).unwrap_or_default();
        let actor = if ct_eq(given.as_bytes(), token.as_bytes()) { Actor("owner".into(), "admin".into()) }
            else if let Some((_, email, role)) = c.app.user_for_token(&given) { Actor(email, role) }
            else { return (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Bearer")], Json(json!({"error": "missing or wrong token"}))).into_response(); };
        let method = req.method().as_str().to_string();
        if !heo_engine::team::role_allows(&actor.1, &method, &path) {
            c.app.log_activity(&actor.0, &method, &path, 403, "");
            return (StatusCode::FORBIDDEN, Json(json!({"error": format!("your role ({}) can't do this; ask an admin", actor.1)}))).into_response();
        }
        let mut req = req;
        req.extensions_mut().insert(actor.clone());
        let resp = next.run(req).await;
        if method != "GET" && method != "HEAD" { c.app.log_activity(&actor.0, &method, &path, resp.status().as_u16(), ""); }
        return resp;
    }
    next.run(req).await
}

#[derive(Clone)]
pub struct Actor(pub String, pub String);

fn bearer(h: &HeaderMap) -> String { h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("").trim().to_string() }

fn ct_eq(a: &[u8], b: &[u8]) -> bool { if a.len() != b.len() { return false; } a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0 }

async fn index(State(c): State<Ctx>) -> impl IntoResponse {
    let tok = if c.loopback { c.app.config.read().api_token.clone() } else { "__HEO_TOKEN__".to_string() };
    let html = INDEX.replace("__HEO_TOKEN__", &tok);
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store"), (header::HeaderName::from_static("x-frame-options"), "DENY"),
      (header::HeaderName::from_static("content-security-policy"), "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; connect-src 'self'; frame-ancestors 'none'")], html)
}

#[derive(Deserialize)]
struct Fmt { format: Option<String> }
async fn report(State(c): State<Ctx>, Path(id): Path<i64>, Query(q): Query<Fmt>) -> R {
    let (ct, name, body) = c.app.report_any(id, q.format.as_deref().unwrap_or("html")).await.map_err(fail)?;
    Ok(([(header::CONTENT_TYPE, ct), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))], body).into_response())
}

async fn events(State(c): State<Ctx>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = c.app.events.subscribe();
    let stream = futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(v) => return Some((Ok(Event::default().data(v.to_string())), rx)),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return None,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn mcp_config(State(c): State<Ctx>) -> Json<Value> {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "heo".into());
    let port = c.app.config.read().api_port;
    let tok = c.app.config.read().api_token.clone();
    let hint = format!("{}…{}", &tok[..8.min(tok.len())], &tok[tok.len().saturating_sub(4)..]);
    let url = format!("http://127.0.0.1:{port}/mcp");
    Json(json!({
        "stdio_command": format!("\"{exe}\" mcp serve"),
        "http_url": url, "token_hint": hint,
        "claude_desktop_json": json!({"mcpServers": {"heo": {"command": exe, "args": ["mcp", "serve"]}}}),
        "opencode_json": json!({"$schema": "https://opencode.ai/config.json", "mcp": {"heo": {"type": "local", "command": [exe, "mcp", "serve"], "enabled": true}}}),
        "http_json": json!({"mcpServers": {"heo": {"type": "http", "url": url, "headers": {"Authorization": "Bearer <your HEO token from Settings>"}}}}),
    }))
}

/// MCP Streamable HTTP: POST one JSON-RPC message or batch. Replies with JSON, or with an SSE stream
/// (progress notifications, then the response) when the client accepts it and asked for progress.
async fn mcp_post(State(c): State<Ctx>, headers: HeaderMap, body: String) -> Response {
    let msg: Value = match serde_json::from_str(&body) { Ok(v) => v, Err(e) => return (StatusCode::BAD_REQUEST, Json(mcp::server::error(Value::Null, -32700, format!("parse error: {e}")))).into_response() };
    let is_init = msg.get("method").and_then(|m| m.as_str()) == Some("initialize");
    let sid_hdr = headers.get("mcp-session-id").and_then(|v| v.to_str().ok()).map(String::from);
    if !is_init {
        if let Some(sid) = &sid_hdr { if !c.sessions.lock().contains(sid) { return (StatusCode::NOT_FOUND, "unknown MCP session").into_response(); } }
    }
    let accepts_sse = headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()).map(|a| a.contains("text/event-stream")).unwrap_or(false);
    let wants_progress = !msg["params"]["_meta"]["progressToken"].is_null();
    if msg.is_object() && msg.get("id").is_none() {
        // notification or response from client
        return StatusCode::ACCEPTED.into_response();
    }
    if accepts_sse && wants_progress && msg.is_object() {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
        let app = c.app.clone();
        let t2 = tx.clone();
        tokio::spawn(async move {
            let notify: mcp::server::Notify = Arc::new(move |v| { let _ = t2.send(v); });
            if let Some(r) = mcp::server::handle(&app, msg, Some(notify)).await { let _ = tx.send(r); }
        });
        let stream = futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|v| (Ok::<_, Infallible>(Event::default().event("message").data(v.to_string())), rx)) });
        return Sse::new(stream).into_response();
    }
    let reply = if let Some(items) = msg.as_array() {
        let mut out = Vec::new();
        for m in items.clone() { if let Some(r) = mcp::server::handle(&c.app, m, None).await { out.push(r); } }
        if out.is_empty() { return StatusCode::ACCEPTED.into_response(); }
        Value::Array(out)
    } else {
        match mcp::server::handle(&c.app, msg, None).await { Some(r) => r, None => return StatusCode::ACCEPTED.into_response() }
    };
    let mut resp = Json(reply).into_response();
    if is_init {
        let sid = heo_engine::config::random_token().replace("heo_", "mcp_");
        c.sessions.lock().insert(sid.clone());
        resp.headers_mut().insert("mcp-session-id", sid.parse().unwrap());
    }
    resp
}

async fn google_auth_url(State(c): State<Ctx>, headers: HeaderMap) -> R {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("127.0.0.1");
    let port = host.rsplit_once(':').map(|x| x.1).unwrap_or("80");
    // Google allows any port on the loopback address for Desktop-app OAuth clients
    j(c.app.google_auth_url(&format!("http://127.0.0.1:{port}/oauth/google/callback")))
}

async fn google_callback(State(c): State<Ctx>, Query(q): Query<HashMap<String, String>>) -> Response {
    let page = |title: &str, msg: &str| ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], format!("<!doctype html><meta charset=utf-8><title>HEO</title><body style=\"font:16px -apple-system,Segoe UI,system-ui;display:grid;place-items:center;height:90vh;margin:0\"><div style=\"text-align:center;max-width:460px\"><h2>{title}</h2><p>{msg}</p></div></body>")).into_response();
    if let Some(e) = q.get("error") { return page("Google sign-in was cancelled", &format!("Google said: {}. You can close this tab and try Connect Google again.", html_escape(e))); }
    match c.app.google_finish(q.get("code").map(|s| s.as_str()).unwrap_or(""), q.get("state").map(|s| s.as_str()).unwrap_or("")).await {
        Ok(_) => { c.app.emit(json!({"kind":"integration","name":"google","status":"connected"})); page("Google is connected", "HEO can now read Search Console and GA4. You can close this tab and go back to HEO.") }
        Err(e) => page("Google sign-in failed", &html_escape(&e.to_string())),
    }
}

fn html_escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }

async fn mcp_delete(State(c): State<Ctx>, headers: HeaderMap) -> StatusCode {
    if let Some(s) = headers.get("mcp-session-id").and_then(|v| v.to_str().ok()) { c.sessions.lock().remove(s); }
    StatusCode::NO_CONTENT
}

pub async fn serve(app: App, addr: SocketAddr) -> anyhow::Result<()> {
    let loopback = addr.ip().is_loopback();
    let ctx = Ctx { app: app.clone(), loopback, sessions: Default::default() };
    tokio::spawn(heo_engine::automation::scheduler(app.clone()));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, router(ctx)).await?;
    Ok(())
}

pub async fn bind_free(app: &App, host: &str, port: u16) -> anyhow::Result<(tokio::net::TcpListener, SocketAddr)> {
    let _ = app;
    for p in [port, 0] {
        if let Ok(l) = tokio::net::TcpListener::bind((host, p)).await { let a = l.local_addr()?; return Ok((l, a)); }
    }
    anyhow::bail!("could not bind {host}")
}

pub async fn serve_listener(app: App, listener: tokio::net::TcpListener) -> anyhow::Result<()> {
    let loopback = listener.local_addr()?.ip().is_loopback();
    let ctx = Ctx { app: app.clone(), loopback, sessions: Default::default() };
    tokio::spawn(heo_engine::automation::scheduler(app.clone()));
    axum::serve(listener, router(ctx)).await?;
    Ok(())
}

#[allow(dead_code)]
fn _b(_: Body) {}
