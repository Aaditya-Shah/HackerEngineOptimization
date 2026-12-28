//! Automations: scheduled multi-step jobs stored in the database, so they survive restarts.
use crate::app::{bad, not_found, App};
use anyhow::Result;
use serde_json::{json, Value};

pub const STEPS: &[&str] = &["crawl", "audit_report", "llms", "ai_access", "visibility", "rank_check", "cwv", "keyword_data", "backlinks", "link_monitor", "alerts", "client_report", "brand_mentions", "deliver_report"];

fn next_at(hours: i64) -> String { (chrono::Utc::now() + chrono::Duration::hours(hours.max(1))).to_rfc3339_opts(chrono::SecondsFormat::Secs, true) }

impl App {
    fn auto_json(mut m: serde_json::Map<String, Value>) -> Value { crate::db::parse_json_cols(&mut m, &["steps", "provider_ids"]); crate::db::bool_cols(&mut m, &["enabled"]); Value::Object(m) }
    pub fn list_automations(&self) -> Result<Vec<Value>> { Ok(self.db.rows("SELECT * FROM automations ORDER BY id", [])?.into_iter().map(Self::auto_json).collect()) }
    pub fn get_automation(&self, id: i64) -> Result<Value> { Ok(Self::auto_json(self.db.row("SELECT * FROM automations WHERE id=?1", [id])?.ok_or_else(|| not_found("automation"))?)) }
    pub fn create_automation(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        self.site(site_id)?;
        let steps: Vec<String> = b["steps"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        if steps.is_empty() { return Err(bad("choose at least one step")); }
        if let Some(x) = steps.iter().find(|s| !STEPS.contains(&s.as_str())) { return Err(bad(format!("unknown step {x}; steps: {}", STEPS.join(", ")))); }
        let hours = b["every_hours"].as_i64().unwrap_or(24).clamp(1, 24 * 90);
        let name = b["name"].as_str().filter(|s| !s.is_empty()).unwrap_or("Scheduled audit");
        let id = self.db.insert("INSERT INTO automations (name, site_id, steps, every_hours, enabled, provider_ids, next_run_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            rusqlite::params![name, site_id, json!(steps).to_string(), hours, b["enabled"].as_bool().unwrap_or(true) as i64, b.get("provider_ids").cloned().unwrap_or(json!([])).to_string(), next_at(hours)])?;
        self.get_automation(id)
    }
    pub fn update_automation(&self, id: i64, b: &Value) -> Result<Value> {
        let cur = self.get_automation(id)?;
        let hours = b["every_hours"].as_i64().unwrap_or(cur["every_hours"].as_i64().unwrap_or(24)).clamp(1, 24 * 90);
        let steps = b.get("steps").cloned().unwrap_or(cur["steps"].clone());
        self.db.exec("UPDATE automations SET name=?1, enabled=?2, every_hours=?3, steps=?4 WHERE id=?5", rusqlite::params![
            b["name"].as_str().unwrap_or(cur["name"].as_str().unwrap_or("")), b["enabled"].as_bool().unwrap_or(cur["enabled"].as_bool().unwrap_or(true)) as i64, hours, steps.to_string(), id])?;
        self.get_automation(id)
    }
    pub fn delete_automation(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM automations WHERE id=?1", [id])?; Ok(json!({"ok":true})) }
    pub fn automation_runs(&self, id: i64) -> Result<Vec<Value>> {
        Ok(self.db.rows("SELECT * FROM automation_runs WHERE automation_id=?1 ORDER BY id DESC LIMIT 50", [id])?.into_iter().map(|mut m| { crate::db::parse_json_cols(&mut m, &["log"]); Value::Object(m) }).collect())
    }
    pub fn run_automation_now(&self, id: i64) -> Result<Value> {
        self.get_automation(id)?;
        let run_id = self.db.insert("INSERT INTO automation_runs (automation_id, status, started_at) VALUES (?1,'running',?2)", rusqlite::params![id, crate::now()])?;
        let app = self.clone();
        tokio::spawn(async move { execute(app, id, run_id).await; });
        Ok(json!({"run_id": run_id}))
    }
}

async fn execute(app: App, id: i64, run_id: i64) {
    let mut log: Vec<String> = Vec::new();
    let a = match app.get_automation(id) { Ok(a) => a, Err(_) => return };
    let site_id = a["site_id"].as_i64().unwrap_or(0);
    let mut ok = true;
    let push = |app: &App, log: &mut Vec<String>, m: String| { log.push(format!("{} {}", crate::now(), m)); let _ = app.db.exec("UPDATE automation_runs SET log=?1 WHERE id=?2", rusqlite::params![json!(log).to_string(), run_id]); };
    app.emit(json!({"kind":"automation_run","automation_id":id,"run_id":run_id,"status":"running"}));
    for step in a["steps"].as_array().cloned().unwrap_or_default() {
        let step = step.as_str().unwrap_or("").to_string();
        push(&app, &mut log, format!("Starting step: {step}"));
        let r: Result<String> = async {
            match step.as_str() {
                "crawl" => {
                    let cid = app.create_crawl(&json!({"site_id": site_id}))?;
                    crate::crawl::run(app.clone(), cid).await?;
                    let c = app.get_crawl(cid)?;
                    Ok(format!("Crawl #{cid}: {} pages, health score {}", c["pages_done"], c["score"]))
                }
                "audit_report" => {
                    let cid = app.db.opt_i64("SELECT id FROM crawls WHERE site_id=?1 AND status='done' ORDER BY id DESC LIMIT 1", [site_id])?.ok_or_else(|| anyhow::anyhow!("no finished crawl to report on"))?;
                    let (_, name, body) = app.report(cid, "html")?;
                    let dir = app.data_dir.join("reports"); std::fs::create_dir_all(&dir)?;
                    let path = dir.join(name); std::fs::write(&path, body)?;
                    Ok(format!("Report saved to {}", path.display()))
                }
                "llms" => {
                    let v = app.llms_generate(&json!({"site_id": site_id})).await?;
                    let dir = app.data_dir.join("reports"); std::fs::create_dir_all(&dir)?;
                    let path = dir.join(format!("llms-site{site_id}.txt")); std::fs::write(&path, v["llms_txt"].as_str().unwrap_or(""))?;
                    Ok(format!("llms.txt draft ({} pages) saved to {} — not published anywhere", v["pages_used"], path.display()))
                }
                "ai_access" => {
                    let site = app.site(site_id)?;
                    let v = app.ai_access(site["url"].as_str().unwrap_or("")).await?;
                    let blocked: Vec<String> = v["bots"].as_array().cloned().unwrap_or_default().iter().filter(|b| b["allowed"] == false).map(|b| b["bot"].as_str().unwrap_or("").to_string()).collect();
                    Ok(if blocked.is_empty() { "All known AI bots allowed".into() } else { format!("Blocked AI bots: {}", blocked.join(", ")) })
                }
                "visibility" => {
                    let pids = a["provider_ids"].clone();
                    let v = app.start_visibility(&json!({"site_id": site_id, "provider_ids": pids}))?;
                    Ok(format!("AI visibility run #{} started ({} answers)", v["id"], v["total"]))
                }
                "rank_check" => {
                    let v = app.check_ranks(&json!({"site_id": site_id})).await?;
                    let ranked = v["results"].as_array().map(|a| a.iter().filter(|r| r["position"].is_i64()).count()).unwrap_or(0);
                    Ok(format!("Checked {} keywords with {}; {ranked} rank in the top 100", v["checked"], v["provider"].as_str().unwrap_or("")))
                }
                "cwv" => {
                    let site = app.site(site_id)?;
                    let v = app.core_web_vitals(&json!({"url": site["url"], "site_id": site_id, "strategy": "mobile"})).await?;
                    Ok(format!("Core Web Vitals (mobile, {}): performance {}, LCP field {}", v["source"].as_str().unwrap_or(""), v["lab"]["performance"], v["field"]["metrics"]["LCP"]["p75"]))
                }
                "keyword_data" => { let v = app.keyword_data(&json!({"site_id": site_id})).await?; Ok(format!("Updated volume/CPC for {} keywords", v["updated"])) }
                "backlinks" => { let v = app.backlinks_refresh(&json!({"site_id": site_id})).await?; Ok(format!("Saved {} backlinks; new {}, lost {}", v["items_saved"], v["new_since_last"], v["lost_since_last"])) }
                "alerts" => {
                    let v = app.check_alerts(site_id)?; let list = v["new_alerts"].as_array().cloned().unwrap_or_default();
                    let mut msg = format!("{} new alerts", list.len());
                    if !list.is_empty() {
                        let name = app.site(site_id)?["name"].as_str().unwrap_or("site").to_string();
                        let text = list.iter().map(|a| format!("- [{}] {}", a["severity"].as_str().unwrap_or(""), a["message"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
                        let d = app.deliver("alerts", &format!("HEO alerts: {name}"), &text, None, &json!({"site_id": site_id, "alerts": list})).await?;
                        msg.push_str(&format!("; delivered to {} destination(s)", d["sent"]));
                    }
                    Ok(msg)
                }
                "brand_mentions" => { let v = app.scan_mentions(&json!({"site_id": site_id})).await?; Ok(format!("Brand mentions: {} results, {} new, {} pages checked for links", v["results_seen"], v["new_mentions"], v["links_checked"])) }
                "deliver_report" => { let (subj, text, html) = app.site_digest(site_id)?; let d = app.deliver("reports", &subj, &text, Some(&html), &json!({"site_id": site_id})).await?; Ok(format!("Report delivered to {} destination(s){}", d["sent"], if d["failed"].as_array().map(|a| a.is_empty()).unwrap_or(true) { String::new() } else { format!("; failed: {}", d["failed"]) })) }
                "client_report" => {
                    let dir = app.data_dir.join("reports"); std::fs::create_dir_all(&dir)?;
                    let mut n = 0;
                    for c in app.list_clients()?.into_iter().filter(|c| c["site_id"].as_i64() == Some(site_id)) {
                        let id = c["id"].as_i64().unwrap_or(0);
                        let f = dir.join(format!("client-{id}-{}.html", chrono::Utc::now().format("%Y%m%d-%H%M")));
                        std::fs::write(&f, app.client_report_html(id)?)?; n += 1;
                    }
                    Ok(format!("Saved {n} client progress reports to {}", dir.display()))
                }
                "link_monitor" => { let v = app.link_monitor_check(site_id).await?; Ok(format!("Monitored links: {} live, {} missing, {} errors", v["live"], v["missing"], v["errors"])) }
                other => Err(anyhow::anyhow!("unknown step {other}")),
            }
        }.await;
        match r { Ok(m) => push(&app, &mut log, m), Err(e) => { ok = false; push(&app, &mut log, format!("Step {step} failed: {e}")); } }
    }
    let status = if ok { "done" } else { "failed" };
    let hours = a["every_hours"].as_i64().unwrap_or(24);
    let _ = app.db.exec("UPDATE automation_runs SET status=?1, finished_at=?2 WHERE id=?3", rusqlite::params![status, crate::now(), run_id]);
    let _ = app.db.exec("UPDATE automations SET last_run_at=?1, last_status=?2, next_run_at=?3 WHERE id=?4", rusqlite::params![crate::now(), status, next_at(hours), id]);
    app.emit(json!({"kind":"automation_run","automation_id":id,"run_id":run_id,"status":status}));
}

/// Scheduler loop: checks every 30 s for due automations. Runs inside `heo serve` / `heo app`.
pub async fn scheduler(app: App) {
    loop {
        let due = app.db.rows("SELECT id FROM automations WHERE enabled=1 AND next_run_at <= ?1", [crate::now()]).unwrap_or_default();
        for d in due {
            let id = d["id"].as_i64().unwrap_or(0);
            // push next_run first so a slow run is not started twice
            let hours = app.db.opt_i64("SELECT every_hours FROM automations WHERE id=?1", [id]).ok().flatten().unwrap_or(24);
            let _ = app.db.exec("UPDATE automations SET next_run_at=?1 WHERE id=?2", rusqlite::params![next_at(hours), id]);
            let _ = app.run_automation_now(id);
        }
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
    }
}
