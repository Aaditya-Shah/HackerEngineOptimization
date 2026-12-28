//! MCP server: request dispatch shared by the stdio and Streamable HTTP transports.
use super::{negotiate, tools};
use crate::app::App;
use serde_json::{json, Value};
use std::sync::Arc;

pub type Notify = Arc<dyn Fn(Value) + Send + Sync>;

pub fn error(id: Value, code: i64, msg: impl Into<String>) -> Value { json!({"jsonrpc":"2.0","id": id, "error": {"code": code, "message": msg.into()}}) }
fn ok(id: Value, result: Value) -> Value { json!({"jsonrpc":"2.0","id": id, "result": result}) }

const INSTRUCTIONS: &str = "HEO (HackerEngineOptimization) is a local SEO, AEO and GEO platform. Typical flow: seo_add_site -> seo_crawl_website -> seo_get_findings; seo_audit_page for one URL; aeo_audit_page / geo_audit_page for answer-engine and generative-engine readiness; geo_add_prompts + geo_run_visibility_test to measure brand mentions and citations in real AI answers (needs providers configured in HEO). Scores are HEO's own, not Google metrics. HEO never publishes changes to websites; it returns findings and drafts.";

/// Handle one JSON-RPC message. Returns None for notifications.
pub async fn handle(app: &App, msg: Value, notify: Option<Notify>) -> Option<Value> {
    if msg.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
        return Some(error(msg.get("id").cloned().unwrap_or(Value::Null), -32600, "invalid request: jsonrpc must be \"2.0\""));
    }
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("").to_string();
    let Some(id) = msg.get("id").cloned() else { return None }; // notification (initialized, cancelled, ...)
    let p = msg.get("params").cloned().unwrap_or(json!({}));
    let r = match method.as_str() {
        "initialize" => {
            let v = negotiate(p["protocolVersion"].as_str());
            ok(id, json!({"protocolVersion": v, "capabilities": {"tools": {"listChanged": false}, "resources": {"subscribe": false, "listChanged": false}, "prompts": {"listChanged": false}, "logging": {}},
                "serverInfo": {"name": "heo", "title": "HEO — HackerEngineOptimization", "version": crate::VERSION}, "instructions": format!("{INSTRUCTIONS}\n\nFor full operating instructions read the MCP prompt `heo_system` (or tool agent_playbook name=system) before starting.\n\n{}", crate::agent::RULES)}))
        }
        "ping" => ok(id, json!({})),
        "logging/setLevel" => ok(id, json!({})),
        "tools/list" => {
            let mut list = tools::mcp_list();
            list.extend(app.plugin_tools());
            if let Ok(ext) = super::client::exposed_tools(app) {
                for t in ext {
                    list.push(json!({"name": t["bridge_name"], "description": format!("[external MCP server {}] {}", t["server"].as_str().unwrap_or(""), t["description"].as_str().unwrap_or("")),
                        "inputSchema": t["input_schema"].clone(), "annotations": {"openWorldHint": true}}));
                }
            }
            ok(id, json!({"tools": list}))
        }
        "tools/call" => {
            let name = p["name"].as_str().unwrap_or("").to_string();
            let args = p.get("arguments").cloned().filter(|a| !a.is_null()).unwrap_or(json!({}));
            let token = p["_meta"]["progressToken"].clone();
            let progress_fn: Option<Box<dyn Fn(f64, Option<f64>, String) + Send + Sync>> = match (&notify, token.is_null()) {
                (Some(n), false) => { let n = n.clone(); Some(Box::new(move |done, total, message| n(json!({"jsonrpc":"2.0","method":"notifications/progress","params":{"progressToken": token, "progress": done, "total": total, "message": message}})))) }
                _ => None,
            };
            let t0 = std::time::Instant::now();
            let res = if let Some(rest) = name.strip_prefix("ext__") {
                super::client::call_bridged(app, rest, &args).await
            } else if let Some(rest) = name.strip_prefix("plugin__") {
                match rest.split_once("__") {
                    Some((pid, wf)) => {
                        let writes = app.plugin(pid).map(|p| p["permissions"].as_array().map(|a| a.iter().any(|x| x == "write")).unwrap_or(false)).unwrap_or(false);
                        if writes && !app.config.read().mcp_allow_writes { Err(anyhow::anyhow!("HEO settings do not allow MCP clients to run tools that change data")) } else { app.run_workflow(pid, wf, &args).await }
                    }
                    None => Err(anyhow::anyhow!("unknown tool {name}")),
                }
            } else {
                tools::call(app, &name, &args, progress_fn.as_deref()).await
            };
            let ms = t0.elapsed().as_millis() as i64;
            let _ = app.db.insert("INSERT INTO mcp_log (direction, server, tool, ok, ms, at, summary) VALUES ('in','heo',?1,?2,?3,?4,?5)",
                rusqlite::params![name, res.is_ok() as i64, ms, crate::now(), match &res { Ok(_) => "ok".to_string(), Err(e) => e.to_string().chars().take(200).collect() }]);
            match res {
                Ok(v) => {
                    let structured = if v.is_object() { v.clone() } else { json!({"result": v}) };
                    ok(id, json!({"content": [{"type":"text","text": serde_json::to_string_pretty(&v).unwrap_or_default()}], "structuredContent": structured, "isError": false}))
                }
                Err(e) => ok(id, json!({"content": [{"type":"text","text": format!("Error: {e}")}], "isError": true})),
            }
        }
        "resources/list" => {
            let mut res = vec![json!({"uri":"heo://sites","name":"sites","title":"Sites","description":"All tracked websites","mimeType":"application/json"})];
            for pb in app.playbooks() { res.push(json!({"uri": format!("heo://playbooks/{}", pb["name"].as_str().unwrap_or("")), "name": format!("playbook-{}", pb["name"].as_str().unwrap_or("").replace('/', "-")), "title": pb["title"], "description": pb["description"], "mimeType": "text/markdown"})); }
            for c in app.list_crawls(None).unwrap_or_default().into_iter().take(20) {
                if c["status"] == "done" {
                    let cid = c["id"].as_i64().unwrap_or(0);
                    res.push(json!({"uri": format!("heo://crawls/{cid}/findings"), "name": format!("crawl-{cid}-findings"), "title": format!("Findings of crawl #{cid} ({})", c["start_url"].as_str().unwrap_or("")), "mimeType":"application/json"}));
                    res.push(json!({"uri": format!("heo://crawls/{cid}/report.md"), "name": format!("crawl-{cid}-report"), "title": format!("Report of crawl #{cid}"), "mimeType":"text/markdown"}));
                }
            }
            for r in app.list_runs(None).unwrap_or_default().into_iter().take(10) {
                let rid = r["id"].as_i64().unwrap_or(0);
                res.push(json!({"uri": format!("heo://visibility/{rid}"), "name": format!("visibility-{rid}"), "title": format!("AI visibility run #{rid}"), "mimeType":"application/json"}));
            }
            ok(id, json!({"resources": res}))
        }
        "resources/templates/list" => ok(id, json!({"resourceTemplates": [
            {"uriTemplate":"heo://sites/{site_id}","name":"site","mimeType":"application/json"},
            {"uriTemplate":"heo://crawls/{crawl_id}/findings","name":"crawl-findings","mimeType":"application/json"},
            {"uriTemplate":"heo://crawls/{crawl_id}/pages","name":"crawl-pages","mimeType":"application/json"},
            {"uriTemplate":"heo://crawls/{crawl_id}/report.md","name":"crawl-report","mimeType":"text/markdown"},
            {"uriTemplate":"heo://visibility/{run_id}","name":"visibility-run","mimeType":"application/json"}]})),
        "resources/read" => {
            let uri = p["uri"].as_str().unwrap_or("").to_string();
            match read_resource(app, &uri) {
                Ok((mime, text)) => ok(id, json!({"contents": [{"uri": uri, "mimeType": mime, "text": text}]})),
                Err(e) => error(id, -32002, format!("resource not found: {e}")),
            }
        }
        "prompts/list" => {
            let mut prompts = vec![
            json!({"name":"full_site_audit","title":"Full SEO + AEO + GEO audit","description":"Crawl a site, audit it and plan fixes","arguments":[{"name":"url","description":"Site URL","required":true}]}),
            json!({"name":"ai_visibility_plan","title":"AI visibility plan","description":"Set up prompts and measure how AI assistants mention a brand","arguments":[{"name":"site_id","required":true},{"name":"category","description":"Product category","required":true}]}),
            json!({"name":"optimize_site","title":"Optimize a whole site end to end","description":"Run HEO's full optimization playbook on one site","arguments":[{"name":"site_id","required":true},{"name":"goal","description":"Business goal and target keywords","required":false}]})];
            for pb in app.playbooks() { prompts.push(json!({"name": format!("heo_{}", pb["name"].as_str().unwrap_or("").replace('/', "__")), "title": pb["title"], "description": pb["description"], "arguments": []})); }
            for p in app.enabled_plugins().unwrap_or_default() { for pr in p["prompts"].as_array().cloned().unwrap_or_default() {
                prompts.push(json!({"name": format!("plugin__{}__{}", p["id"].as_str().unwrap_or(""), pr["name"].as_str().unwrap_or("")), "title": pr["title"], "description": pr["description"], "arguments": pr["arguments"].as_array().cloned().unwrap_or_default()})); } }
            ok(id, json!({"prompts": prompts}))
        }
        "prompts/get" => {
            let name = p["name"].as_str().unwrap_or("");
            let a = &p["arguments"];
            let text = match name {
                "full_site_audit" => format!("Use HEO to audit {}. 1) seo_add_site if it is not tracked (seo_list_sites). 2) seo_crawl_website with max_pages 300. 3) seo_get_findings for critical and high issues. 4) aeo_audit_page and geo_audit_page on the home page. 5) seo_analyze_robots. Then write a prioritised fix plan: what to change, where, the example code from each finding, and how to verify. Do not claim rankings will change.", a["url"].as_str().unwrap_or("the site")),
                "ai_visibility_plan" => format!("Use HEO for site {} in the category \"{}\". 1) geo_generate_prompts. 2) Pick 10-20 realistic prompts and save them with geo_add_prompts. 3) geo_list_providers and ask the user which providers to run. 4) geo_run_visibility_test with samples 2. 5) Summarise mention rate, citation rate, share of voice and which domains AI cites instead. Report only what the stored answers show.", a["site_id"], a["category"].as_str().unwrap_or("")),
                "optimize_site" => format!("{}\n\n---\nTask: optimise site {} end to end. Goal: {}. Start with agent_site_snapshot and agent_optimization_plan, fill missing data you can collect, then work through the phases, checking in with me before anything that costs money, contacts anyone or changes the live site.", app.playbook("full_site_optimization").unwrap_or_default(), a["site_id"], a["goal"].as_str().unwrap_or("(ask me)")),
                n if n.starts_with("heo_") => match app.playbook(&n[4..].replace("__", "/")) { Ok(t) => t, Err(e) => return Some(error(id, -32602, e.to_string())) },
                n if n.starts_with("plugin__") => {
                    let Some((pid, pn)) = n[8..].split_once("__") else { return Some(error(id, -32602, "unknown prompt")) };
                    let pr = app.enabled_plugins().unwrap_or_default().into_iter().find(|p| p["id"] == pid).and_then(|p| p["prompts"].as_array().cloned().unwrap_or_default().into_iter().find(|x| x["name"] == pn));
                    match pr { Some(pr) => { let mut t = pr["text"].as_str().unwrap_or("").to_string(); if let Some(o) = a.as_object() { for (k, v) in o { t = t.replace(&format!("{{{{{k}}}}}"), v.as_str().unwrap_or(&v.to_string())); } } t }
                        None => return Some(error(id, -32602, format!("unknown prompt {n}"))) }
                }
                _ => return Some(error(id, -32602, format!("unknown prompt {name}"))),
            };
            ok(id, json!({"description": name, "messages": [{"role":"user","content":{"type":"text","text": text}}]}))
        }
        "" => error(id, -32600, "invalid request: method missing"),
        m => error(id, -32601, format!("method not found: {m}")),
    };
    Some(r)
}

fn read_resource(app: &App, uri: &str) -> anyhow::Result<(String, String)> {
    let rest = uri.strip_prefix("heo://").ok_or_else(|| anyhow::anyhow!("unknown scheme"))?;
    let parts: Vec<&str> = rest.split('/').collect();
    let j = |v: Value| ("application/json".to_string(), serde_json::to_string_pretty(&v).unwrap_or_default());
    Ok(match parts.as_slice() {
        ["sites"] => j(json!(app.list_sites()?)),
        ["sites", id] => j(app.get_site(id.parse()?)?),
        ["crawls", id, "findings"] => j(app.findings(id.parse()?, None, None)?),
        ["crawls", id, "pages"] => j(app.pages(id.parse()?, 5000, 0, None)?),
        ["crawls", id, "report.md"] => { let (_, _, b) = app.report(id.parse()?, "md")?; ("text/markdown".into(), String::from_utf8_lossy(&b).to_string()) }
        ["visibility", id] => j(app.get_run(id.parse()?, true)?),
        ["playbooks", name] => ("text/markdown".into(), app.playbook(name)?),
        ["playbooks", pid, name] => ("text/markdown".into(), app.playbook(&format!("{pid}/{name}"))?),
        _ => anyhow::bail!("{uri}"),
    })
}

/// stdio transport: newline-delimited JSON-RPC on stdin/stdout. Logs go to stderr only.
pub async fn serve_stdio(app: App) -> anyhow::Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let writer = tokio::spawn(async move {
        let mut out = tokio::io::stdout();
        while let Some(v) = rx.recv().await {
            let mut s = serde_json::to_string(&v).unwrap_or_default(); s.push('\n');
            if out.write_all(s.as_bytes()).await.is_err() { break; }
            let _ = out.flush().await;
        }
    });
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() { continue; }
        let tx2 = tx.clone();
        let app2 = app.clone();
        let msg: Value = match serde_json::from_str(&line) { Ok(v) => v, Err(e) => { let _ = tx.send(error(Value::Null, -32700, format!("parse error: {e}"))); continue; } };
        let notify: Notify = { let t = tx.clone(); Arc::new(move |v| { let _ = t.send(v); }) };
        tokio::spawn(async move {
            let batch = msg.as_array().cloned();
            match batch {
                Some(items) => { let mut out = Vec::new(); for m in items { if let Some(r) = handle(&app2, m, Some(notify.clone())).await { out.push(r); } } if !out.is_empty() { let _ = tx2.send(Value::Array(out)); } }
                None => { if let Some(r) = handle(&app2, msg, Some(notify)).await { let _ = tx2.send(r); } }
            }
        });
    }
    drop(tx);
    let _ = writer.await;
    Ok(())
}
