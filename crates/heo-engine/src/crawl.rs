//! Async website crawler: robots.txt, sitemaps, redirect chains, concurrency, live progress, cancel.
use crate::{app::App, audit, html, net, robots::Robots};
use anyhow::Result;
use futures::stream::{FuturesUnordered, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::Ordering;
use url::Url;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CrawlSettings {
    #[serde(default = "d_max_pages")] pub max_pages: usize,
    #[serde(default = "d_depth")] pub max_depth: usize,
    #[serde(default = "d_conc")] pub concurrency: usize,
    #[serde(default)] pub delay_ms: u64,
    #[serde(default = "d_true")] pub respect_robots: bool,
    #[serde(default)] pub allow_private: bool,
    #[serde(default)] pub user_agent: Option<String>,
    /// Render each HTML page with the installed headless browser (for JavaScript sites).
    #[serde(default)] pub render_js: bool,
}
fn d_max_pages() -> usize { 500 }
fn d_depth() -> usize { 10 }
fn d_conc() -> usize { 8 }
fn d_true() -> bool { true }
impl Default for CrawlSettings {
    fn default() -> Self { serde_json::from_str("{}").unwrap() }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Og { pub title: Option<String>, pub description: Option<String>, pub image: Option<String> }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HrefLang { pub lang: String, pub url: String }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Hop { pub url: String, pub status: u16 }

/// One crawled URL. The first block is the public API shape; the rest feeds the audits.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PageRecord {
    #[serde(default)] pub id: i64,
    pub url: String,
    pub final_url: String,
    pub status: u16,
    pub depth: usize,
    pub redirect_chain: Vec<Hop>,
    pub content_type: String,
    pub bytes: usize,
    pub load_ms: u64,
    pub title: Option<String>,
    pub meta_description: Option<String>,
    pub h1: Vec<String>,
    pub canonical: Option<String>,
    pub robots_meta: Option<String>,
    pub indexable: bool,
    pub word_count: usize,
    pub inlinks: usize,
    pub outlinks_internal: usize,
    pub outlinks_external: usize,
    pub images: usize,
    pub images_missing_alt: usize,
    pub schema_types: Vec<String>,
    pub lang: Option<String>,
    pub hreflang: Vec<HrefLang>,
    pub og: Og,
    pub in_sitemap: bool,
    // internal
    #[serde(default)] pub x_robots: Option<String>,
    #[serde(default)] pub headings: Vec<html::Heading>,
    #[serde(default)] pub viewport: bool,
    #[serde(default)] pub http_resources: usize,
    #[serde(default)] pub jsonld_errors: Vec<String>,
    #[serde(default)] pub script_count: usize,
    #[serde(default)] pub simhash: u64,
    #[serde(default)] pub nofollow_internal: usize,
    #[serde(default)] pub loop_detected: bool,
    #[serde(default)] pub error: Option<String>,
    #[serde(default)] pub security_headers: Vec<String>,
    #[serde(default)] pub rendered: bool,
    #[serde(default)] pub raw_word_count: Option<usize>,
}

pub fn record_from(f: &net::Fetched, depth: usize, pd: Option<&html::PageData>, error: Option<String>) -> PageRecord {
    let ct = f.headers.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let x_robots = f.headers.get("x-robots-tag").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
    let mut sec = Vec::new();
    for h in ["strict-transport-security", "content-security-policy", "x-content-type-options", "x-frame-options", "referrer-policy", "permissions-policy"] {
        if f.headers.contains_key(h) { sec.push(h.to_string()); }
    }
    let mut r = PageRecord {
        url: f.url.to_string(), final_url: f.final_url.to_string(), status: f.status, depth,
        redirect_chain: f.chain.iter().map(|(u, s)| Hop { url: u.clone(), status: *s }).collect(),
        content_type: ct, bytes: f.body.len(), load_ms: f.ms, x_robots, loop_detected: f.loop_detected, error,
        security_headers: sec, ..Default::default()
    };
    if let Some(p) = pd {
        r.title = p.title.clone();
        r.meta_description = p.meta_description.clone();
        r.h1 = p.headings.iter().filter(|h| h.level == 1).map(|h| h.text.clone()).collect();
        r.headings = p.headings.clone();
        r.canonical = p.canonical.clone();
        r.robots_meta = p.robots_meta.clone();
        r.word_count = p.word_count;
        r.outlinks_internal = p.links.iter().filter(|l| l.internal).count();
        r.outlinks_external = p.links.iter().filter(|l| !l.internal).count();
        r.nofollow_internal = p.links.iter().filter(|l| l.internal && l.nofollow).count();
        r.images = p.images.len();
        r.images_missing_alt = p.images.iter().filter(|i| i.alt.is_none()).count();
        let mut types = html::jsonld_types(&p.jsonld);
        types.extend(p.microdata_types.iter().cloned());
        types.sort(); types.dedup();
        r.schema_types = types;
        r.lang = p.lang.clone();
        r.hreflang = p.hreflang.iter().map(|(l, u)| HrefLang { lang: l.clone(), url: u.clone() }).collect();
        r.og = Og { title: p.og.get("title").cloned(), description: p.og.get("description").cloned(), image: p.og.get("image").cloned() };
        r.viewport = p.viewport;
        r.http_resources = p.http_resources;
        r.jsonld_errors = p.jsonld_errors.clone();
        r.script_count = p.script_count;
        r.simhash = html::simhash(&p.text);
    }
    let noindex = |s: &Option<String>| s.as_deref().map(|v| v.to_lowercase().contains("noindex") || v.to_lowercase().contains("none")).unwrap_or(false);
    let canon_other = r.canonical.as_deref().map(|c| trim_slash(c) != trim_slash(&r.final_url)).unwrap_or(false);
    r.indexable = r.status == 200 && r.redirect_chain.is_empty() && !noindex(&r.robots_meta) && !noindex(&r.x_robots) && !canon_other && r.content_type.contains("html");
    r
}

pub fn trim_slash(s: &str) -> &str { s.trim_end_matches('/') }

pub async fn load_robots(client: &reqwest::Client, origin: &Url, allow_private: bool) -> (Option<Robots>, u16) {
    let Ok(u) = origin.join("/robots.txt") else { return (None, 0) };
    match net::fetch(client, &u, allow_private, 512 * 1024).await {
        Ok(f) if f.status == 200 => (Some(Robots::parse(&String::from_utf8_lossy(&f.body))), 200),
        Ok(f) => (None, f.status),
        Err(_) => (None, 0),
    }
}

/// Read sitemap URLs (follows sitemap indexes, up to 20 files / 20,000 URLs).
pub async fn load_sitemaps(client: &reqwest::Client, origin: &Url, robots: Option<&Robots>, allow_private: bool) -> (Vec<String>, Vec<String>) {
    let mut queue: VecDeque<String> = robots.map(|r| r.sitemaps.clone()).unwrap_or_default().into();
    if queue.is_empty() { if let Ok(u) = origin.join("/sitemap.xml") { queue.push_back(u.to_string()); } }
    let loc = regex::Regex::new(r"(?is)<loc>\s*(?:<!\[CDATA\[)?\s*(.*?)\s*(?:\]\]>)?\s*</loc>").unwrap();
    let mut urls = Vec::new();
    let mut found = Vec::new();
    let mut files = 0;
    while let Some(s) = queue.pop_front() {
        files += 1; if files > 20 || urls.len() > 20_000 { break; }
        let Ok(u) = Url::parse(&s) else { continue };
        let Ok(f) = net::fetch(client, &u, allow_private, 20 * 1024 * 1024).await else { continue };
        if f.status != 200 { continue; }
        let body = String::from_utf8_lossy(&f.body).to_string();
        if !body.contains("<urlset") && !body.contains("<sitemapindex") { continue; }
        found.push(s.clone());
        let is_index = body.contains("<sitemapindex");
        for c in loc.captures_iter(&body) {
            let v = c[1].replace("&amp;", "&");
            if is_index { queue.push_back(v) } else { urls.push(v) }
        }
    }
    (urls, found)
}

pub async fn run(app: App, crawl_id: i64) -> Result<()> {
    let res = run_inner(&app, crawl_id).await;
    if let Err(e) = &res {
        let _ = app.db.exec("UPDATE crawls SET status='failed', error=?1, finished_at=?2 WHERE id=?3", rusqlite::params![e.to_string(), crate::now(), crawl_id]);
        app.emit(serde_json::json!({"kind":"crawl_progress","crawl_id":crawl_id,"status":"failed","pages_done":0,"queued":0,"errors":1}));
    }
    app.cancels.lock().remove(&crawl_id);
    res
}

async fn run_inner(app: &App, crawl_id: i64) -> Result<()> {
    let row = app.db.row("SELECT start_url, settings FROM crawls WHERE id=?1", [crawl_id])?.ok_or_else(|| anyhow::anyhow!("crawl not found"))?;
    let start = Url::parse(row["start_url"].as_str().unwrap_or(""))?;
    let settings: CrawlSettings = serde_json::from_str(row["settings"].as_str().unwrap_or("{}")).unwrap_or_default();
    let cancel = app.cancel_flag(crawl_id);
    let ua = settings.user_agent.clone().unwrap_or_else(|| app.config.read().user_agent.clone());
    let client = net::client(&ua, 20);
    app.db.exec("UPDATE crawls SET status='running', heartbeat_at=?2 WHERE id=?1", rusqlite::params![crawl_id, crate::now()])?;
    net::check_target(&start, settings.allow_private).await?;

    let host = net::registrable_host(start.host_str().unwrap_or(""));
    let (robots, robots_status) = load_robots(&client, &start, settings.allow_private).await;
    let (sitemap_urls, sitemap_files) = load_sitemaps(&client, &start, robots.as_ref(), settings.allow_private).await;
    let sitemap_set: HashSet<String> = sitemap_urls.iter().map(|s| s.clone()).collect();
    let delay = settings.delay_ms.max(robots.as_ref().and_then(|r| r.crawl_delay("HEO-Bot")).map(|d| (d * 1000.0) as u64).unwrap_or(0).min(10_000));

    let mut queue: VecDeque<(Url, usize)> = VecDeque::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut sitemap_seeds: VecDeque<Url> = sitemap_urls.iter().filter_map(|s| Url::parse(s).ok()).filter(|u| u.host_str().map(net::registrable_host).as_deref() == Some(host.as_str())).collect();
    // resuming a paused crawl: pages already fetched are seen, the saved frontier is the queue
    let frontier = app.db.rows("SELECT url, depth FROM crawl_frontier WHERE crawl_id=?1", [crawl_id])?;
    let resumed = !frontier.is_empty() || app.db.count("SELECT COUNT(*) FROM pages WHERE crawl_id=?1", [crawl_id])? > 0;
    let (mut done0, mut errors0) = (0usize, 0usize);
    if resumed {
        for p in app.db.rows("SELECT url, status FROM pages WHERE crawl_id=?1", [crawl_id])? { seen.insert(p["url"].as_str().unwrap_or("").to_string()); done0 += 1; if p["status"].as_i64() == Some(0) { errors0 += 1; } }
        let mut sm = VecDeque::new();
        for f in &frontier {
            let Ok(u) = Url::parse(f["url"].as_str().unwrap_or("")) else { continue };
            let d = f["depth"].as_i64().unwrap_or(0) as usize;
            if d == audit::SITEMAP_ONLY { sm.push_back(u); } else if seen.insert(u.to_string()) { queue.push_back((u, d)); }
        }
        sitemap_seeds = sm;
        app.db.exec("DELETE FROM crawl_frontier WHERE crawl_id=?1", [crawl_id])?;
    } else {
        seen.insert(start.to_string());
        queue.push_back((start.clone(), 0));
    }
    let max = settings.max_pages.clamp(1, 100_000);
    let conc = if settings.render_js { settings.concurrency.clamp(1, 3) } else { settings.concurrency.clamp(1, 64) };
    if settings.render_js && crate::render::browser_path().is_none() { anyhow::bail!("JavaScript rendering needs Microsoft Edge, Google Chrome, Brave or Chromium installed"); }
    let mut inflight = FuturesUnordered::new();
    let (mut done, mut errors) = (done0, errors0);
    let mut started = done0;
    let mut pending: HashMap<String, usize> = HashMap::new();
    let mut last_emit = std::time::Instant::now();

    loop {
        if cancel.load(Ordering::Relaxed) { break; }
        while inflight.len() < conc && started < max {
            let idle = inflight.is_empty();
            let next = queue.pop_front().or_else(|| {
                if !idle { return None; } // sitemap-only URLs wait until link discovery is finished
                while let Some(u) = sitemap_seeds.pop_front() { if seen.insert(u.to_string()) { return Some((u, audit::SITEMAP_ONLY)); } }
                None
            });
            let Some((u, depth)) = next else { break };
            if settings.respect_robots {
                if let Some(r) = &robots {
                    let path = match u.query() { Some(q) => format!("{}?{}", u.path(), q), None => u.path().to_string() };
                    if !r.check(&ua, &path).0 { continue; }
                }
            }
            started += 1;
            pending.insert(u.to_string(), depth);
            let c = client.clone();
            let ap = settings.allow_private;
            let render = settings.render_js;
            inflight.push(async move {
                if delay > 0 { tokio::time::sleep(std::time::Duration::from_millis(delay)).await; }
                let res = net::fetch(&c, &u, ap, 8 * 1024 * 1024).await;
                let mut dom = None;
                if let Ok(f) = &res {
                    let is_html = f.headers.get("content-type").and_then(|v| v.to_str().ok()).map(|s| s.contains("html")).unwrap_or(false);
                    if render && is_html && f.status == 200 && f.chain.is_empty() { dom = crate::render::render_dom(f.final_url.as_str(), 6000).await.ok(); }
                }
                (u, depth, res, dom)
            });
        }
        let Some((u, depth, res, dom)) = inflight.next().await else { break };
        pending.remove(&u.to_string());
        done += 1;
        let (rec, links) = match res {
            Ok(f) => {
                let is_html = f.headers.get("content-type").and_then(|v| v.to_str().ok()).map(|s| s.contains("html")).unwrap_or(false);
                if is_html && f.status == 200 && f.chain.is_empty() {
                    let body = String::from_utf8_lossy(&f.body).to_string();
                    let raw_words = dom.as_ref().map(|_| html::parse(&body, &f.final_url).word_count);
                    let pd = html::parse(dom.as_deref().unwrap_or(&body), &f.final_url);
                    let mut rec = record_from(&f, depth, Some(&pd), None);
                    rec.rendered = dom.is_some();
                    rec.raw_word_count = raw_words;
                    if depth == 0 { audit::check_homepage_extra(&mut rec); }
                    (rec, pd.links)
                } else {
                    (record_from(&f, depth, None, None), vec![])
                }
            }
            Err(e) => {
                errors += 1;
                let rec = PageRecord { url: u.to_string(), final_url: u.to_string(), status: 0, depth, error: Some(e.to_string()), ..Default::default() };
                (rec, vec![])
            }
        };
        // follow a redirect's target too
        if rec.final_url != rec.url && !rec.loop_detected {
            if let Ok(fu) = Url::parse(&rec.final_url) {
                if fu.host_str().map(net::registrable_host).as_deref() == Some(host.as_str()) && seen.insert(fu.to_string()) { queue.push_back((fu, depth)); }
            }
        }
        let mut rec = rec;
        rec.in_sitemap = sitemap_set.contains(&rec.url);
        {
            let c = app.db.conn.lock();
            let tx = c.unchecked_transaction()?;
            tx.execute("INSERT OR IGNORE INTO pages (crawl_id, url, status, depth, simhash, data) VALUES (?1,?2,?3,?4,?5,?6)",
                rusqlite::params![crawl_id, rec.url, rec.status as i64, rec.depth as i64, rec.simhash as i64, serde_json::to_string(&rec)?])?;
            for l in &links {
                tx.execute("INSERT INTO links (crawl_id, from_url, to_url, nofollow, internal) VALUES (?1,?2,?3,?4,?5)",
                    rusqlite::params![crawl_id, rec.final_url, l.url, l.nofollow as i64, l.internal as i64])?;
            }
            tx.commit()?;
        }
        if depth < settings.max_depth {
            for l in links.iter().filter(|l| l.internal) {
                if let Ok(lu) = Url::parse(&l.url) {
                    if seen.insert(lu.to_string()) { queue.push_back((lu, depth + 1)); }
                }
            }
        }
        if last_emit.elapsed().as_millis() > 250 || inflight.is_empty() {
            last_emit = std::time::Instant::now();
            let q = queue.len() + sitemap_seeds.len();
            app.db.exec("UPDATE crawls SET pages_done=?1, queued=?2, errors=?3, heartbeat_at=?5 WHERE id=?4", rusqlite::params![done as i64, q as i64, errors as i64, crawl_id, crate::now()])?;
            // a pause requested from another HEO process (CLI, desktop app) arrives through the database
            if app.db.row("SELECT status FROM crawls WHERE id=?1", [crawl_id])?.map(|r| r["status"] == "pausing").unwrap_or(false) { cancel.store(true, Ordering::Relaxed); }
            app.emit(serde_json::json!({"kind":"crawl_progress","crawl_id":crawl_id,"pages_done":done,"queued":q,"errors":errors,"status":"running"}));
        }
    }
    let cancelled = cancel.load(Ordering::Relaxed);
    let pausing = cancelled && app.db.row("SELECT status FROM crawls WHERE id=?1", [crawl_id])?.map(|r| r["status"] == "pausing").unwrap_or(false);
    if pausing {
        let c = app.db.conn.lock();
        let tx = c.unchecked_transaction()?;
        for (u, d) in pending.iter() { tx.execute("INSERT INTO crawl_frontier (crawl_id, url, depth) VALUES (?1,?2,?3)", rusqlite::params![crawl_id, u, *d as i64])?; }
        for (u, d) in queue.iter() { tx.execute("INSERT INTO crawl_frontier (crawl_id, url, depth) VALUES (?1,?2,?3)", rusqlite::params![crawl_id, u.to_string(), *d as i64])?; }
        for u in sitemap_seeds.iter() { tx.execute("INSERT INTO crawl_frontier (crawl_id, url, depth) VALUES (?1,?2,?3)", rusqlite::params![crawl_id, u.to_string(), audit::SITEMAP_ONLY as i64])?; }
        let q = pending.len() + queue.len() + sitemap_seeds.len();
        tx.execute("UPDATE crawls SET status='paused', pages_done=?1, queued=?2, errors=?3 WHERE id=?4", rusqlite::params![done as i64, q as i64, errors as i64, crawl_id])?;
        tx.commit()?;
        drop(c);
        app.emit(serde_json::json!({"kind":"crawl_progress","crawl_id":crawl_id,"pages_done":done,"queued":q,"errors":errors,"status":"paused"}));
        return Ok(());
    }
    let ctx = audit::SiteContext { robots_status, robots: robots.clone(), sitemap_files, sitemap_urls: sitemap_set, start: start.clone() };
    let score = audit::run_site(app, crawl_id, &ctx)?;
    let status = if cancelled { "cancelled" } else { "done" };
    app.db.exec("UPDATE crawls SET status=?1, pages_done=?2, queued=0, errors=?3, score=?4, finished_at=?5 WHERE id=?6",
        rusqlite::params![status, done as i64, errors as i64, score as i64, crate::now(), crawl_id])?;
    app.emit(serde_json::json!({"kind":"crawl_progress","crawl_id":crawl_id,"pages_done":done,"queued":0,"errors":errors,"status":status}));
    app.emit(serde_json::json!({"kind":"crawl_done","crawl_id":crawl_id}));
    Ok(())
}

pub fn load_pages(app: &App, crawl_id: i64) -> Result<Vec<PageRecord>> {
    let c = app.db.conn.lock();
    let mut st = c.prepare("SELECT id, data FROM pages WHERE crawl_id=?1 ORDER BY id")?;
    let rows = st.query_map([crawl_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = Vec::new();
    for r in rows { let (id, d) = r?; if let Ok(mut p) = serde_json::from_str::<PageRecord>(&d) { p.id = id; out.push(p); } }
    Ok(out)
}

pub fn inlink_counts(app: &App, crawl_id: i64) -> Result<HashMap<String, usize>> {
    let c = app.db.conn.lock();
    let mut st = c.prepare("SELECT to_url, COUNT(DISTINCT from_url) FROM links WHERE crawl_id=?1 AND internal=1 AND to_url != from_url GROUP BY to_url")?;
    let rows = st.query_map([crawl_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize)))?;
    let mut m = HashMap::new();
    for r in rows { let (u, n) = r?; m.insert(u, n); }
    Ok(m)
}
