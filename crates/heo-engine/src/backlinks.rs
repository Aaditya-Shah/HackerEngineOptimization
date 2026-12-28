//! Backlinks: third-party data from DataForSEO (clearly labelled as such), plus a free link monitor that
//! checks pages you know link to you, and link reclamation for backlinks that point at broken pages.
use crate::{app::{bad, App}, rank::dfs_post};
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::HashSet;

impl App {
    fn site_target(&self, site_id: i64) -> Result<String> { Ok(self.site(site_id)?["host"].as_str().unwrap_or("").to_string()) }

    /// Refresh backlink summary + list (top 1000 by rank) and diff against the previous snapshot.
    pub async fn backlinks_refresh(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        self.require_integration("dataforseo").map_err(|_| bad("Backlink data needs DataForSEO (Integrations). HEO does not have its own web-wide link index and never invents backlinks. The free Link monitor works without it."))?;
        let target = self.site_target(site_id)?;
        let sum = dfs_post(self, "/v3/backlinks/summary/live", json!([{"target": target, "include_subdomains": true}])).await?;
        let list = dfs_post(self, "/v3/backlinks/backlinks/live", json!([{"target": target, "mode": "as_is", "limit": b["limit"].as_u64().unwrap_or(1000).min(1000), "order_by": ["rank,desc"], "include_subdomains": true}])).await?;
        let s = &sum["tasks"][0]["result"][0];
        let items: Vec<Value> = list["tasks"][0]["result"][0]["items"].as_array().cloned().unwrap_or_default().iter().map(|i| json!({
            "url_from": i["url_from"], "domain_from": i["domain_from"], "url_to": i["url_to"], "anchor": i["anchor"], "dofollow": i["dofollow"],
            "rank": i["rank"], "domain_from_rank": i["domain_from_rank"], "spam_score": i["backlink_spam_score"], "first_seen": i["first_seen"], "last_seen": i["last_seen"],
            "is_lost": i["is_lost"], "is_broken": i["is_broken"], "url_to_status_code": i["url_to_status_code"], "item_type": i["item_type"]})).collect();
        let summary = json!({"backlinks": s["backlinks"], "referring_domains": s["referring_domains"], "referring_main_domains": s["referring_main_domains"], "rank": s["rank"],
            "broken_backlinks": s["broken_backlinks"], "referring_ips": s["referring_ips"], "spam_score": s["backlinks_spam_score"], "dofollow": s["referring_links_attributes"]});
        let prev = self.db.row("SELECT items FROM backlink_snapshots WHERE site_id=?1 ORDER BY id DESC LIMIT 1", [site_id])?;
        self.db.insert("INSERT INTO backlink_snapshots (site_id, target, summary, items, fetched_at) VALUES (?1,?2,?3,?4,?5)", rusqlite::params![site_id, target, summary.to_string(), json!(items).to_string(), crate::now()])?;
        let (new, lost) = match prev {
            Some(p) => {
                let pv: Vec<Value> = serde_json::from_str(p["items"].as_str().unwrap_or("[]")).unwrap_or_default();
                let key = |v: &Value| format!("{}|{}", v["url_from"].as_str().unwrap_or(""), v["url_to"].as_str().unwrap_or(""));
                let a: HashSet<String> = pv.iter().map(key).collect(); let c: HashSet<String> = items.iter().map(key).collect();
                (items.iter().filter(|i| !a.contains(&key(i))).count() as i64, pv.iter().filter(|i| !c.contains(&key(i))).count() as i64)
            }
            None => (-1, -1),
        };
        Ok(json!({"target": target, "summary": summary, "items_saved": items.len(), "new_since_last": if new < 0 { Value::Null } else { json!(new) }, "lost_since_last": if lost < 0 { Value::Null } else { json!(lost) }, "source": "DataForSEO Backlinks API (third-party index)"}))
    }

    /// Latest stored backlink data (no API call).
    pub fn backlinks_overview(&self, site_id: i64) -> Result<Value> {
        let snaps = self.db.rows("SELECT id, summary, items, fetched_at FROM backlink_snapshots WHERE site_id=?1 ORDER BY id DESC LIMIT 2", [site_id])?;
        let Some(cur) = snaps.first() else { return Ok(json!({"has_data": false})) };
        let items: Vec<Value> = serde_json::from_str(cur["items"].as_str().unwrap_or("[]")).unwrap_or_default();
        let prev: Vec<Value> = snaps.get(1).and_then(|p| serde_json::from_str(p["items"].as_str().unwrap_or("[]")).ok()).unwrap_or_default();
        let key = |v: &Value| format!("{}|{}", v["url_from"].as_str().unwrap_or(""), v["url_to"].as_str().unwrap_or(""));
        let pk: HashSet<String> = prev.iter().map(key).collect(); let ck: HashSet<String> = items.iter().map(key).collect();
        let new: Vec<&Value> = if prev.is_empty() { vec![] } else { items.iter().filter(|i| !pk.contains(&key(i))).collect() };
        let lost: Vec<&Value> = prev.iter().filter(|i| !ck.contains(&key(i))).collect();
        let mut anchors: std::collections::HashMap<String, usize> = Default::default();
        let mut domains: std::collections::HashMap<String, (usize, f64)> = Default::default();
        for i in &items {
            *anchors.entry(i["anchor"].as_str().unwrap_or("").trim().to_string()).or_default() += 1;
            let e = domains.entry(i["domain_from"].as_str().unwrap_or("").to_string()).or_default(); e.0 += 1; e.1 = e.1.max(i["domain_from_rank"].as_f64().unwrap_or(0.0));
        }
        let mut av: Vec<Value> = anchors.into_iter().map(|(a, n)| json!({"anchor": if a.is_empty() { "(no text / image)".to_string() } else { a }, "links": n})).collect();
        av.sort_by(|a, b| b["links"].as_u64().cmp(&a["links"].as_u64())); av.truncate(30);
        let mut dv: Vec<Value> = domains.into_iter().map(|(d, (n, r))| json!({"domain": d, "links": n, "domain_rank": r})).collect();
        dv.sort_by(|a, b| b["domain_rank"].as_f64().partial_cmp(&a["domain_rank"].as_f64()).unwrap_or(std::cmp::Ordering::Equal)); dv.truncate(50);
        let reclaim: Vec<&Value> = items.iter().filter(|i| i["url_to_status_code"].as_i64().map(|c| c >= 400).unwrap_or(false) || i["is_broken"] == true).collect();
        let risky: Vec<&Value> = items.iter().filter(|i| i["spam_score"].as_f64().map(|s| s >= 60.0).unwrap_or(false)).collect();
        Ok(json!({"has_data": true, "fetched_at": cur["fetched_at"], "summary": serde_json::from_str::<Value>(cur["summary"].as_str().unwrap_or("{}")).unwrap_or(Value::Null),
            "backlinks": items, "new": new, "lost": lost, "anchors": av, "top_domains": dv, "reclaim": reclaim,
            "high_spam_score": risky, "spam_note": "Spam score is DataForSEO's heuristic, not a Google penalty signal. Review before disavowing anything.",
            "source": "DataForSEO Backlinks API (third-party index; no index covers the whole web)"}))
    }

    /// Domains that link to competitors but not to you (DataForSEO domain intersection).
    pub async fn backlink_gap(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        let target = self.site_target(site_id)?;
        let mut comps: Vec<String> = b["competitors"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| crate::net::registrable_host(s.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/')))).collect()).unwrap_or_default();
        if comps.is_empty() {
            comps = self.site(site_id)?["competitors"].as_array().cloned().unwrap_or_default().iter().filter_map(|x| x.as_str()).filter(|s| s.contains('.')).map(|s| crate::net::registrable_host(s)).collect();
        }
        comps.truncate(5);
        if comps.is_empty() { return Err(bad("give competitor domains (e.g. rival.com), or add them as competitors on the site")); }
        let mut targets = serde_json::Map::new();
        for (i, c) in comps.iter().enumerate() { targets.insert((i + 1).to_string(), json!(c)); }
        let v = dfs_post(self, "/v3/backlinks/domain_intersection/live", json!([{"targets": targets, "exclude_targets": [target], "limit": b["limit"].as_u64().unwrap_or(200).min(1000), "order_by": ["1.rank,desc"]}])).await?;
        let rows: Vec<Value> = v["tasks"][0]["result"][0]["items"].as_array().cloned().unwrap_or_default().iter().map(|it| {
            let first = it["domain_intersection"]["1"].clone();
            let links_to: Vec<String> = it["domain_intersection"].as_object().map(|o| o.keys().filter_map(|k| k.parse::<usize>().ok()).filter_map(|i| comps.get(i - 1).cloned()).collect()).unwrap_or_default();
            json!({"domain": first["target"], "rank": first["rank"], "links_to": links_to, "backlinks": first["backlinks"]})
        }).collect();
        Ok(json!({"site": target, "competitors": comps, "opportunities": rows, "source": "DataForSEO Backlinks API", "note": "Domains that link to at least one competitor and not to you. Reach out with something genuinely useful; HEO does not send outreach."}))
    }

    // ---------- free link monitor ----------
    pub fn link_monitor_list(&self, site_id: i64) -> Result<Vec<Value>> { Ok(self.db.rows("SELECT * FROM link_monitor WHERE site_id=?1 ORDER BY id", [site_id])?.into_iter().map(Value::Object).collect()) }
    pub fn link_monitor_add(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        self.site(site_id)?;
        let mut n = 0;
        let urls: Vec<String> = match (b["urls"].as_array(), b["csv"].as_str()) {
            (Some(a), _) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
            (None, Some(c)) => c.lines().filter_map(|l| l.split([',', ';', '\t']).find(|x| x.trim().starts_with("http"))).map(|s| s.trim().trim_matches('"').to_string()).collect(),
            _ => vec![],
        };
        for u in urls {
            let Ok(u) = crate::net::normalize_url(&u) else { continue };
            n += self.db.exec("INSERT OR IGNORE INTO link_monitor (site_id, source_url, expected_target, note) VALUES (?1,?2,?3,?4)", rusqlite::params![site_id, u.to_string(), b["expected_target"].as_str().unwrap_or(""), b["note"].as_str().unwrap_or("")])?;
        }
        Ok(json!({"added": n}))
    }
    pub fn link_monitor_remove(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM link_monitor WHERE id=?1", [id])?; Ok(json!({"ok": true})) }

    /// Fetch each monitored page and check it still links to the site (and with which rel).
    pub async fn link_monitor_check(&self, site_id: i64) -> Result<Value> {
        let host = self.site_target(site_id)?;
        let rows = self.link_monitor_list(site_id)?;
        let client = crate::net::client(&self.ua(), 20);
        let allow_private = self.allow_private();
        let (mut ok, mut missing, mut errors) = (0, 0, 0);
        for r in rows {
            let id = r["id"].as_i64().unwrap_or(0);
            let src = r["source_url"].as_str().unwrap_or("").to_string();
            let expected = r["expected_target"].as_str().unwrap_or("").to_string();
            let res = async {
                let u = url::Url::parse(&src)?;
                let f = crate::net::fetch(&client, &u, allow_private, 6 * 1024 * 1024).await?;
                if f.status != 200 { return Ok::<_, anyhow::Error>((format!("source page returned HTTP {}", f.status), None, None, None, f.status)); }
                let doc = scraper::Html::parse_document(&String::from_utf8_lossy(&f.body));
                let sel = scraper::Selector::parse("a[href]").unwrap();
                for a in doc.select(&sel) {
                    let Ok(t) = f.final_url.join(a.value().attr("href").unwrap_or("")) else { continue };
                    let th = t.host_str().map(crate::net::registrable_host).unwrap_or_default();
                    if th == host || th.ends_with(&format!(".{host}")) {
                        if !expected.is_empty() && !t.as_str().starts_with(&expected) { continue; }
                        let rel = a.value().attr("rel").unwrap_or("").to_lowercase();
                        let anchor: String = a.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                        return Ok(("live".to_string(), Some(if rel.is_empty() { "follow".to_string() } else { rel }), Some(anchor), Some(t.to_string()), f.status));
                    }
                }
                Ok(("missing".to_string(), None, None, None, f.status))
            }.await;
            match res {
                Ok((status, rel, anchor, found, code)) => {
                    if status == "live" { ok += 1 } else if status == "missing" { missing += 1 } else { errors += 1 }
                    self.db.exec("UPDATE link_monitor SET status=?1, rel=?2, anchor=?3, found_url=?4, http_status=?5, last_checked=?6, last_ok_at=CASE WHEN ?1='live' THEN ?6 ELSE last_ok_at END WHERE id=?7",
                        rusqlite::params![status, rel, anchor, found, code as i64, crate::now(), id])?;
                }
                Err(e) => { errors += 1; self.db.exec("UPDATE link_monitor SET status=?1, last_checked=?2 WHERE id=?3", rusqlite::params![format!("error: {e}"), crate::now(), id])?; }
            }
        }
        Ok(json!({"live": ok, "missing": missing, "errors": errors, "items": self.link_monitor_list(site_id)?}))
    }
}
