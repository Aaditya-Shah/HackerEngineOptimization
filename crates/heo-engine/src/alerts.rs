//! Alerts: rank drops/gains, health-score drops, new critical issues, lost backlinks, missing monitored links,
//! falling AI visibility. Computed from stored measurements only, de-duplicated for 7 days.
use crate::app::App;
use anyhow::Result;
use serde_json::{json, Value};

impl App {
    fn push_alert(&self, site_id: i64, kind: &str, severity: &str, message: String, data: Value, out: &mut Vec<Value>) -> Result<()> {
        let dup = self.db.opt_i64("SELECT id FROM alerts WHERE site_id=?1 AND kind=?2 AND message=?3 AND created_at > datetime('now','-7 days')", rusqlite::params![site_id, kind, message])?;
        if dup.is_some() { return Ok(()); }
        let id = self.db.insert("INSERT INTO alerts (site_id, kind, severity, message, data, created_at) VALUES (?1,?2,?3,?4,?5,?6)", rusqlite::params![site_id, kind, severity, message, data.to_string(), crate::now()])?;
        out.push(json!({"id": id, "kind": kind, "severity": severity, "message": message}));
        Ok(())
    }

    /// Compare the latest two measurements of everything HEO stores for a site and record alerts.
    pub fn check_alerts(&self, site_id: i64) -> Result<Value> {
        let mut out = Vec::new();
        // rankings
        let kws = self.db.rows("SELECT DISTINCT keyword, device FROM rank_checks WHERE site_id=?1", [site_id])?;
        for k in kws {
            let kw = k["keyword"].as_str().unwrap_or(""); let dev = k["device"].as_str().unwrap_or("");
            let last = self.db.rows("SELECT position FROM rank_checks WHERE site_id=?1 AND keyword=?2 AND device=?3 AND error IS NULL ORDER BY id DESC LIMIT 2", rusqlite::params![site_id, kw, dev])?;
            if last.len() < 2 { continue; }
            let (now, prev) = (last[0]["position"].as_i64(), last[1]["position"].as_i64());
            match (prev, now) {
                (Some(p), None) => self.push_alert(site_id, "rank", "high", format!("\"{kw}\" dropped out of the top 100 (was {p})"), json!({"keyword": kw, "from": p}), &mut out)?,
                (Some(p), Some(n)) if n - p >= 3 => self.push_alert(site_id, "rank", if p <= 10 && n > 10 { "high" } else { "medium" }, format!("\"{kw}\" fell from {p} to {n}"), json!({"keyword": kw, "from": p, "to": n}), &mut out)?,
                (Some(p), Some(n)) if p - n >= 3 || (n <= 3 && p > 3) => self.push_alert(site_id, "rank", "info", format!("\"{kw}\" rose from {p} to {n}"), json!({"keyword": kw, "from": p, "to": n}), &mut out)?,
                (None, Some(n)) => self.push_alert(site_id, "rank", "info", format!("\"{kw}\" entered the top 100 at {n}"), json!({"keyword": kw, "to": n}), &mut out)?,
                _ => {}
            }
        }
        // crawls
        let crawls = self.db.rows("SELECT id, score FROM crawls WHERE site_id=?1 AND status='done' ORDER BY id DESC LIMIT 2", [site_id])?;
        if crawls.len() == 2 {
            let (b, a) = (crawls[0]["id"].as_i64().unwrap_or(0), crawls[1]["id"].as_i64().unwrap_or(0));
            if let (Some(sn), Some(sp)) = (crawls[0]["score"].as_i64(), crawls[1]["score"].as_i64()) { if sp - sn >= 5 { self.push_alert(site_id, "health", "high", format!("Health score fell from {sp} to {sn} (crawl #{b})"), json!({"from": sp, "to": sn, "crawl_id": b}), &mut out)?; } }
            if let Ok(c) = self.compare_crawls(a, b) {
                let crit: Vec<Value> = c["new"].as_array().cloned().unwrap_or_default().into_iter().filter(|f| f["severity"] == "critical" || f["severity"] == "high").collect();
                if !crit.is_empty() { self.push_alert(site_id, "issues", "high", format!("{} new critical/high issues in crawl #{b}", crit.len()), json!({"crawl_id": b, "sample": crit.iter().take(5).map(|f| json!({"title": f["title"], "url": f["url"]})).collect::<Vec<_>>()}), &mut out)?; }
            }
        }
        // backlinks
        if let Ok(bl) = self.backlinks_overview(site_id) { if bl["has_data"] == true {
            let lost = bl["lost"].as_array().map(|a| a.len()).unwrap_or(0);
            if lost > 0 { self.push_alert(site_id, "backlinks", "medium", format!("{lost} backlinks lost since the previous refresh ({})", bl["fetched_at"].as_str().unwrap_or("")), json!({"count": lost}), &mut out)?; }
        } }
        for m in self.link_monitor_list(site_id)?.into_iter().filter(|m| m["status"] == "missing") {
            self.push_alert(site_id, "link_monitor", "high", format!("Link missing on {}", m["source_url"].as_str().unwrap_or("")), json!({"source_url": m["source_url"]}), &mut out)?;
        }
        // AI visibility
        let runs = self.db.rows("SELECT id FROM vis_runs WHERE site_id=?1 AND status='done' ORDER BY id DESC LIMIT 2", [site_id])?;
        if runs.len() == 2 {
            let a = self.get_run(runs[0]["id"].as_i64().unwrap_or(0), true)?; let b = self.get_run(runs[1]["id"].as_i64().unwrap_or(0), true)?;
            for (k, label) in [("brand_mention_rate", "mention rate"), ("brand_citation_rate", "citation rate")] {
                if let (Some(n), Some(p)) = (a["metrics"][k].as_f64(), b["metrics"][k].as_f64()) {
                    if p - n >= 0.10 { self.push_alert(site_id, "ai_visibility", "medium", format!("AI {label} fell from {:.0}% to {:.0}%", p * 100.0, n * 100.0), json!({"from": p, "to": n}), &mut out)?; }
                    else if n - p >= 0.10 { self.push_alert(site_id, "ai_visibility", "info", format!("AI {label} rose from {:.0}% to {:.0}%", p * 100.0, n * 100.0), json!({"from": p, "to": n}), &mut out)?; }
                }
            }
        }
        Ok(json!({"new_alerts": out}))
    }

    pub fn list_alerts(&self, site_id: Option<i64>, unread: bool) -> Result<Vec<Value>> {
        let q = format!("SELECT a.*, s.name AS site_name FROM alerts a LEFT JOIN sites s ON s.id=a.site_id WHERE (?1 IS NULL OR a.site_id=?1) {} ORDER BY a.id DESC LIMIT 300", if unread { "AND a.read_at IS NULL" } else { "" });
        Ok(self.db.rows(&q, rusqlite::params![site_id])?.into_iter().map(|mut m| { crate::db::parse_json_cols(&mut m, &["data"]); Value::Object(m) }).collect())
    }
    pub fn mark_alerts_read(&self, ids: Option<Vec<i64>>) -> Result<Value> {
        let n = match ids { Some(v) => { let mut n = 0; for id in v { n += self.db.exec("UPDATE alerts SET read_at=?1 WHERE id=?2 AND read_at IS NULL", rusqlite::params![crate::now(), id])?; } n }
            None => self.db.exec("UPDATE alerts SET read_at=?1 WHERE read_at IS NULL", [crate::now()])? };
        Ok(json!({"marked": n}))
    }
}
