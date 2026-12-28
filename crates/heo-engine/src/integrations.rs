//! Data provider connections (keys sealed in the vault). Nothing here is active until the user adds credentials.
use crate::app::{bad, not_found, App};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};

pub struct IntegrationDef { pub name: &'static str, pub title: &'static str, pub fields: &'static [(&'static str, &'static str, bool)], pub gives: &'static str, pub help: &'static str, pub cost: &'static str }

/// (field, label, secret)
pub static DEFS: &[IntegrationDef] = &[
    IntegrationDef { name: "pagespeed", title: "Google PageSpeed Insights", fields: &[("api_key", "API key (optional, raises the quota)", true)],
        gives: "Core Web Vitals field data (CrUX: LCP, INP, CLS, FCP, TTFB) and Lighthouse lab scores", help: "Works without a key at a low daily quota. Create a key in Google Cloud Console → APIs & Services → Credentials and enable the PageSpeed Insights API.", cost: "Free" },
    IntegrationDef { name: "dataforseo", title: "DataForSEO", fields: &[("login", "API login", false), ("password", "API password", true)],
        gives: "Google rank tracking (organic positions + SERP features), search volume, CPC and keyword difficulty", help: "Sign up at dataforseo.com; the API login and password are in your dashboard under API Access.", cost: "Paid per request (your account is charged by DataForSEO)" },
    IntegrationDef { name: "serpapi", title: "SerpApi", fields: &[("api_key", "API key", true)],
        gives: "Google rank tracking (organic positions + SERP features)", help: "Sign up at serpapi.com; the key is on your account page.", cost: "Free tier, then paid per search" },
    IntegrationDef { name: "google", title: "Google Search Console + GA4", fields: &[("client_id", "OAuth client ID (Desktop app)", false), ("client_secret", "OAuth client secret", true)],
        gives: "Search Console clicks, impressions, CTR, positions by query/page; GA4 sessions by source including AI assistants", help: "In Google Cloud Console create an OAuth client of type Desktop app, enable the Search Console API, Google Analytics Data API and Admin API, paste the ID and secret here, then press Connect Google.", cost: "Free" },
    IntegrationDef { name: "bing", title: "Bing Webmaster Tools", fields: &[("api_key", "API key", true)],
        gives: "Bing search queries, clicks, impressions and positions", help: "Bing Webmaster Tools → Settings → API access → API key.", cost: "Free" },
];

impl App {
    pub fn integration(&self, name: &str) -> Result<Option<Value>> {
        let Some(r) = self.db.row("SELECT data_sealed FROM integrations WHERE name=?1", [name])? else { return Ok(None) };
        Ok(Some(serde_json::from_str(&self.vault.open_secret(r["data_sealed"].as_str().unwrap_or(""))?)?))
    }
    pub fn require_integration(&self, name: &str) -> Result<Value> {
        let title = DEFS.iter().find(|d| d.name == name).map(|d| d.title).unwrap_or(name);
        self.integration(name)?.ok_or_else(|| bad(format!("{title} is not connected. Add it under Integrations (heo integration set {name} ...)")))
    }
    pub fn save_integration_data(&self, name: &str, data: &Value, meta: &Value) -> Result<()> {
        self.db.exec("INSERT INTO integrations (name, data_sealed, meta, updated_at) VALUES (?1,?2,?3,?4) ON CONFLICT(name) DO UPDATE SET data_sealed=excluded.data_sealed, meta=excluded.meta, updated_at=excluded.updated_at",
            rusqlite::params![name, self.vault.seal(&data.to_string())?, meta.to_string(), crate::now()])?;
        Ok(())
    }
    pub fn set_integration(&self, name: &str, b: &Value) -> Result<Value> {
        let def = DEFS.iter().find(|d| d.name == name).ok_or_else(|| not_found("integration"))?;
        let mut data = self.integration(name)?.unwrap_or(json!({}));
        for (f, _, _) in def.fields {
            if let Some(v) = b.get(*f).and_then(|v| v.as_str()) { let v = v.trim(); if v.is_empty() { data.as_object_mut().map(|o| o.remove(*f)); } else { data[*f] = json!(v); } }
        }
        let meta = self.db.row("SELECT meta FROM integrations WHERE name=?1", [name])?.and_then(|r| serde_json::from_str(r["meta"].as_str().unwrap_or("{}")).ok()).unwrap_or(json!({}));
        self.save_integration_data(name, &data, &meta)?;
        Ok(self.list_integrations()?.into_iter().find(|i| i["name"] == name).unwrap_or(Value::Null))
    }
    pub fn delete_integration(&self, name: &str) -> Result<Value> { self.db.exec("DELETE FROM integrations WHERE name=?1", [name])?; Ok(json!({"ok": true})) }
    pub fn list_integrations(&self) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        for d in DEFS {
            let data = self.integration(d.name).ok().flatten();
            let meta: Value = self.db.row("SELECT meta, updated_at FROM integrations WHERE name=?1", [d.name])?.map(|r| { let mut m: Value = serde_json::from_str(r["meta"].as_str().unwrap_or("{}")).unwrap_or(json!({})); m["updated_at"] = r["updated_at"].clone(); m }).unwrap_or(json!({}));
            let required: Vec<&str> = d.fields.iter().map(|f| f.0).filter(|f| !(d.name == "pagespeed")).collect();
            let configured = match &data { Some(v) => required.iter().all(|f| v.get(*f).map(|x| x.as_str().map(|s| !s.is_empty()).unwrap_or(false)).unwrap_or(false)), None => d.name == "pagespeed" };
            let connected = if d.name == "google" { data.as_ref().map(|v| v.get("refresh_token").is_some()).unwrap_or(false) } else { configured };
            let fields: Vec<Value> = d.fields.iter().map(|(f, l, secret)| {
                let val = data.as_ref().and_then(|v| v.get(*f)).and_then(|v| v.as_str()).unwrap_or("");
                json!({"name": f, "label": l, "secret": secret, "set": !val.is_empty(), "value": if *secret || val.is_empty() { Value::Null } else { json!(val) }})
            }).collect();
            out.push(json!({"name": d.name, "title": d.title, "gives": d.gives, "help": d.help, "cost": d.cost, "fields": fields, "configured": configured, "connected": connected, "meta": meta}));
        }
        out.push(json!({"name": "lighthouse", "title": "Lighthouse CLI (local)", "gives": "Lab performance, SEO, accessibility and best-practice scores run on this computer", "help": "Install Node.js, then run: npm install -g lighthouse. HEO uses it when PageSpeed Insights is unavailable or when you pick 'Local Lighthouse'.", "cost": "Free", "fields": [], "configured": crate::render::lighthouse_path().is_some(), "connected": crate::render::lighthouse_path().is_some(), "meta": {}}));
        out.push(json!({"name": "browser", "title": "Headless browser (Edge/Chrome)", "gives": "JavaScript rendering for crawls and PDF reports", "help": "Uses Microsoft Edge, Google Chrome, Brave or Chromium already installed on this computer.", "cost": "Free", "fields": [], "configured": crate::render::browser_path().is_some(), "connected": crate::render::browser_path().is_some(), "meta": {"path": crate::render::browser_path().map(|p| p.display().to_string())}}));
        Ok(out)
    }
    pub async fn test_integration(&self, name: &str) -> Result<Value> {
        let t0 = std::time::Instant::now();
        let r: Result<String> = async {
            match name {
                "pagespeed" => { let v = crate::cwv::pagespeed(self, "https://www.example.com/", "mobile").await?; Ok(format!("PageSpeed answered (performance {}).", v["lab"]["performance"])) }
                "dataforseo" => { let v = crate::rank::dfs_get(self, "/v3/appendix/user_data").await?; Ok(format!("Connected. Balance: {} USD.", v["tasks"][0]["result"][0]["money"]["balance"])) }
                "serpapi" => {
                    let k = self.require_integration("serpapi")?;
                    let v: Value = crate::net::api_client(30).get("https://serpapi.com/account.json").query(&[("api_key", k["api_key"].as_str().unwrap_or(""))]).send().await?.json().await?;
                    if let Some(e) = v["error"].as_str() { return Err(anyhow!(e.to_string())); }
                    Ok(format!("Connected. Searches left this month: {}.", v["total_searches_left"]))
                }
                "google" => { let v = crate::google::gsc_sites(self).await?; Ok(format!("Connected. {} Search Console properties.", v.as_array().map(|a| a.len()).unwrap_or(0))) }
                "bing" => { let v = crate::google::bing_sites(self).await?; Ok(format!("Connected. {} Bing sites.", v.as_array().map(|a| a.len()).unwrap_or(0))) }
                "lighthouse" => crate::render::lighthouse_path().map(|p| format!("Found at {}", p.display())).ok_or_else(|| anyhow!("lighthouse is not on PATH (npm install -g lighthouse)")),
                "browser" => crate::render::browser_path().map(|p| format!("Found at {}", p.display())).ok_or_else(|| anyhow!("no Edge, Chrome, Brave or Chromium found")),
                _ => Err(not_found("integration")),
            }
        }.await;
        Ok(match r { Ok(m) => json!({"ok": true, "message": m, "ms": t0.elapsed().as_millis() as u64}), Err(e) => json!({"ok": false, "message": e.to_string(), "ms": t0.elapsed().as_millis() as u64}) })
    }
}
