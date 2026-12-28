//! Rank tracking and keyword data through legitimate SERP/keyword APIs (DataForSEO, SerpApi).
//! HEO does not scrape Google itself. Every number shown comes from the provider named next to it.
use crate::app::{bad, App};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

pub async fn dfs_get(app: &App, path: &str) -> Result<Value> {
    let k = app.require_integration("dataforseo")?;
    let r = crate::net::api_client(60).get(format!("https://api.dataforseo.com{path}")).basic_auth(k["login"].as_str().unwrap_or(""), k["password"].as_str()).send().await?;
    dfs_check(r).await
}
pub async fn dfs_post(app: &App, path: &str, body: Value) -> Result<Value> {
    let k = app.require_integration("dataforseo")?;
    let r = crate::net::api_client(120).post(format!("https://api.dataforseo.com{path}")).basic_auth(k["login"].as_str().unwrap_or(""), k["password"].as_str()).json(&body).send().await?;
    dfs_check(r).await
}
async fn dfs_check(r: reqwest::Response) -> Result<Value> {
    let st = r.status();
    let v: Value = r.json().await.map_err(|e| anyhow!("DataForSEO returned an unreadable answer: {e}"))?;
    if !st.is_success() || v["status_code"].as_i64().map(|c| c >= 40000).unwrap_or(false) { bail!("DataForSEO: {}", v["status_message"].as_str().unwrap_or("request failed")); }
    if let Some(t) = v["tasks"].get(0) { if t["status_code"].as_i64().map(|c| c >= 40000).unwrap_or(false) { bail!("DataForSEO: {}", t["status_message"].as_str().unwrap_or("task failed")); } }
    Ok(v)
}

#[derive(Debug, Clone)]
pub struct Serp { pub position: Option<i64>, pub url: Option<String>, pub features: Vec<String>, pub top: Vec<Value>, pub raw_count: usize }

fn host_matches(u: &str, host: &str) -> bool {
    url::Url::parse(u).ok().and_then(|x| x.host_str().map(crate::net::registrable_host)).map(|h| h == host || h.ends_with(&format!(".{host}"))).unwrap_or(false)
}

/// Parse a DataForSEO "organic/live/advanced" result.
pub fn parse_dfs(result: &Value, host: &str) -> Serp {
    let items = result["items"].as_array().cloned().unwrap_or_default();
    let mut features: Vec<String> = items.iter().filter(|i| i["type"] != "organic").filter_map(|i| i["type"].as_str().map(String::from)).collect();
    features.sort(); features.dedup();
    let organic: Vec<&Value> = items.iter().filter(|i| i["type"] == "organic").collect();
    let mine = organic.iter().find(|i| host_matches(i["url"].as_str().unwrap_or(""), host));
    let top = organic.iter().take(20).map(|i| json!({"position": i["rank_group"], "url": i["url"], "domain": i["domain"], "title": i["title"]})).collect();
    Serp { position: mine.and_then(|i| i["rank_group"].as_i64()), url: mine.and_then(|i| i["url"].as_str().map(String::from)), features, top, raw_count: organic.len() }
}

/// Parse a SerpApi Google result.
pub fn parse_serpapi(v: &Value, host: &str) -> Serp {
    let organic = v["organic_results"].as_array().cloned().unwrap_or_default();
    let mine = organic.iter().find(|i| host_matches(i["link"].as_str().unwrap_or(""), host));
    let mut features = Vec::new();
    for (k, name) in [("answer_box", "featured_snippet"), ("related_questions", "people_also_ask"), ("local_results", "local_pack"), ("ai_overview", "ai_overview"), ("inline_videos", "video"), ("inline_images", "images"), ("knowledge_graph", "knowledge_graph"), ("top_stories", "top_stories"), ("shopping_results", "shopping")] {
        if !v[k].is_null() { features.push(name.to_string()); }
    }
    let top = organic.iter().take(20).map(|i| json!({"position": i["position"], "url": i["link"], "domain": i["link"].as_str().and_then(|l| url::Url::parse(l).ok()).and_then(|u| u.host_str().map(String::from)), "title": i["title"]})).collect();
    Serp { position: mine.and_then(|i| i["position"].as_i64()), url: mine.and_then(|i| i["link"].as_str().map(String::from)), features, top, raw_count: organic.len() }
}

pub fn pick_provider(app: &App, requested: Option<&str>) -> Result<&'static str> {
    let has = |n: &str| app.integration(n).ok().flatten().is_some();
    match requested {
        Some("dataforseo") => Ok("dataforseo"),
        Some("serpapi") => Ok("serpapi"),
        _ if has("dataforseo") => Ok("dataforseo"),
        _ if has("serpapi") => Ok("serpapi"),
        _ => Err(bad("Rank tracking needs a SERP data provider. Connect DataForSEO or SerpApi under Integrations; HEO never invents positions.")),
    }
}

impl App {
    /// Check positions for keywords (default: all of the site's keywords).
    pub async fn check_ranks(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        let site = self.site(site_id)?;
        let host = site["host"].as_str().unwrap_or("").to_string();
        let provider = pick_provider(self, b["provider"].as_str())?;
        let device = match b["device"].as_str().unwrap_or("desktop") { "mobile" => "mobile", _ => "desktop" };
        let location = b["location"].as_str().unwrap_or("United States").to_string();
        let language = b["language"].as_str().unwrap_or("en").to_string();
        let mut kws: Vec<String> = b["keywords"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        if kws.is_empty() { kws = self.list_keywords(site_id)?.iter().filter_map(|k| k["keyword"].as_str().map(String::from)).collect(); }
        if kws.is_empty() { return Err(bad("add keywords to this site first")); }
        let limit = b["limit"].as_u64().unwrap_or(100) as usize;
        let mut results = Vec::new();
        for kw in kws.into_iter().take(limit) {
            let r: Result<Serp> = async {
                if provider == "dataforseo" {
                    let v = dfs_post(self, "/v3/serp/google/organic/live/advanced", json!([{"keyword": kw, "location_name": location, "language_code": language, "device": device, "depth": 100}])).await?;
                    Ok(parse_dfs(&v["tasks"][0]["result"][0], &host))
                } else {
                    let k = self.require_integration("serpapi")?;
                    let v: Value = crate::net::api_client(60).get("https://serpapi.com/search.json").query(&[("engine", "google"), ("q", kw.as_str()), ("location", location.as_str()), ("hl", language.as_str()), ("device", device), ("num", "100"), ("api_key", k["api_key"].as_str().unwrap_or(""))]).send().await?.json().await?;
                    if let Some(e) = v["error"].as_str() { bail!("SerpApi: {e}"); }
                    Ok(parse_serpapi(&v, &host))
                }
            }.await;
            let (pos, url, feats, top, err) = match r { Ok(s) => (s.position, s.url, s.features, s.top, None), Err(e) => (None, None, vec![], vec![], Some(e.to_string())) };
            let prev = self.db.opt_i64("SELECT position FROM rank_checks WHERE site_id=?1 AND keyword=?2 AND device=?3 AND error IS NULL ORDER BY id DESC LIMIT 1", rusqlite::params![site_id, kw, device])?;
            self.db.insert("INSERT INTO rank_checks (site_id, keyword, provider, location, device, position, url, features, top, error, checked_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                rusqlite::params![site_id, kw, provider, location, device, pos, url, json!(feats).to_string(), json!(top).to_string(), err, crate::now()])?;
            results.push(json!({"keyword": kw, "position": pos, "previous": prev, "change": match (prev, pos) { (Some(p), Some(c)) => json!(p - c), _ => Value::Null }, "url": url, "serp_features": feats, "error": err}));
        }
        Ok(json!({"provider": provider, "location": location, "device": device, "checked": results.len(), "results": results, "note": "Positions are organic rank among the top 100 results reported by the provider; empty means not in the top 100."}))
    }

    /// Latest position per keyword with previous value and history points.
    pub fn rank_overview(&self, site_id: i64) -> Result<Value> {
        let rows = self.db.rows("SELECT keyword, device, position, url, features, provider, checked_at, error FROM rank_checks WHERE site_id=?1 ORDER BY id", [site_id])?;
        let mut map: std::collections::BTreeMap<(String, String), Vec<serde_json::Map<String, Value>>> = Default::default();
        for r in rows { map.entry((r["keyword"].as_str().unwrap_or("").into(), r["device"].as_str().unwrap_or("").into())).or_default().push(r); }
        let items: Vec<Value> = map.into_iter().map(|((k, d), hist)| {
            let ok: Vec<&serde_json::Map<String, Value>> = hist.iter().filter(|h| h["error"].is_null()).collect();
            let last = ok.last().copied(); let prev = if ok.len() > 1 { Some(ok[ok.len() - 2]) } else { None };
            let pos = last.and_then(|l| l["position"].as_i64()); let pp = prev.and_then(|p| p["position"].as_i64());
            json!({"keyword": k, "device": d, "position": pos, "previous": pp, "change": match (pp, pos) { (Some(a), Some(b)) => json!(a - b), _ => Value::Null },
                "url": last.map(|l| l["url"].clone()), "serp_features": last.and_then(|l| serde_json::from_str::<Value>(l["features"].as_str().unwrap_or("[]")).ok()),
                "provider": last.map(|l| l["provider"].clone()), "checked_at": last.map(|l| l["checked_at"].clone()),
                "history": ok.iter().map(|h| json!({"at": h["checked_at"], "position": h["position"]})).collect::<Vec<_>>(),
                "last_error": hist.last().and_then(|h| h["error"].as_str().map(String::from))})
        }).collect();
        let ranked: Vec<i64> = items.iter().filter_map(|i| i["position"].as_i64()).collect();
        Ok(json!({"keywords": items.len(), "ranked": ranked.len(), "top3": ranked.iter().filter(|p| **p <= 3).count(), "top10": ranked.iter().filter(|p| **p <= 10).count(),
            "avg_position": if ranked.is_empty() { Value::Null } else { json!((ranked.iter().sum::<i64>() as f64 / ranked.len() as f64 * 10.0).round() / 10.0) }, "items": items}))
    }

    /// Domains that rank with the site most often in its latest checks (SERP overlap).
    pub fn serp_competitors(&self, site_id: i64) -> Result<Value> {
        let host = self.site(site_id)?["host"].as_str().unwrap_or("").to_string();
        let rows = self.db.rows("SELECT keyword, top FROM rank_checks WHERE id IN (SELECT MAX(id) FROM rank_checks WHERE site_id=?1 AND error IS NULL GROUP BY keyword, device)", [site_id])?;
        let mut counts: std::collections::HashMap<String, (usize, f64)> = Default::default();
        for r in &rows {
            for t in serde_json::from_str::<Vec<Value>>(r["top"].as_str().unwrap_or("[]")).unwrap_or_default() {
                let d = crate::net::registrable_host(t["domain"].as_str().unwrap_or(""));
                if d.is_empty() || d == host { continue; }
                let e = counts.entry(d).or_default(); e.0 += 1; e.1 += t["position"].as_f64().unwrap_or(0.0);
            }
        }
        let mut v: Vec<Value> = counts.into_iter().map(|(d, (n, sum))| json!({"domain": d, "shared_keywords": n, "avg_position": (sum / n as f64 * 10.0).round() / 10.0})).collect();
        v.sort_by(|a, b| b["shared_keywords"].as_u64().cmp(&a["shared_keywords"].as_u64()));
        Ok(json!({"keywords_checked": rows.len(), "competitors": v.into_iter().take(25).collect::<Vec<_>>()}))
    }

    /// Fill search volume, CPC and difficulty from DataForSEO.
    pub async fn keyword_data(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        let location = b["location"].as_str().unwrap_or("United States");
        let language = b["language"].as_str().unwrap_or("en");
        let kws: Vec<String> = self.list_keywords(site_id)?.iter().filter_map(|k| k["keyword"].as_str().map(String::from)).take(1000).collect();
        if kws.is_empty() { return Err(bad("add keywords to this site first")); }
        self.require_integration("dataforseo")?;
        let vol = dfs_post(self, "/v3/keywords_data/google_ads/search_volume/live", json!([{"keywords": kws, "location_name": location, "language_code": language}])).await?;
        let mut updated = 0;
        for r in vol["tasks"][0]["result"].as_array().cloned().unwrap_or_default() {
            let k = r["keyword"].as_str().unwrap_or("").to_lowercase();
            updated += self.db.exec("UPDATE keywords SET volume=?1, cpc=?2, source='dataforseo', data_updated_at=?3 WHERE site_id=?4 AND keyword=?5",
                rusqlite::params![r["search_volume"].as_i64(), r["cpc"].as_f64(), crate::now(), site_id, k])?;
        }
        let mut diff_note = Value::Null;
        match dfs_post(self, "/v3/dataforseo_labs/google/bulk_keyword_difficulty/live", json!([{"keywords": kws, "location_name": location, "language_code": language}])).await {
            Ok(d) => for it in d["tasks"][0]["result"][0]["items"].as_array().cloned().unwrap_or_default() {
                self.db.exec("UPDATE keywords SET difficulty=?1 WHERE site_id=?2 AND keyword=?3", rusqlite::params![it["keyword_difficulty"].as_f64(), site_id, it["keyword"].as_str().unwrap_or("").to_lowercase()])?;
            },
            Err(e) => diff_note = json!(format!("Difficulty not updated: {e}")),
        }
        Ok(json!({"updated": updated, "source": "DataForSEO (Google Ads search volume, DataForSEO Labs difficulty)", "location": location, "difficulty_note": diff_note}))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    #[test]
    fn parse_both() {
        let dfs = json!({"items": [{"type":"featured_snippet"},{"type":"organic","rank_group":1,"url":"https://other.test/a","domain":"other.test"},{"type":"organic","rank_group":2,"url":"https://www.mysite.test/p","domain":"www.mysite.test"},{"type":"people_also_ask"}]});
        let s = super::parse_dfs(&dfs, "mysite.test");
        assert_eq!(s.position, Some(2)); assert_eq!(s.features, vec!["featured_snippet", "people_also_ask"]);
        let sa = json!({"organic_results": [{"position":1,"link":"https://a.test"},{"position":7,"link":"https://blog.mysite.test/x"}], "related_questions": []});
        let s2 = super::parse_serpapi(&sa, "mysite.test");
        assert_eq!(s2.position, Some(7)); assert!(s2.features.contains(&"people_also_ask".to_string()));
    }
}
