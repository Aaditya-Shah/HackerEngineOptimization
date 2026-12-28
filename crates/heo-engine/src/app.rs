//! The operations layer: every feature as one function returning JSON. The REST API, the CLI and the MCP
//! server all call these, so behaviour is identical everywhere.
use crate::{aeo, audit, config::{Config, Vault}, crawl, db::{self, Db}, findings, geo, html, keywords, llms, net, report, schema, visibility};
use anyhow::{anyhow, Result};
use parking_lot::{Mutex, RwLock};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{atomic::AtomicBool, Arc};

#[derive(Debug)]
pub struct ApiError(pub u16, pub String);
impl std::fmt::Display for ApiError { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(&self.1) } }
impl std::error::Error for ApiError {}
pub fn bad(m: impl Into<String>) -> anyhow::Error { ApiError(400, m.into()).into() }
pub fn not_found(what: &str) -> anyhow::Error { ApiError(404, format!("{what} not found")).into() }

#[derive(Clone)]
pub struct App {
    pub db: Db,
    pub config: Arc<RwLock<Config>>,
    pub data_dir: PathBuf,
    pub vault: Arc<Vault>,
    pub events: tokio::sync::broadcast::Sender<Value>,
    pub cancels: Arc<Mutex<HashMap<i64, Arc<AtomicBool>>>>,
    pub mcp_clients: Arc<tokio::sync::Mutex<HashMap<i64, Arc<crate::mcp::client::Client>>>>,
}

type Obj = Map<String, Value>;

fn s<'a>(b: &'a Value, k: &str) -> Option<&'a str> { b.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|x| !x.is_empty()) }
fn strs(b: &Value, k: &str) -> Vec<String> { b.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|x| !x.is_empty()).collect()).unwrap_or_default() }
fn id_of(b: &Value, k: &str) -> Result<i64> { b.get(k).and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).ok_or_else(|| bad(format!("{k} is required"))) }

impl App {
    pub fn open(data_dir: PathBuf) -> Result<App> {
        let config = Config::load_or_create(&data_dir)?;
        let db = Db::open(&data_dir.join("heo.db"))?;
        let vault = Vault::open(&data_dir)?;
        let (tx, _) = tokio::sync::broadcast::channel(512);
        Ok(App { db, config: Arc::new(RwLock::new(config)), data_dir, vault: Arc::new(vault), events: tx, cancels: Default::default(), mcp_clients: Default::default() })
    }

    pub fn allow_private(&self) -> bool { self.config.read().allow_private_default }
    pub fn ua(&self) -> String { self.config.read().user_agent.clone() }
    pub fn emit(&self, v: Value) { let _ = self.events.send(v); }
    pub fn log(&self, level: &str, msg: impl Into<String>) { self.emit(json!({"kind":"log","level":level,"message":msg.into()})); }

    pub fn cancel_flag(&self, id: i64) -> Arc<AtomicBool> { self.cancels.lock().entry(id).or_insert_with(|| Arc::new(AtomicBool::new(false))).clone() }

    // ---------------- overview / settings ----------------
    pub fn about(&self) -> Value {
        json!({"name":"HEO — HackerEngineOptimization","version":crate::VERSION,"author":crate::AUTHOR,"linkedin":crate::AUTHOR_LINKEDIN,"github":crate::AUTHOR_GITHUB,
               "data_dir": self.data_dir.display().to_string(), "db_path": self.data_dir.join("heo.db").display().to_string()})
    }

    pub fn overview(&self) -> Result<Value> {
        let c = |sql: &str| self.db.count(sql, []).unwrap_or(0);
        let mut issues = json!({"critical":0,"high":0,"medium":0,"low":0,"info":0});
        // issues of each site's latest finished crawl
        let latest = "SELECT MAX(id) FROM crawls WHERE status IN ('done','cancelled') GROUP BY site_id";
        for r in self.db.rows(&format!("SELECT severity, COUNT(*) n FROM findings WHERE crawl_id IN ({latest}) GROUP BY severity"), [])? {
            issues[r["severity"].as_str().unwrap_or("info")] = r["n"].clone();
        }
        let mut recent: Vec<findings::Finding> = Vec::new();
        for r in self.db.rows(&format!("SELECT id, data FROM findings WHERE crawl_id IN ({latest}) ORDER BY CASE severity WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'medium' THEN 2 WHEN 'low' THEN 3 ELSE 4 END, id LIMIT 10"), [])? {
            if let Ok(mut f) = serde_json::from_str::<findings::Finding>(r["data"].as_str().unwrap_or("")) { f.id = r["id"].as_i64().unwrap_or(0); recent.push(f); }
        }
        Ok(json!({
            "sites": c("SELECT COUNT(*) FROM sites"), "crawls": c("SELECT COUNT(*) FROM crawls"), "pages": c("SELECT COUNT(*) FROM pages"),
            "issues": issues, "latest_crawls": self.list_crawls(None)?.into_iter().take(8).collect::<Vec<_>>(),
            "visibility_runs": c("SELECT COUNT(*) FROM vis_runs"), "providers": c("SELECT COUNT(*) FROM providers"),
            "mcp_servers": c("SELECT COUNT(*) FROM mcp_servers"), "automations": c("SELECT COUNT(*) FROM automations"), "recent_findings": recent,
        }))
    }

    pub fn settings(&self) -> Value {
        let c = self.config.read();
        json!({"data_dir": self.data_dir.display().to_string(), "api_port": c.api_port, "allow_private_default": c.allow_private_default, "mcp_allow_writes": c.mcp_allow_writes, "mcp_allow_publish": c.mcp_allow_publish, "user_agent": c.user_agent})
    }
    pub fn update_settings(&self, b: &Value) -> Result<Value> {
        {
            let mut c = self.config.write();
            if let Some(v) = b.get("api_port").and_then(|v| v.as_u64()) { c.api_port = v as u16; }
            if let Some(v) = b.get("allow_private_default").and_then(|v| v.as_bool()) { c.allow_private_default = v; }
            if let Some(v) = b.get("mcp_allow_writes").and_then(|v| v.as_bool()) { c.mcp_allow_writes = v; }
            if let Some(v) = b.get("mcp_allow_publish").and_then(|v| v.as_bool()) { c.mcp_allow_publish = v; }
            if let Some(v) = s(b, "user_agent") { c.user_agent = v.to_string(); }
            c.save(&self.data_dir)?;
        }
        Ok(self.settings())
    }

    // ---------------- sites ----------------
    fn site_json(&self, mut m: Obj) -> Value {
        db::parse_json_cols(&mut m, &["competitors", "aliases"]);
        let id = m["id"].as_i64().unwrap_or(0);
        let last = self.db.row("SELECT id, score FROM crawls WHERE site_id=?1 AND status IN ('done','cancelled') ORDER BY id DESC LIMIT 1", [id]).ok().flatten();
        m.insert("last_crawl_id".into(), last.as_ref().map(|l| l["id"].clone()).unwrap_or(Value::Null));
        m.insert("last_score".into(), last.as_ref().map(|l| l["score"].clone()).unwrap_or(Value::Null));
        Value::Object(m)
    }
    pub fn list_sites(&self) -> Result<Vec<Value>> { Ok(self.db.rows("SELECT * FROM sites ORDER BY id", [])?.into_iter().map(|m| self.site_json(m)).collect()) }
    pub fn site(&self, id: i64) -> Result<Obj> {
        let mut m = self.db.row("SELECT * FROM sites WHERE id=?1", [id])?.ok_or_else(|| not_found("site"))?;
        db::parse_json_cols(&mut m, &["competitors", "aliases"]);
        Ok(m)
    }
    pub fn get_site(&self, id: i64) -> Result<Value> { let m = self.db.row("SELECT * FROM sites WHERE id=?1", [id])?.ok_or_else(|| not_found("site"))?; Ok(self.site_json(m)) }
    pub fn find_site_by_url(&self, url: &str) -> Result<Option<i64>> {
        let u = net::normalize_url(url)?;
        let host = net::registrable_host(u.host_str().unwrap_or(""));
        self.db.opt_i64("SELECT id FROM sites WHERE host=?1 ORDER BY id LIMIT 1", [host])
    }
    pub fn create_site(&self, b: &Value) -> Result<Value> {
        let u = net::normalize_url(s(b, "url").ok_or_else(|| bad("url is required"))?).map_err(|e| bad(format!("invalid url: {e}")))?;
        let host = net::registrable_host(u.host_str().unwrap_or(""));
        let name = s(b, "name").map(String::from).unwrap_or_else(|| host.clone());
        let id = self.db.insert("INSERT INTO sites (url, host, name, brand, competitors, aliases, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            rusqlite::params![u.to_string(), host, name, s(b, "brand").unwrap_or(""), serde_json::to_string(&strs(b, "competitors"))?, serde_json::to_string(&strs(b, "aliases"))?, crate::now()])?;
        self.get_site(id)
    }
    pub fn update_site(&self, id: i64, b: &Value) -> Result<Value> {
        let cur = self.site(id)?;
        let url = match s(b, "url") { Some(x) => net::normalize_url(x).map_err(|e| bad(e.to_string()))?.to_string(), None => cur["url"].as_str().unwrap_or("").to_string() };
        let host = net::registrable_host(url::Url::parse(&url)?.host_str().unwrap_or(""));
        let pick = |k: &str| s(b, k).map(String::from).unwrap_or_else(|| cur[k].as_str().unwrap_or("").to_string());
        let arr = |k: &str| if b.get(k).is_some() { strs(b, k) } else { cur[k].as_array().cloned().unwrap_or_default().iter().filter_map(|x| x.as_str().map(String::from)).collect() };
        self.db.exec("UPDATE sites SET url=?1, host=?2, name=?3, brand=?4, competitors=?5, aliases=?6 WHERE id=?7",
            rusqlite::params![url, host, pick("name"), pick("brand"), serde_json::to_string(&arr("competitors"))?, serde_json::to_string(&arr("aliases"))?, id])?;
        self.get_site(id)
    }
    pub fn delete_site(&self, id: i64) -> Result<Value> { if self.db.exec("DELETE FROM sites WHERE id=?1", [id])? == 0 { return Err(not_found("site")); } Ok(json!({"ok":true})) }

    // ---------------- crawls ----------------
    fn crawl_json(mut m: Obj) -> Value { db::parse_json_cols(&mut m, &["settings"]); Value::Object(m) }
    pub fn list_crawls(&self, site_id: Option<i64>) -> Result<Vec<Value>> {
        let rows = match site_id { Some(s) => self.db.rows("SELECT * FROM crawls WHERE site_id=?1 ORDER BY id DESC", [s])?, None => self.db.rows("SELECT * FROM crawls ORDER BY id DESC LIMIT 200", [])? };
        Ok(rows.into_iter().map(Self::crawl_json).collect())
    }
    pub fn get_crawl(&self, id: i64) -> Result<Value> { Ok(Self::crawl_json(self.db.row("SELECT * FROM crawls WHERE id=?1", [id])?.ok_or_else(|| not_found("crawl"))?)) }

    /// Create the crawl row; caller decides whether to spawn or await `crawl::run`.
    pub fn create_crawl(&self, b: &Value) -> Result<i64> {
        let site_id = match b.get("site_id").and_then(|v| v.as_i64()) {
            Some(id) => id,
            None => {
                let url = s(b, "url").ok_or_else(|| bad("site_id or url is required"))?;
                match self.find_site_by_url(url)? { Some(id) => id, None => self.create_site(&json!({"url": url}))?["id"].as_i64().unwrap_or(0) }
            }
        };
        let site = self.site(site_id)?;
        let mut st: crawl::CrawlSettings = serde_json::from_value(b.clone()).unwrap_or_default();
        if b.get("allow_private").is_none() { st.allow_private = self.allow_private(); }
        let start = s(b, "start_url").map(String::from).unwrap_or_else(|| site["url"].as_str().unwrap_or("").to_string());
        let id = self.db.insert("INSERT INTO crawls (site_id, start_url, status, started_at, settings) VALUES (?1,?2,'queued',?3,?4)",
            rusqlite::params![site_id, start, crate::now(), serde_json::to_string(&st)?])?;
        Ok(id)
    }
    pub fn start_crawl(&self, b: &Value) -> Result<Value> {
        let id = self.create_crawl(b)?;
        let app = self.clone();
        tokio::spawn(async move { let _ = crawl::run(app, id).await; });
        self.get_crawl(id)
    }
    /// Pause a running crawl: the unfetched URLs are saved so it can resume later, even after a restart.
    pub fn pause_crawl(&self, id: i64) -> Result<Value> {
        let n = self.db.exec("UPDATE crawls SET status='pausing' WHERE id=?1 AND status IN ('running','queued')", [id])?;
        if n == 0 { return Err(bad("only a running crawl can be paused")); }
        self.cancel_flag(id).store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(json!({"ok": true, "status": "pausing"}))
    }
    pub fn resume_crawl(&self, id: i64) -> Result<Value> {
        let c = self.get_crawl(id)?;
        if c["status"] != "paused" { return Err(bad("only a paused crawl can be resumed")); }
        self.cancels.lock().remove(&id);
        self.db.exec("UPDATE crawls SET status='running' WHERE id=?1", [id])?;
        let app = self.clone();
        tokio::spawn(async move { let _ = crawl::run(app, id).await; });
        self.get_crawl(id)
    }
    /// Finish a paused crawl without fetching more: runs the audit on the pages already crawled.
    pub fn cancel_crawl(&self, id: i64) -> Result<Value> {
        if self.db.row("SELECT status FROM crawls WHERE id=?1", [id])?.map(|r| r["status"] == "paused").unwrap_or(false) {
            self.db.exec("DELETE FROM crawl_frontier WHERE crawl_id=?1", [id])?;
            self.db.exec("UPDATE crawls SET status='running' WHERE id=?1", [id])?;
            self.cancel_flag(id).store(true, std::sync::atomic::Ordering::Relaxed);
            let app = self.clone();
            tokio::spawn(async move { let _ = crawl::run(app, id).await; });
            return Ok(json!({"ok": true}));
        }
        self.cancel_flag(id).store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(json!({"ok":true}))
    }
    pub fn pages(&self, id: i64, limit: usize, offset: usize, q: Option<&str>) -> Result<Value> {
        let mut pages = crawl::load_pages(self, id)?;
        if let Some(q) = q.filter(|q| !q.is_empty()) { let q = q.to_lowercase(); pages.retain(|p| p.url.to_lowercase().contains(&q) || p.title.as_deref().unwrap_or("").to_lowercase().contains(&q)); }
        let total = pages.len();
        let items: Vec<Value> = pages.into_iter().skip(offset).take(limit.clamp(1, 5000)).map(|p| public_page(&p)).collect();
        Ok(json!({"total": total, "items": items}))
    }
    pub fn findings(&self, id: i64, severity: Option<&str>, code: Option<&str>) -> Result<Value> {
        let all = audit::load_findings(self, id)?;
        let mut sum = json!({"critical":0,"high":0,"medium":0,"low":0,"info":0});
        for f in &all { sum[&f.severity] = json!(sum[&f.severity].as_i64().unwrap_or(0) + 1); }
        let items: Vec<&findings::Finding> = all.iter().filter(|f| severity.map(|s| s.is_empty() || f.severity == s).unwrap_or(true) && code.map(|c| c.is_empty() || f.code == c).unwrap_or(true)).collect();
        Ok(json!({"summary": sum, "items": items}))
    }
    pub fn report(&self, id: i64, format: &str) -> Result<(String, String, Vec<u8>)> {
        let crawl = self.get_crawl(id)?;
        let site = self.site(crawl["site_id"].as_i64().unwrap_or(0))?;
        let pages = crawl::load_pages(self, id)?;
        let f = audit::load_findings(self, id)?;
        if format == "xlsx" {
            let host = site["host"].as_str().unwrap_or("site").to_string();
            return Ok(("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(), format!("heo-{host}-crawl{id}.xlsx"), crate::xlsx::crawl_xlsx(&site, &crawl, &pages, &f)?));
        }
        report::crawl_report(&site, &crawl, &pages, &f, format)
    }
    /// Like `report`, plus PDF (printed by the installed browser).
    pub async fn report_any(&self, id: i64, format: &str) -> Result<(String, String, Vec<u8>)> {
        if format != "pdf" { return self.report(id, format); }
        let (_, name, html) = self.report(id, "html")?;
        let pdf = crate::render::html_to_pdf(&html).await.map_err(|e| bad(e.to_string()))?;
        Ok(("application/pdf".into(), name.replace(".html", ".pdf"), pdf))
    }

    // ---------------- single page ----------------
    async fn fetch_page(&self, url: &str, allow_private: Option<bool>) -> Result<(net::Fetched, html::PageData, String)> {
        let u = net::normalize_url(url).map_err(|e| bad(format!("invalid url: {e}")))?;
        let ap = allow_private.unwrap_or(self.allow_private());
        let client = net::client(&self.ua(), 25);
        let f = net::fetch(&client, &u, ap, 8 * 1024 * 1024).await.map_err(|e| bad(format!("could not fetch {u}: {e}")))?;
        let body = String::from_utf8_lossy(&f.body).to_string();
        let pd = html::parse(&body, &f.final_url);
        Ok((f, pd, body))
    }
    pub async fn analyze_page(&self, url: &str, allow_private: Option<bool>) -> Result<Value> {
        let (f, pd, _) = self.fetch_page(url, allow_private).await?;
        let rec = crawl::record_from(&f, 0, Some(&pd), None);
        let mut seo = audit::page_checks(&rec);
        seo.extend(audit::security_checks(&rec));
        let seo_score = findings::score(&seo, 1);
        let fu = f.final_url.to_string();
        let aeo = aeo::audit(&fu, &pd);
        let ap = allow_private.unwrap_or(self.allow_private());
        let client = net::client(&self.ua(), 15);
        let access = geo::ai_access(&client, &f.final_url, ap).await;
        let geo = geo::readiness(&fu, &pd, access);
        Ok(json!({"url": fu, "status": f.status, "load_ms": f.ms, "page": public_page(&rec), "seo": {"score": seo_score, "findings": seo}, "aeo": aeo, "geo": geo}))
    }
    pub async fn aeo_audit(&self, url: &str) -> Result<Value> { let (f, pd, _) = self.fetch_page(url, None).await?; Ok(serde_json::to_value(aeo::audit(f.final_url.as_str(), &pd))?) }
    pub async fn geo_readiness(&self, url: &str) -> Result<Value> {
        let (f, pd, _) = self.fetch_page(url, None).await?;
        let ap = self.allow_private();
        let client = net::client(&self.ua(), 15);
        let a = geo::ai_access(&client, &f.final_url, ap).await;
        Ok(serde_json::to_value(geo::readiness(f.final_url.as_str(), &pd, a))?)
    }
    pub async fn ai_access(&self, url: &str) -> Result<Value> {
        let u = net::normalize_url(url).map_err(|e| bad(e.to_string()))?;
        let ap = self.allow_private();
        net::check_target(&u, ap).await.map_err(|e| bad(e.to_string()))?;
        let client = net::client(&self.ua(), 15);
        Ok(serde_json::to_value(geo::ai_access(&client, &u, ap).await)?)
    }

    // ---------------- llms.txt ----------------
    pub async fn llms_generate(&self, b: &Value) -> Result<Value> {
        let crawl_id = if let Some(c) = b.get("crawl_id").and_then(|v| v.as_i64()) { c }
        else if let Some(sid) = b.get("site_id").and_then(|v| v.as_i64()) {
            self.db.opt_i64("SELECT id FROM crawls WHERE site_id=?1 AND status IN ('done','cancelled') ORDER BY id DESC LIMIT 1", [sid])?.ok_or_else(|| bad("this site has no finished crawl yet; run a crawl first"))?
        } else if let Some(u) = s(b, "url") {
            let id = self.create_crawl(&json!({"url": u, "max_pages": 50}))?;
            crawl::run(self.clone(), id).await?; id
        } else { return Err(bad("site_id, crawl_id or url is required")); };
        let crawl = self.get_crawl(crawl_id)?;
        let site = self.site(crawl["site_id"].as_i64().unwrap_or(0))?;
        let pages = crawl::load_pages(self, crawl_id)?;
        let home = pages.iter().find(|p| p.depth == 0);
        let name = site["brand"].as_str().filter(|x| !x.is_empty()).map(String::from).or_else(|| home.and_then(|h| h.title.clone())).unwrap_or_else(|| site["name"].as_str().unwrap_or("").to_string());
        let summary = home.and_then(|h| h.meta_description.clone());
        let txt = llms::generate(&name, summary.as_deref(), &pages);
        let full = if b.get("full").and_then(|v| v.as_bool()).unwrap_or(false) { Some(self.llms_full(&name, summary.as_deref(), &pages).await) } else { None };
        Ok(json!({"llms_txt": txt, "llms_full_txt": full, "pages_used": pages.iter().filter(|p| p.indexable).count(), "crawl_id": crawl_id}))
    }
    async fn llms_full(&self, name: &str, summary: Option<&str>, pages: &[crawl::PageRecord]) -> String {
        let client = net::client(&self.ua(), 20);
        let ap = self.allow_private() || true; // already-crawled URLs were checked at crawl time
        let mut out = format!("# {name}\n\n");
        if let Some(s) = summary { out.push_str(&format!("> {s}\n\n")); }
        for p in pages.iter().filter(|p| p.indexable).take(100) {
            let Ok(u) = url::Url::parse(&p.final_url) else { continue };
            if let Ok(f) = net::fetch(&client, &u, ap, 4 * 1024 * 1024).await {
                let md = html::to_markdown(&String::from_utf8_lossy(&f.body), &u);
                out.push_str(&format!("---\n\n## {}\n\nSource: {}\n\n{}\n\n", p.title.clone().unwrap_or_else(|| p.final_url.clone()), p.final_url, md));
            }
        }
        out
    }
    pub async fn llms_validate(&self, b: &Value) -> Result<Value> {
        let text = if let Some(t) = b.get("text").and_then(|v| v.as_str()).filter(|t| !t.trim().is_empty()) { t.to_string() }
        else if let Some(u) = s(b, "url") {
            let mut url = net::normalize_url(u).map_err(|e| bad(e.to_string()))?;
            if url.path() == "/" { url.set_path("/llms.txt"); }
            let client = net::client(&self.ua(), 15);
            let f = net::fetch(&client, &url, self.allow_private(), 2 * 1024 * 1024).await.map_err(|e| bad(e.to_string()))?;
            if f.status != 200 { return Ok(json!({"valid": false, "errors": [format!("{url} returned HTTP {}", f.status)], "warnings": [], "sections": []})); }
            String::from_utf8_lossy(&f.body).to_string()
        } else { return Err(bad("url or text is required")); };
        Ok(serde_json::to_value(llms::validate(&text))?)
    }

    // ---------------- schema ----------------
    pub fn schema_types(&self) -> Value { serde_json::to_value(schema::types()).unwrap() }
    pub fn schema_generate(&self, b: &Value) -> Result<Value> {
        let ty = s(b, "type").ok_or_else(|| bad("type is required"))?;
        if !schema::types().iter().any(|t| t.ty == ty) { return Err(bad(format!("unsupported type {ty}"))); }
        let fields = b.get("fields").and_then(|f| f.as_object()).cloned().unwrap_or_default();
        let (v, warnings) = schema::generate(ty, &fields);
        Ok(json!({"jsonld": v, "script_tag": schema::script_tag(&v), "warnings": warnings}))
    }
    pub async fn schema_validate(&self, b: &Value) -> Result<Value> {
        let values: Vec<Value> = if let Some(j) = b.get("jsonld").filter(|v| !v.is_null()) {
            match j { Value::String(t) => vec![serde_json::from_str(t).map_err(|e| bad(format!("JSON error: {e}")))?], v => vec![v.clone()] }
        } else if let Some(u) = s(b, "url") {
            let (_, pd, _) = self.fetch_page(u, None).await?;
            if !pd.jsonld_errors.is_empty() && pd.jsonld.is_empty() { return Ok(json!({"items": [{"type": "(unparseable)", "errors": pd.jsonld_errors, "warnings": [], "raw": null}]})); }
            pd.jsonld
        } else { return Err(bad("url or jsonld is required")); };
        let items: Vec<Value> = html::jsonld_items(&values).into_iter().map(|it| { let (e, w) = schema::check(&it); json!({"type": it["@type"], "errors": e, "warnings": w, "raw": it}) }).collect();
        Ok(json!({"items": items}))
    }

    // ---------------- keywords ----------------
    fn kw_json(mut m: Obj) -> Value { db::bool_cols(&mut m, &["is_question"]); if let Some(g) = m.remove("grp") { m.insert("group".into(), g); } Value::Object(m) }
    pub fn list_keywords(&self, site_id: i64) -> Result<Vec<Value>> { Ok(self.db.rows("SELECT * FROM keywords WHERE site_id=?1 ORDER BY keyword", [site_id])?.into_iter().map(Self::kw_json).collect()) }
    pub fn add_keywords(&self, site_id: i64, list: &[(String, String)], source: &str) -> Result<usize> {
        self.site(site_id)?;
        let mut n = 0;
        for (k, g) in list {
            let k = k.trim().to_lowercase();
            if k.is_empty() { continue; }
            n += self.db.exec("INSERT OR IGNORE INTO keywords (site_id, keyword, grp, intent, is_question, source) VALUES (?1,?2,?3,?4,?5,?6)",
                rusqlite::params![site_id, k, g, keywords::intent(&k), keywords::is_question(&k) as i64, source])?;
        }
        Ok(n)
    }
    pub fn create_keywords(&self, b: &Value) -> Result<Vec<Value>> {
        let sid = id_of(b, "site_id")?;
        let g = s(b, "group").unwrap_or("").to_string();
        let list: Vec<(String, String)> = strs(b, "keywords").into_iter().map(|k| (k, g.clone())).collect();
        self.add_keywords(sid, &list, "manual")?;
        self.list_keywords(sid)
    }
    pub fn import_keywords(&self, b: &Value) -> Result<Value> {
        let sid = id_of(b, "site_id")?;
        let rows = keywords::parse_csv(b.get("csv").and_then(|v| v.as_str()).unwrap_or(""));
        Ok(json!({"imported": self.add_keywords(sid, &rows, "import")?}))
    }
    pub fn delete_keyword(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM keywords WHERE id=?1", [id])?; Ok(json!({"ok":true})) }
    pub fn cluster_keywords(&self, site_id: i64) -> Result<Value> {
        let ks: Vec<String> = self.list_keywords(site_id)?.iter().filter_map(|k| k["keyword"].as_str().map(String::from)).collect();
        Ok(json!({"clusters": keywords::cluster(&ks).into_iter().map(|(l, k)| json!({"label": l, "keywords": k})).collect::<Vec<_>>()}))
    }
    pub fn cannibalization(&self, site_id: i64) -> Result<Value> {
        let ks: Vec<String> = self.list_keywords(site_id)?.iter().filter_map(|k| k["keyword"].as_str().map(String::from)).collect();
        let Some(cid) = self.db.opt_i64("SELECT id FROM crawls WHERE site_id=?1 AND status IN ('done','cancelled') ORDER BY id DESC LIMIT 1", [site_id])? else { return Ok(json!([])) };
        let pages = crawl::load_pages(self, cid)?;
        Ok(json!(keywords::cannibalization(&ks, &pages).into_iter().map(|(k, p)| json!({"keyword": k, "pages": p})).collect::<Vec<_>>()))
    }

    // ---------------- providers ----------------
    pub fn list_providers(&self) -> Result<Vec<Value>> {
        Ok(self.db.rows("SELECT id, name, kind, base_url, model, web_search, created_at, key_sealed IS NOT NULL AS has_key FROM providers ORDER BY id", [])?.into_iter().map(|mut m| { db::bool_cols(&mut m, &["web_search", "has_key"]); Value::Object(m) }).collect())
    }
    pub fn presets(&self) -> Value {
        json!(crate::ai::PRESETS.iter().map(|p| json!({"kind":p.kind,"name":p.name,"base_url":p.base_url,"default_model":p.default_model,"needs_key":p.needs_key,"supports_citations":p.supports_citations})).collect::<Vec<_>>())
    }
    pub fn create_provider(&self, b: &Value) -> Result<Value> {
        let kind = s(b, "kind").ok_or_else(|| bad("kind is required"))?;
        let preset = crate::ai::PRESETS.iter().find(|p| p.kind == kind);
        let base = s(b, "base_url").map(String::from).or(preset.map(|p| p.base_url.to_string())).ok_or_else(|| bad("base_url is required"))?;
        let model = s(b, "model").map(String::from).or(preset.map(|p| p.default_model.to_string())).ok_or_else(|| bad("model is required"))?;
        let name = s(b, "name").map(String::from).unwrap_or_else(|| preset.map(|p| p.name.to_string()).unwrap_or_else(|| kind.to_string()));
        let sealed = match s(b, "api_key") { Some(k) => Some(self.vault.seal(k)?), None => None };
        let id = self.db.insert("INSERT INTO providers (name, kind, base_url, model, key_sealed, web_search, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            rusqlite::params![name, kind, base, model, sealed, b.get("web_search").and_then(|v| v.as_bool()).unwrap_or(false) as i64, crate::now()])?;
        Ok(self.list_providers()?.into_iter().find(|p| p["id"] == id).unwrap_or(Value::Null))
    }
    pub fn delete_provider(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM providers WHERE id=?1", [id])?; Ok(json!({"ok":true})) }
    pub fn provider_cfg(&self, id: i64) -> Result<crate::ai::ProviderCfg> {
        let r = self.db.row("SELECT * FROM providers WHERE id=?1", [id])?.ok_or_else(|| not_found("provider"))?;
        let key = match r["key_sealed"].as_str() { Some(k) => Some(self.vault.open_secret(k)?), None => None };
        Ok(crate::ai::ProviderCfg { id, name: r["name"].as_str().unwrap_or("").into(), kind: r["kind"].as_str().unwrap_or("").into(), base_url: r["base_url"].as_str().unwrap_or("").into(),
            model: r["model"].as_str().unwrap_or("").into(), api_key: key, web_search: r["web_search"].as_i64().unwrap_or(0) != 0 })
    }
    /// Live model list: from a saved provider (`provider_id`) or for the add form (`kind`, `base_url?`, `api_key?`).
    pub async fn provider_models(&self, b: &Value) -> Result<Value> {
        let (kind, base, key) = if let Some(id) = b["provider_id"].as_i64() { let p = self.provider_cfg(id)?; (p.kind, p.base_url, p.api_key) } else {
            let kind = s(b, "kind").ok_or_else(|| bad("kind or provider_id is required"))?.to_string();
            let preset = crate::ai::PRESETS.iter().find(|p| p.kind == kind);
            let base = s(b, "base_url").filter(|x| !x.is_empty()).map(String::from).or(preset.map(|p| p.base_url.to_string())).ok_or_else(|| bad("base_url is required"))?;
            (kind, base, s(b, "api_key").filter(|x| !x.is_empty()).map(String::from))
        };
        let models = crate::ai::list_models(&kind, &base, key.as_deref()).await.map_err(|e| bad(format!("could not list models: {e}")))?;
        Ok(json!({"kind": kind, "count": models.len(), "models": models, "fetched_at": crate::now()}))
    }
    pub fn update_provider(&self, id: i64, b: &Value) -> Result<Value> {
        self.provider_cfg(id)?;
        if let Some(m) = s(b, "model").filter(|m| !m.trim().is_empty()) { self.db.exec("UPDATE providers SET model=?1 WHERE id=?2", rusqlite::params![m.trim(), id])?; }
        if let Some(n) = s(b, "name").filter(|m| !m.trim().is_empty()) { self.db.exec("UPDATE providers SET name=?1 WHERE id=?2", rusqlite::params![n.trim(), id])?; }
        if let Some(w) = b["web_search"].as_bool() { self.db.exec("UPDATE providers SET web_search=?1 WHERE id=?2", rusqlite::params![w as i64, id])?; }
        Ok(self.list_providers()?.into_iter().find(|p| p["id"] == id).unwrap_or(json!({"id": id})))
    }
    pub async fn test_provider(&self, id: i64) -> Result<Value> {
        let p = self.provider_cfg(id)?;
        match crate::ai::ask(&p, None, "Reply with the single word: ready").await {
            Ok(a) => Ok(json!({"ok": true, "latency_ms": a.latency_ms, "sample": a.text.chars().take(200).collect::<String>(), "error": null})),
            Err(e) => Ok(json!({"ok": false, "latency_ms": null, "sample": null, "error": e.to_string()})),
        }
    }

    // ---------------- prompts & visibility ----------------
    pub fn list_prompts(&self, site_id: i64) -> Result<Vec<Value>> { Ok(self.db.rows("SELECT * FROM prompts WHERE site_id=?1 ORDER BY id", [site_id])?.into_iter().map(Value::Object).collect()) }
    pub fn create_prompts(&self, b: &Value) -> Result<Vec<Value>> {
        let sid = id_of(b, "site_id")?; self.site(sid)?;
        let cat = s(b, "category").unwrap_or("general");
        for t in strs(b, "texts") { self.db.insert("INSERT INTO prompts (site_id, text, category, created_at) VALUES (?1,?2,?3,?4)", rusqlite::params![sid, t, cat, crate::now()])?; }
        self.list_prompts(sid)
    }
    pub fn delete_prompt(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM prompts WHERE id=?1", [id])?; Ok(json!({"ok":true})) }
    pub fn generate_prompts(&self, b: &Value) -> Result<Value> {
        let site = self.site(id_of(b, "site_id")?)?;
        let cat = s(b, "category").ok_or_else(|| bad("category is required, e.g. \"project management software\""))?;
        let brand = site["brand"].as_str().filter(|x| !x.is_empty()).or(site["name"].as_str()).unwrap_or("");
        let comps: Vec<String> = site["competitors"].as_array().cloned().unwrap_or_default().iter().filter_map(|x| x.as_str().map(String::from)).collect();
        Ok(json!({"suggestions": visibility::suggest(cat, &strs(b, "topics"), s(b, "location"), brand, &comps)}))
    }
    pub fn start_visibility(&self, b: &Value) -> Result<Value> {
        let sid = id_of(b, "site_id")?; self.site(sid)?;
        let pids: Vec<i64> = b.get("provider_ids").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default();
        let mut prids: Vec<i64> = b.get("prompt_ids").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default();
        if pids.is_empty() { return Err(bad("pick at least one AI provider (add one under AI Providers first)")); }
        if prids.is_empty() { prids = self.list_prompts(sid)?.iter().filter_map(|p| p["id"].as_i64()).collect(); }
        if prids.is_empty() { return Err(bad("this site has no prompts yet; add prompts first")); }
        let samples = b.get("samples").and_then(|v| v.as_i64()).unwrap_or(1).clamp(1, 10);
        let total = pids.len() as i64 * prids.len() as i64 * samples;
        let id = self.db.insert("INSERT INTO vis_runs (site_id, status, total, created_at, settings) VALUES (?1,'running',?2,?3,?4)",
            rusqlite::params![sid, total, crate::now(), json!({"provider_ids": pids, "prompt_ids": prids, "samples": samples}).to_string()])?;
        let app = self.clone();
        tokio::spawn(async move { let _ = visibility::run(app, id).await; });
        self.get_run(id, false)
    }
    pub fn list_runs(&self, site_id: Option<i64>) -> Result<Vec<Value>> {
        let rows = match site_id { Some(s) => self.db.rows("SELECT id, site_id, status, total, done, created_at, finished_at FROM vis_runs WHERE site_id=?1 ORDER BY id DESC", [s])?, None => self.db.rows("SELECT id, site_id, status, total, done, created_at, finished_at FROM vis_runs ORDER BY id DESC", [])? };
        Ok(rows.into_iter().map(Value::Object).collect())
    }
    pub fn get_run(&self, id: i64, detail: bool) -> Result<Value> {
        let mut m = self.db.row("SELECT id, site_id, status, total, done, created_at, finished_at FROM vis_runs WHERE id=?1", [id])?.ok_or_else(|| not_found("run"))?;
        if detail {
            let rs = visibility::responses(self, id)?;
            m.insert("metrics".into(), visibility::metrics(&rs));
            m.insert("responses".into(), Value::Array(rs.into_iter().map(Value::Object).collect()));
        }
        Ok(Value::Object(m))
    }
}

pub fn public_page(p: &crawl::PageRecord) -> Value {
    let mut v = serde_json::to_value(p).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        for k in ["headings", "viewport", "http_resources", "jsonld_errors", "script_count", "simhash", "nofollow_internal", "loop_detected", "security_headers", "x_robots"] { o.remove(k); }
    }
    v
}

pub fn err_status(e: &anyhow::Error) -> u16 { e.downcast_ref::<ApiError>().map(|a| a.0).unwrap_or(500) }

pub fn _unused() -> Result<()> { Err(anyhow!("")) }
