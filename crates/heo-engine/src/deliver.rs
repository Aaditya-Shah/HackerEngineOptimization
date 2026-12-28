//! Delivery of alerts and reports to destinations the user sets up: email (their own SMTP server) and
//! webhooks (Slack, Discord, Microsoft Teams or any URL). Secrets are sealed in the vault.
use crate::app::{bad, not_found, App};
use anyhow::{bail, Result};
use serde_json::{json, Value};

impl App {
    pub fn list_deliveries(&self) -> Result<Vec<Value>> {
        Ok(self.db.rows("SELECT id, name, kind, target, events, enabled, last_status, last_at, created_at FROM deliveries ORDER BY id", [])?.into_iter().map(|mut m| {
            crate::db::parse_json_cols(&mut m, &["events"]); crate::db::bool_cols(&mut m, &["enabled"]);
            if m["kind"] == "webhook" { if let Some(t) = m.get("target").and_then(|t| t.as_str()).and_then(|t| url::Url::parse(t).ok()) { m.insert("target".into(), json!(format!("{}://{}/…", t.scheme(), t.host_str().unwrap_or("")))); } }
            Value::Object(m) }).collect())
    }
    /// kind=email: {name, to, smtp_host, smtp_port?, username, password, from, tls?: starttls|tls|none}
    /// kind=webhook: {name, url, format?: generic|slack|discord|teams}
    pub fn create_delivery(&self, b: &Value) -> Result<Value> {
        let name = b["name"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or("Delivery");
        let events = b["events"].as_array().cloned().unwrap_or_else(|| vec![json!("alerts"), json!("reports")]);
        let (kind, target, secret) = match b["kind"].as_str().unwrap_or("") {
            "email" => {
                let to = b["to"].as_str().filter(|s| s.contains('@')).ok_or_else(|| bad("to (email address) is required"))?;
                let host = b["smtp_host"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| bad("smtp_host is required (your mail provider's SMTP server)"))?;
                let from = b["from"].as_str().filter(|s| s.contains('@')).unwrap_or(b["username"].as_str().unwrap_or(""));
                if !from.contains('@') { return Err(bad("from (sender address) is required")); }
                ("email", to.to_string(), json!({"smtp_host": host, "smtp_port": b["smtp_port"].as_u64().unwrap_or(587), "username": b["username"], "password": b["password"], "from": from, "tls": b["tls"].as_str().unwrap_or("starttls")}))
            }
            "webhook" => {
                let u = b["url"].as_str().ok_or_else(|| bad("url is required"))?;
                let pu = url::Url::parse(u).map_err(|_| bad("url is not valid"))?;
                if pu.scheme() != "https" && !matches!(pu.host_str(), Some("127.0.0.1") | Some("localhost")) { return Err(bad("webhook URLs must use https")); }
                ("webhook", u.to_string(), json!({"format": b["format"].as_str().unwrap_or("generic")}))
            }
            _ => return Err(bad("kind must be email or webhook")),
        };
        let id = self.db.insert("INSERT INTO deliveries (name, kind, target, data_sealed, events, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            rusqlite::params![name, kind, target, self.vault.seal(&secret.to_string())?, json!(events).to_string(), crate::now()])?;
        Ok(self.list_deliveries()?.into_iter().find(|d| d["id"] == id).unwrap_or(json!({"id": id})))
    }
    pub fn delete_delivery(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM deliveries WHERE id=?1", [id])?; Ok(json!({"ok": true})) }
    pub fn set_delivery_enabled(&self, id: i64, on: bool) -> Result<Value> { self.db.exec("UPDATE deliveries SET enabled=?1 WHERE id=?2", rusqlite::params![on as i64, id])?; Ok(json!({"ok": true})) }

    async fn send_one(&self, id: i64, subject: &str, text: &str, html: Option<&str>, data: &Value) -> Result<()> {
        let r = self.db.row("SELECT kind, target, data_sealed FROM deliveries WHERE id=?1", [id])?.ok_or_else(|| not_found("delivery"))?;
        let cfg: Value = serde_json::from_str(&self.vault.open_secret(r["data_sealed"].as_str().unwrap_or(""))?)?;
        let target = r["target"].as_str().unwrap_or("").to_string();
        if r["kind"] == "webhook" {
            let body = match cfg["format"].as_str().unwrap_or("generic") {
                "slack" => json!({"text": format!("*{subject}*\n{text}")}),
                "discord" => json!({"content": format!("**{subject}**\n{}", text.chars().take(1800).collect::<String>())}),
                "teams" => json!({"text": format!("**{subject}**\n\n{}", text.replace('\n', "\n\n"))}),
                _ => json!({"source": "heo", "subject": subject, "text": text, "data": data, "sent_at": crate::now()}),
            };
            let resp = crate::net::api_client(20).post(&target).json(&body).send().await?;
            if !resp.status().is_success() { bail!("webhook answered HTTP {}", resp.status().as_u16()); }
        } else {
            use lettre::{message::{header::ContentType, MultiPart, SinglePart}, transport::smtp::authentication::Credentials, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
            let msg = Message::builder().from(cfg["from"].as_str().unwrap_or("").parse()?).to(target.parse()?).subject(subject);
            let msg = match html {
                Some(h) => msg.multipart(MultiPart::alternative().singlepart(SinglePart::builder().header(ContentType::TEXT_PLAIN).body(text.to_string())).singlepart(SinglePart::builder().header(ContentType::TEXT_HTML).body(h.to_string())))?,
                None => msg.header(ContentType::TEXT_PLAIN).body(text.to_string())?,
            };
            let host = cfg["smtp_host"].as_str().unwrap_or("");
            let port = cfg["smtp_port"].as_u64().unwrap_or(587) as u16;
            let mut tb = match cfg["tls"].as_str().unwrap_or("starttls") {
                "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(host)?,
                "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host),
                _ => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)?,
            }.port(port);
            if let (Some(u), Some(p)) = (cfg["username"].as_str().filter(|s| !s.is_empty()), cfg["password"].as_str()) { tb = tb.credentials(Credentials::new(u.into(), p.into())); }
            tb.build().send(msg).await?;
        }
        Ok(())
    }

    /// Send to every enabled delivery subscribed to `event` ("alerts", "reports" or "test").
    pub async fn deliver(&self, event: &str, subject: &str, text: &str, html: Option<&str>, data: &Value) -> Result<Value> {
        let mut sent = 0; let mut failed = Vec::new();
        for d in self.list_deliveries()?.into_iter().filter(|d| d["enabled"] == true) {
            if event != "test" && !d["events"].as_array().map(|a| a.iter().any(|e| e == event)).unwrap_or(false) { continue; }
            let id = d["id"].as_i64().unwrap_or(0);
            let r = self.send_one(id, subject, text, html, data).await;
            let st = match &r { Ok(_) => { sent += 1; "ok".to_string() } Err(e) => { failed.push(json!({"delivery": d["name"], "error": e.to_string()})); format!("error: {e}") } };
            self.db.exec("UPDATE deliveries SET last_status=?1, last_at=?2 WHERE id=?3", rusqlite::params![st, crate::now(), id])?;
        }
        Ok(json!({"sent": sent, "failed": failed}))
    }
    pub async fn test_delivery(&self, id: i64) -> Result<Value> {
        let r = self.send_one(id, "HEO test message", "This is a test from HEO. Alerts and reports you choose will arrive here.", None, &json!({"test": true})).await;
        let st = match &r { Ok(_) => "ok".to_string(), Err(e) => format!("error: {e}") };
        self.db.exec("UPDATE deliveries SET last_status=?1, last_at=?2 WHERE id=?3", rusqlite::params![st, crate::now(), id])?;
        Ok(match r { Ok(_) => json!({"ok": true, "message": "Test message sent."}), Err(e) => json!({"ok": false, "message": e.to_string()}) })
    }

    /// A weekly-style site digest: health, new alerts, top plan actions, rankings and AI visibility.
    pub fn site_digest(&self, site_id: i64) -> Result<(String, String, String)> {
        let snap = self.site_snapshot(site_id)?;
        let plan = self.optimization_plan(site_id)?;
        let alerts = self.list_alerts(Some(site_id), true)?;
        let name = snap["site"]["name"].as_str().unwrap_or("site").to_string();
        let mut t = format!("HEO report for {name} ({})\n\n", snap["site"]["url"].as_str().unwrap_or(""));
        if let Some(c) = snap["latest_crawl"].as_object() { t.push_str(&format!("Health score: {} (crawl #{}, {} pages, {})\n", c["score"], c["id"], c["pages_done"], c["finished_at"].as_str().unwrap_or(""))); }
        if let Some(r) = snap["rankings"].as_object() { t.push_str(&format!("Rankings: {} tracked, {} in top 10, {} in top 3, average position {}\n", r["tracked"], r["top10"], r["top3"], r["avg_position"])); }
        if let Some(v) = snap["ai_visibility"].as_object() { t.push_str(&format!("AI assistants: mentioned in {:.0}% of answers, cited in {:.0}%\n", v["brand_mention_rate"].as_f64().unwrap_or(0.0) * 100.0, v["brand_citation_rate"].as_f64().unwrap_or(0.0) * 100.0)); }
        if !alerts.is_empty() { t.push_str("\nNew alerts:\n"); for a in alerts.iter().take(15) { t.push_str(&format!("- [{}] {}\n", a["severity"].as_str().unwrap_or(""), a["message"].as_str().unwrap_or(""))); } }
        t.push_str("\nTop actions (HEO estimates):\n");
        for a in plan["actions"].as_array().cloned().unwrap_or_default().iter().filter(|a| a["area"] != "data").take(8) { t.push_str(&format!("- {} (~{} h)\n", a["title"].as_str().unwrap_or(""), a["effort_hours_estimate"])); }
        let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;");
        let html = format!("<div style=\"font:15px/1.5 -apple-system,Segoe UI,sans-serif;max-width:680px\">{}</div>", e(&t).split('\n').map(|l| if l.starts_with("- ") { format!("<div>• {}</div>", &l[2..]) } else if l.is_empty() { "<br>".into() } else { format!("<div>{l}</div>") }).collect::<String>());
        Ok((format!("HEO report: {name}"), t, html))
    }
}
