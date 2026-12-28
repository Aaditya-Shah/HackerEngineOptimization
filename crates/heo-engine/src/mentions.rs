//! Brand-mention tracking on the web through the user's SERP provider (DataForSEO or SerpApi): pages that
//! name the brand, which ones already link to the site, and unlinked mentions as outreach opportunities.
use crate::{app::{bad, App}, rank::{dfs_post, pick_provider}};
use anyhow::{bail, Result};
use serde_json::{json, Value};

impl App {
    pub async fn scan_mentions(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        let site = self.site(site_id)?;
        let host = site["host"].as_str().unwrap_or("").to_string();
        let brand = site["brand"].as_str().filter(|s| !s.trim().is_empty()).or(site["name"].as_str()).unwrap_or("").trim().to_string();
        if brand.is_empty() { return Err(bad("set the site's brand name first")); }
        let provider = pick_provider(self, b["provider"].as_str()).map_err(|_| bad("Brand-mention tracking searches the web through DataForSEO or SerpApi (Integrations). HEO never invents mentions."))?;
        let mut queries: Vec<String> = b["queries"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        if queries.is_empty() {
            queries.push(format!("\"{brand}\" -site:{host}"));
            for a in site["aliases"].as_array().cloned().unwrap_or_default().iter().filter_map(|x| x.as_str().map(String::from)).take(3) { queries.push(format!("\"{a}\" -site:{host}")); }
        }
        let location = b["location"].as_str().unwrap_or("United States").to_string();
        let (mut new, mut seen) = (0, 0);
        for q in &queries {
            let items: Vec<(String, String, String)> = if provider == "dataforseo" {
                let v = dfs_post(self, "/v3/serp/google/organic/live/advanced", json!([{"keyword": q, "location_name": location, "language_code": "en", "depth": 50}])).await?;
                v["tasks"][0]["result"][0]["items"].as_array().cloned().unwrap_or_default().iter().filter(|i| i["type"] == "organic")
                    .map(|i| (i["url"].as_str().unwrap_or("").to_string(), i["title"].as_str().unwrap_or("").to_string(), i["description"].as_str().unwrap_or("").to_string())).collect()
            } else {
                let k = self.require_integration("serpapi")?;
                let v: Value = crate::net::api_client(60).get("https://serpapi.com/search.json").query(&[("engine", "google"), ("q", q.as_str()), ("location", location.as_str()), ("num", "50"), ("api_key", k["api_key"].as_str().unwrap_or(""))]).send().await?.json().await?;
                if let Some(e) = v["error"].as_str() { bail!("SerpApi: {e}"); }
                v["organic_results"].as_array().cloned().unwrap_or_default().iter().map(|i| (i["link"].as_str().unwrap_or("").to_string(), i["title"].as_str().unwrap_or("").to_string(), i["snippet"].as_str().unwrap_or("").to_string())).collect()
            };
            for (u, title, snippet) in items {
                let Ok(pu) = url::Url::parse(&u) else { continue };
                let d = pu.host_str().map(crate::net::registrable_host).unwrap_or_default();
                if d == host || d.ends_with(&format!(".{host}")) { continue; }
                seen += 1;
                let n = self.db.exec("INSERT INTO brand_mentions (site_id, query, url, domain, title, snippet, provider, first_seen, last_seen) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8) ON CONFLICT(site_id, url) DO UPDATE SET last_seen=excluded.last_seen, title=excluded.title, snippet=excluded.snippet",
                    rusqlite::params![site_id, q, u, d, title, snippet, provider, crate::now()])?;
                if n > 0 && self.db.opt_i64("SELECT id FROM brand_mentions WHERE site_id=?1 AND url=?2 AND first_seen=last_seen", rusqlite::params![site_id, u])?.is_some() { new += 1; }
            }
        }
        let checked = if b["check_links"] != false { self.check_mention_links(site_id, b["max_checks"].as_u64().unwrap_or(25) as usize).await? } else { 0 };
        Ok(json!({"queries": queries, "provider": provider, "results_seen": seen, "new_mentions": new, "links_checked": checked, "source": format!("Google results via {provider}")}))
    }

    /// For mentions not yet checked, fetch the page and record whether it links to the site.
    pub async fn check_mention_links(&self, site_id: i64, max: usize) -> Result<usize> {
        let host = self.site(site_id)?["host"].as_str().unwrap_or("").to_string();
        let rows = self.db.rows("SELECT id, url FROM brand_mentions WHERE site_id=?1 AND link_checked_at IS NULL ORDER BY id DESC LIMIT ?2", rusqlite::params![site_id, max as i64])?;
        let client = crate::net::client(&self.ua(), 15);
        let mut n = 0;
        for r in rows {
            let Ok(u) = url::Url::parse(r["url"].as_str().unwrap_or("")) else { continue };
            let links = match crate::net::fetch(&client, &u, false, 4 * 1024 * 1024).await {
                Ok(f) if f.status == 200 => {
                    let doc = scraper::Html::parse_document(&String::from_utf8_lossy(&f.body));
                    let sel = scraper::Selector::parse("a[href]").unwrap();
                    Some(doc.select(&sel).filter_map(|a| f.final_url.join(a.value().attr("href").unwrap_or("")).ok()).any(|t| t.host_str().map(crate::net::registrable_host).map(|h| h == host || h.ends_with(&format!(".{host}"))).unwrap_or(false)))
                }
                _ => None,
            };
            self.db.exec("UPDATE brand_mentions SET links_to_site=?1, link_checked_at=?2 WHERE id=?3", rusqlite::params![links.map(|b| b as i64), crate::now(), r["id"].as_i64()])?;
            n += 1;
        }
        Ok(n)
    }

    pub fn list_mentions(&self, site_id: i64, unlinked_only: bool) -> Result<Value> {
        let rows = self.db.rows(&format!("SELECT * FROM brand_mentions WHERE site_id=?1 {} ORDER BY last_seen DESC, id DESC LIMIT 500", if unlinked_only { "AND links_to_site=0" } else { "" }), [site_id])?;
        let total = self.db.count("SELECT COUNT(*) FROM brand_mentions WHERE site_id=?1", [site_id])?;
        let unlinked = self.db.count("SELECT COUNT(*) FROM brand_mentions WHERE site_id=?1 AND links_to_site=0", [site_id])?;
        let linked = self.db.count("SELECT COUNT(*) FROM brand_mentions WHERE site_id=?1 AND links_to_site=1", [site_id])?;
        let items: Vec<Value> = rows.into_iter().map(|mut m| { let v = m.get("links_to_site").and_then(|x| x.as_i64()); m.insert("links_to_site".into(), v.map(|x| json!(x == 1)).unwrap_or(Value::Null)); Value::Object(m) }).collect();
        Ok(json!({"total": total, "linked": linked, "unlinked": unlinked, "items": items,
            "note": "Unlinked mentions already name your brand: a short, friendly note asking the author to add a link is the most honest link-building there is (draft it with content_generate kind outreach_email)."}))
    }
}
