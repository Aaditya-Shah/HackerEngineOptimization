//! Client work for agencies and freelancers: target keywords with baselines, effort/price estimates,
//! change requests, an activity log, opportunity scores (labelled heuristics) and progress reports.
use crate::app::{bad, not_found, App};
use anyhow::Result;
use serde_json::{json, Value};

impl App {
    fn client_log(&self, client_id: i64, kind: &str, text: &str, data: Value) -> Result<()> {
        self.db.insert("INSERT INTO client_log (client_id, kind, text, data, at) VALUES (?1,?2,?3,?4,?5)", rusqlite::params![client_id, kind, text, data.to_string(), crate::now()])?; Ok(())
    }
    pub fn list_clients(&self) -> Result<Vec<Value>> {
        Ok(self.db.rows("SELECT c.*, s.url AS site_url, (SELECT COUNT(*) FROM client_targets t WHERE t.client_id=c.id) AS targets,
            (SELECT COUNT(*) FROM change_requests r WHERE r.client_id=c.id AND r.status IN ('open','in_progress')) AS open_requests FROM clients c LEFT JOIN sites s ON s.id=c.site_id ORDER BY c.id DESC", [])?.into_iter().map(Value::Object).collect())
    }
    pub fn client(&self, id: i64) -> Result<Value> {
        let mut m = self.db.row("SELECT c.*, s.url AS site_url FROM clients c LEFT JOIN sites s ON s.id=c.site_id WHERE c.id=?1", [id])?.ok_or_else(|| not_found("client"))?;
        m.insert("targets".into(), json!(self.client_targets(id)?));
        m.insert("change_requests".into(), json!(self.db.rows("SELECT * FROM change_requests WHERE client_id=?1 ORDER BY CASE status WHEN 'in_progress' THEN 0 WHEN 'open' THEN 1 ELSE 2 END, id DESC", [id])?));
        m.insert("log".into(), json!(self.db.rows("SELECT kind, text, at FROM client_log WHERE client_id=?1 ORDER BY id DESC LIMIT 100", [id])?));
        Ok(Value::Object(m))
    }
    pub fn create_client(&self, b: &Value) -> Result<Value> {
        let name = b["name"].as_str().filter(|s| !s.trim().is_empty()).ok_or_else(|| bad("name is required"))?;
        let mut site_id = b["site_id"].as_i64();
        if site_id.is_none() { if let Some(u) = b["url"].as_str().filter(|s| !s.is_empty()) { site_id = Some(self.create_site(&json!({"url": u, "name": name, "brand": b["brand"]}))?["id"].as_i64().unwrap_or(0)); } }
        let id = self.db.insert("INSERT INTO clients (name, contact, site_id, hourly_rate, currency, notes, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            rusqlite::params![name.trim(), b["contact"].as_str().unwrap_or(""), site_id, b["hourly_rate"].as_f64().unwrap_or(50.0), b["currency"].as_str().unwrap_or("USD"), b["notes"].as_str().unwrap_or(""), crate::now()])?;
        self.client_log(id, "created", "Client added", json!({}))?;
        self.client(id)
    }
    pub fn update_client(&self, id: i64, b: &Value) -> Result<Value> {
        let c = self.client(id)?;
        self.db.exec("UPDATE clients SET name=?1, contact=?2, site_id=?3, hourly_rate=?4, currency=?5, status=?6, notes=?7 WHERE id=?8", rusqlite::params![
            b["name"].as_str().unwrap_or(c["name"].as_str().unwrap_or("")), b["contact"].as_str().unwrap_or(c["contact"].as_str().unwrap_or("")), b["site_id"].as_i64().or(c["site_id"].as_i64()),
            b["hourly_rate"].as_f64().unwrap_or(c["hourly_rate"].as_f64().unwrap_or(50.0)), b["currency"].as_str().unwrap_or(c["currency"].as_str().unwrap_or("USD")),
            b["status"].as_str().unwrap_or(c["status"].as_str().unwrap_or("active")), b["notes"].as_str().unwrap_or(c["notes"].as_str().unwrap_or("")), id])?;
        self.client(id)
    }
    pub fn delete_client(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM clients WHERE id=?1", [id])?; Ok(json!({"ok": true})) }

    fn latest_position(&self, site_id: Option<i64>, kw: &str) -> Result<Option<(Option<i64>, String)>> {
        let Some(sid) = site_id else { return Ok(None) };
        Ok(self.db.row("SELECT position, checked_at FROM rank_checks WHERE site_id=?1 AND keyword=?2 AND error IS NULL ORDER BY id DESC LIMIT 1", rusqlite::params![sid, kw])?
            .map(|r| (r["position"].as_i64(), r["checked_at"].as_str().unwrap_or("").to_string())))
    }
    pub fn client_targets(&self, client_id: i64) -> Result<Vec<Value>> {
        let site_id = self.db.opt_i64("SELECT site_id FROM clients WHERE id=?1", [client_id])?;
        let rows = self.db.rows("SELECT * FROM client_targets WHERE client_id=?1 ORDER BY id", [client_id])?;
        let mut out = Vec::new();
        for mut r in rows {
            let kw = r["keyword"].as_str().unwrap_or("").to_string();
            let cur = self.latest_position(site_id, &kw)?;
            r.insert("current_position".into(), cur.as_ref().map(|c| json!(c.0)).unwrap_or(Value::Null));
            r.insert("checked_at".into(), cur.map(|c| json!(c.1)).unwrap_or(Value::Null));
            if let Ok(e) = serde_json::from_str::<Value>(r["engines"].as_str().unwrap_or("[]")) { r.insert("engines".into(), e); }
            out.push(Value::Object(r));
        }
        Ok(out)
    }
    /// Add target keywords; also adds them to the site's keyword list and records the baseline position when known.
    pub fn client_add_targets(&self, b: &Value) -> Result<Value> {
        let cid = b["client_id"].as_i64().ok_or_else(|| bad("client_id is required"))?;
        let c = self.client(cid)?;
        let site_id = c["site_id"].as_i64();
        let kws: Vec<String> = b["keywords"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_lowercase())).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
        if kws.is_empty() { return Err(bad("keywords is required")); }
        let target = b["target_position"].as_i64().unwrap_or(3).clamp(1, 100);
        let engines = b["engines"].as_array().cloned().unwrap_or_else(|| vec![json!("google")]);
        let mut added = 0;
        for k in &kws {
            let base = self.latest_position(site_id, k)?;
            added += self.db.exec("INSERT OR IGNORE INTO client_targets (client_id, keyword, target_position, engines, baseline_position, baseline_at, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                rusqlite::params![cid, k, target, json!(engines).to_string(), base.as_ref().and_then(|b| b.0), base.map(|b| b.1), crate::now()])?;
        }
        if let Some(sid) = site_id { let _ = self.create_keywords(&json!({"site_id": sid, "keywords": kws, "group": format!("client:{}", c["name"].as_str().unwrap_or(""))})); }
        self.client_log(cid, "targets", &format!("Added {added} target keywords (target position {target})"), json!({"keywords": kws}))?;
        Ok(json!({"added": added, "targets": self.client_targets(cid)?}))
    }
    pub fn client_remove_target(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM client_targets WHERE id=?1", [id])?; Ok(json!({"ok": true})) }

    // ---------- change requests ----------
    pub fn add_change_request(&self, b: &Value) -> Result<Value> {
        let cid = b["client_id"].as_i64().ok_or_else(|| bad("client_id is required"))?;
        self.client(cid)?;
        let title = b["title"].as_str().filter(|s| !s.trim().is_empty()).ok_or_else(|| bad("title is required"))?;
        let id = self.db.insert("INSERT INTO change_requests (client_id, title, description, priority, estimate_hours, source, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
            rusqlite::params![cid, title, b["description"].as_str().unwrap_or(""), b["priority"].as_str().unwrap_or("medium"), b["estimate_hours"].as_f64(), b["source"].as_str().unwrap_or("manual"), crate::now()])?;
        self.client_log(cid, "request", &format!("Change request #{id} added: {title}"), json!({}))?;
        Ok(Value::Object(self.db.row("SELECT * FROM change_requests WHERE id=?1", [id])?.unwrap_or_default()))
    }
    pub fn update_change_request(&self, id: i64, b: &Value) -> Result<Value> {
        let r = self.db.row("SELECT * FROM change_requests WHERE id=?1", [id])?.ok_or_else(|| not_found("change request"))?;
        let status = b["status"].as_str().unwrap_or(r["status"].as_str().unwrap_or("open"));
        if !["open", "in_progress", "done", "cancelled"].contains(&status) { return Err(bad("status must be open, in_progress, done or cancelled")); }
        self.db.exec("UPDATE change_requests SET title=?1, description=?2, priority=?3, status=?4, estimate_hours=?5, actual_hours=?6, updated_at=?7, done_at=CASE WHEN ?4='done' THEN COALESCE(done_at, ?7) ELSE NULL END WHERE id=?8", rusqlite::params![
            b["title"].as_str().unwrap_or(r["title"].as_str().unwrap_or("")), b["description"].as_str().unwrap_or(r["description"].as_str().unwrap_or("")), b["priority"].as_str().unwrap_or(r["priority"].as_str().unwrap_or("medium")),
            status, b["estimate_hours"].as_f64().or(r["estimate_hours"].as_f64()), b["actual_hours"].as_f64().or(r["actual_hours"].as_f64()), crate::now(), id])?;
        if r["status"].as_str() != Some(status) { self.client_log(r["client_id"].as_i64().unwrap_or(0), "request", &format!("Change request #{id} → {status}"), json!({}))?; }
        Ok(Value::Object(self.db.row("SELECT * FROM change_requests WHERE id=?1", [id])?.unwrap_or_default()))
    }
    pub fn delete_change_request(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM change_requests WHERE id=?1", [id])?; Ok(json!({"ok": true})) }
    /// Turn the top actions of the optimization plan into change requests.
    pub fn change_requests_from_plan(&self, client_id: i64, max: usize) -> Result<Value> {
        let c = self.client(client_id)?;
        let sid = c["site_id"].as_i64().ok_or_else(|| bad("link the client to a site first"))?;
        let plan = self.optimization_plan(sid)?;
        let existing: Vec<String> = c["change_requests"].as_array().cloned().unwrap_or_default().iter().filter_map(|r| r["title"].as_str().map(String::from)).collect();
        let mut n = 0;
        for a in plan["actions"].as_array().cloned().unwrap_or_default().into_iter().filter(|a| a["area"] != "data").take(max) {
            let t = a["title"].as_str().unwrap_or("").to_string();
            if existing.contains(&t) { continue; }
            let pr = match a["priority"].as_i64().unwrap_or(0) { p if p >= 80 => "high", p if p >= 50 => "medium", _ => "low" };
            self.add_change_request(&json!({"client_id": client_id, "title": t, "description": format!("{}\nTools: {}", a["why"].as_str().unwrap_or(""), a["tools"]), "priority": pr, "estimate_hours": a["effort_hours_estimate"], "source": "plan"}))?;
            n += 1;
        }
        Ok(json!({"created": n}))
    }

    /// Effort and price estimate from the site's real findings and gaps.
    pub fn client_estimate(&self, b: &Value) -> Result<Value> {
        let (site_id, rate, currency, name) = if let Some(cid) = b["client_id"].as_i64() {
            let c = self.client(cid)?;
            (c["site_id"].as_i64().ok_or_else(|| bad("link the client to a site first"))?, b["hourly_rate"].as_f64().unwrap_or(c["hourly_rate"].as_f64().unwrap_or(50.0)), c["currency"].as_str().unwrap_or("USD").to_string(), c["name"].as_str().unwrap_or("").to_string())
        } else { (b["site_id"].as_i64().ok_or_else(|| bad("client_id or site_id is required"))?, b["hourly_rate"].as_f64().unwrap_or(50.0), b["currency"].as_str().unwrap_or("USD").to_string(), String::new()) };
        let plan = self.optimization_plan(site_id)?;
        let mut lines: Vec<Value> = Vec::new();
        let mut by_area: std::collections::BTreeMap<String, f64> = Default::default();
        for a in plan["actions"].as_array().cloned().unwrap_or_default() {
            if a["area"] == "data" { continue; }
            *by_area.entry(a["area"].as_str().unwrap_or("other").to_string()).or_default() += a["effort_hours_estimate"].as_f64().unwrap_or(0.0);
        }
        // fixed setup items every engagement needs
        let setup: &[(&str, f64)] = &[("Kick-off, access and baseline measurement", 4.0), ("Reporting setup and monthly report", 3.0), ("AI visibility prompt set and first test", 3.0)];
        for (t, h) in setup { lines.push(json!({"item": t, "hours": h})); }
        for (area, h) in &by_area { lines.push(json!({"item": format!("{} work from audit and data", area.replace('_', " ")), "hours": (h * 10.0).round() / 10.0})); }
        let months = b["months"].as_i64().unwrap_or(6).clamp(1, 24);
        let monthly_hours = b["monthly_hours"].as_f64().unwrap_or(10.0);
        let one_off: f64 = lines.iter().filter_map(|l| l["hours"].as_f64()).sum();
        let low = one_off * 0.8; let high = one_off * 1.3;
        let r2 = |x: f64| (x * 100.0).round() / 100.0;
        Ok(json!({"client": name, "site_id": site_id, "currency": currency, "hourly_rate": rate, "lines": lines,
            "one_off": {"hours": r2(one_off), "price_low": r2(low * rate), "price_high": r2(high * rate)},
            "retainer": {"months": months, "hours_per_month": monthly_hours, "price_per_month": r2(monthly_hours * rate), "covers": "content, monitoring, AI visibility re-tests, reporting and authority work"},
            "assumptions": ["Hours come from HEO's effort table applied to this site's stored findings, rankings, visibility and backlink data.", "Range is -20% / +30% of the point estimate.", "Missing data (see plan) can add work; re-run the estimate after collecting it."],
            "label": "Estimate only — review and adjust before sending to a client. Not a guarantee of results."}))
    }

    /// Opportunity score per target keyword (heuristic, 0-100). Not a probability.
    pub fn client_opportunities(&self, client_id: i64) -> Result<Value> {
        let c = self.client(client_id)?;
        let site_id = c["site_id"].as_i64();
        let kws = site_id.map(|s| self.list_keywords(s).unwrap_or_default()).unwrap_or_default();
        let mut out = Vec::new();
        for t in self.client_targets(client_id)? {
            let k = t["keyword"].as_str().unwrap_or("");
            let info = kws.iter().find(|x| x["keyword"] == k);
            let pos = t["current_position"].as_i64();
            let kd = info.and_then(|x| x["difficulty"].as_f64());
            let vol = info.and_then(|x| x["volume"].as_i64());
            let pos_part: f64 = match pos { Some(p) if p <= 3 => 90.0, Some(p) if p <= 10 => 75.0, Some(p) if p <= 20 => 60.0, Some(p) if p <= 50 => 40.0, Some(_) => 25.0, None => 15.0 };
            let kd_part = kd.map(|d| 100.0 - d).unwrap_or(50.0);
            let score = (pos_part * 0.6 + kd_part * 0.4).round();
            let mut reasons = vec![match pos { Some(p) => format!("currently position {p}"), None => "not ranking in the top 100 (or not checked yet)".into() }];
            match kd { Some(d) => reasons.push(format!("DataForSEO difficulty {d:.0}")), None => reasons.push("difficulty unknown (connect DataForSEO)".into()) }
            if let Some(v) = vol { reasons.push(format!("{v} searches/month (DataForSEO)")); }
            out.push(json!({"keyword": k, "target_position": t["target_position"], "current_position": pos, "baseline_position": t["baseline_position"], "volume": vol, "difficulty": kd, "opportunity_score": score, "reasons": reasons}));
        }
        out.sort_by(|a, b| b["opportunity_score"].as_f64().partial_cmp(&a["opportunity_score"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
        Ok(json!({"items": out, "label": "HEO opportunity score: a heuristic from current position (60%) and keyword difficulty (40%). It ranks where effort pays off soonest; it is not a probability of reaching any position."}))
    }

    /// Progress report: baseline vs now for targets, health score trend, AI visibility trend, work done.
    pub fn client_progress(&self, client_id: i64) -> Result<Value> {
        let c = self.client(client_id)?;
        let sid = c["site_id"].as_i64();
        let targets = self.client_targets(client_id)?;
        let improved = targets.iter().filter(|t| match (t["baseline_position"].as_i64(), t["current_position"].as_i64()) { (Some(b), Some(n)) => n < b, (None, Some(_)) => true, _ => false }).count();
        let reached = targets.iter().filter(|t| t["current_position"].as_i64().map(|p| p <= t["target_position"].as_i64().unwrap_or(3)).unwrap_or(false)).count();
        let scores = match sid { Some(s) => self.db.rows("SELECT id, score, finished_at FROM crawls WHERE site_id=?1 AND status='done' AND score IS NOT NULL ORDER BY id", [s])?, None => vec![] };
        let mut vis = Vec::new();
        if let Some(s) = sid { for r in self.db.rows("SELECT id FROM vis_runs WHERE site_id=?1 AND status='done' ORDER BY id", [s])? { if let Ok(v) = self.get_run(r["id"].as_i64().unwrap_or(0), true) { vis.push(json!({"run_id": v["id"], "at": v["finished_at"], "mention_rate": v["metrics"]["brand_mention_rate"], "citation_rate": v["metrics"]["brand_citation_rate"]})); } } }
        let reqs = c["change_requests"].as_array().cloned().unwrap_or_default();
        let done = reqs.iter().filter(|r| r["status"] == "done").count();
        let hours: f64 = reqs.iter().filter(|r| r["status"] == "done").filter_map(|r| r["actual_hours"].as_f64().or(r["estimate_hours"].as_f64())).sum();
        Ok(json!({"client": c["name"], "site_url": c["site_url"], "generated_at": crate::now(),
            "targets": targets, "targets_improved": improved, "targets_reached": reached, "targets_total": targets.len(),
            "health_score_history": scores, "ai_visibility_history": vis,
            "change_requests": {"done": done, "open": reqs.len() - done, "hours_done": (hours * 10.0).round() / 10.0},
            "note": "Positions come from the rank tracker (DataForSEO/SerpApi); health score is HEO's own; AI visibility from HEO's stored test runs."}))
    }

    /// Self-contained HTML progress report (for sending to a client).
    pub fn client_report_html(&self, client_id: i64) -> Result<String> {
        let p = self.client_progress(client_id)?;
        let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;");
        let mut rows = String::new();
        for t in p["targets"].as_array().cloned().unwrap_or_default() {
            let f = |v: &Value| v.as_i64().map(|x| x.to_string()).unwrap_or_else(|| "—".into());
            rows.push_str(&format!("<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", e(t["keyword"].as_str().unwrap_or("")), f(&t["baseline_position"]), f(&t["current_position"]), f(&t["target_position"])));
        }
        let hs: Vec<String> = p["health_score_history"].as_array().cloned().unwrap_or_default().iter().map(|s| format!("{} ({})", s["score"], s["finished_at"].as_str().unwrap_or("").get(..10).unwrap_or(""))).collect();
        Ok(format!(r#"<!doctype html><html><head><meta charset="utf-8"><title>SEO progress — {name}</title><style>body{{font:15px/1.5 -apple-system,Segoe UI,sans-serif;max-width:860px;margin:40px auto;padding:0 20px;color:#1d1d1f}}table{{border-collapse:collapse;width:100%}}td,th{{border-bottom:1px solid #ddd;padding:8px;text-align:left}}.k{{display:inline-block;margin-right:28px}}.k b{{font-size:28px;display:block}}small{{color:#666}}</style></head><body>
<h1>SEO progress: {name}</h1><p><small>{site} · generated {gen}</small></p>
<p><span class="k"><b>{imp}/{tot}</b>keywords improved</span><span class="k"><b>{rea}/{tot}</b>at target</span><span class="k"><b>{done}</b>changes shipped</span></p>
<h2>Target keywords</h2><table><tr><th>Keyword</th><th>Start</th><th>Now</th><th>Target</th></tr>{rows}</table>
<h2>Site health score</h2><p>{hs}</p>
<p><small>{note}</small></p></body></html>"#,
            name = e(p["client"].as_str().unwrap_or("")), site = e(p["site_url"].as_str().unwrap_or("")), gen = p["generated_at"].as_str().unwrap_or(""),
            imp = p["targets_improved"], rea = p["targets_reached"], tot = p["targets_total"], done = p["change_requests"]["done"], rows = rows,
            hs = if hs.is_empty() { "No finished crawls yet.".into() } else { hs.join(" → ") }, note = e(p["note"].as_str().unwrap_or(""))))
    }
}
