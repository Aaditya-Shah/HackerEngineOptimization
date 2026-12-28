//! Technical SEO audit: per-page checks plus site-wide checks (duplicates, orphans, broken links, hreflang...).
use crate::{app::App, crawl::{self, PageRecord}, findings::{self, make, Finding}, robots::Robots};
use anyhow::Result;
use std::collections::{HashMap, HashSet};
use url::Url;

pub struct SiteContext {
    pub robots_status: u16,
    pub robots: Option<Robots>,
    pub sitemap_files: Vec<String>,
    pub sitemap_urls: HashSet<String>,
    pub start: Url,
}

pub const SITEMAP_ONLY: usize = 999;

pub fn check_homepage_extra(_r: &mut PageRecord) {}

/// Checks that need only the page itself.
pub fn page_checks(p: &PageRecord) -> Vec<Finding> {
    let mut out = Vec::new();
    let u = p.url.as_str();
    if p.loop_detected { out.push(make("redirect_loop", u, format!("Chain: {}", chain_str(p)))); return out; }
    if p.status >= 500 { out.push(make("http_5xx", u, format!("HTTP {}", p.status))); return out; }
    if p.status == 0 { if let Some(e) = &p.error { out.push(make("http_5xx", u, format!("Request failed: {e}"))); } return out; }
    if (400..500).contains(&p.status) { out.push(make("http_4xx", u, format!("HTTP {}", p.status))); return out; }
    if p.redirect_chain.len() > 1 { out.push(make("redirect_chain", u, format!("{} hops: {}", p.redirect_chain.len(), chain_str(p)))); }
    if !p.redirect_chain.is_empty() { return out; } // content checks run on the final URL's own record
    if p.status != 200 || !p.content_type.contains("html") { return out; }
    let fu = p.final_url.as_str();
    if fu.starts_with("http://") { out.push(make("not_https", fu, "Final URL uses http://")); }
    if p.http_resources > 0 { out.push(make("mixed_content", fu, format!("{} resources loaded over http://", p.http_resources))); }
    match p.title.as_deref().map(str::trim) {
        None | Some("") => out.push(make("title_missing", fu, "No <title> text")),
        Some(t) => { let n = t.chars().count(); if !(30..=65).contains(&n) { out.push(make("title_length", fu, format!("{n} characters: \"{t}\""))); } }
    }
    if p.meta_description.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true) { out.push(make("meta_description_missing", fu, "No meta description")); }
    match p.h1.len() { 0 => out.push(make("h1_missing", fu, "No <h1> element")), 1 => {}, n => out.push(make("h1_multiple", fu, format!("{n} H1s: {}", p.h1.join(" | ")))) }
    let mut prev = 0u8;
    for h in &p.headings {
        if prev > 0 && h.level > prev + 1 { out.push(make("heading_skip", fu, format!("H{prev} followed by H{}: \"{}\"", h.level, h.text))); break; }
        prev = h.level;
    }
    if let (true, Some(raw)) = (p.rendered, p.raw_word_count) {
        if raw < 30 && p.word_count >= 150 { out.push(make("js_only_content", fu, format!("{raw} words in the raw HTML, {} after JavaScript ran", p.word_count))); }
    }
    if p.indexable && p.word_count < 200 {
        if p.word_count < 30 && p.script_count >= 3 { out.push(make("js_only_content", fu, format!("{} words of text in the HTML and {} scripts", p.word_count, p.script_count))); }
        else { out.push(make("thin_content", fu, format!("{} words", p.word_count))); }
    }
    if p.images_missing_alt > 0 { out.push(make("img_missing_alt", fu, format!("{} of {} images have no alt attribute", p.images_missing_alt, p.images))); }
    match &p.canonical {
        None => out.push(make("canonical_missing", fu, "No <link rel=canonical>")),
        Some(c) if crawl::trim_slash(c) != crawl::trim_slash(fu) => out.push(make("canonical_other", fu, format!("Canonical: {c}"))),
        _ => {}
    }
    let ni = |s: &Option<String>| s.as_deref().map(|v| v.to_lowercase().contains("noindex")).unwrap_or(false);
    if ni(&p.robots_meta) || ni(&p.x_robots) { out.push(make("noindex", fu, format!("meta robots: {:?}, X-Robots-Tag: {:?}", p.robots_meta, p.x_robots))); }
    if p.load_ms > 1500 { out.push(make("slow_response", fu, format!("{} ms to download", p.load_ms))); }
    if p.bytes > 1_000_000 { out.push(make("large_page", fu, format!("{} KB", p.bytes / 1024))); }
    if !p.viewport { out.push(make("viewport_missing", fu, "No <meta name=viewport>")); }
    if p.lang.is_none() { out.push(make("lang_missing", fu, "<html> has no lang attribute")); }
    let bad: Vec<_> = p.hreflang.iter().filter(|h| !valid_hreflang(&h.lang)).map(|h| h.lang.clone()).collect();
    if !bad.is_empty() { out.push(make("hreflang_invalid", fu, format!("Invalid values: {}", bad.join(", ")))); }
    let missing_og: Vec<&str> = [("title", &p.og.title), ("description", &p.og.description), ("image", &p.og.image)].iter().filter(|(_, v)| v.is_none()).map(|(k, _)| *k).collect();
    if !missing_og.is_empty() { out.push(make("og_missing", fu, format!("Missing og:{}", missing_og.join(", og:")))); }
    if p.schema_types.is_empty() && p.jsonld_errors.is_empty() { out.push(make("schema_missing", fu, "No JSON-LD or microdata found")); }
    if !p.jsonld_errors.is_empty() { out.push(make("schema_invalid", fu, p.jsonld_errors.join("; "))); }
    if p.nofollow_internal > 0 { out.push(make("nofollow_internal", fu, format!("{} internal links with rel=nofollow", p.nofollow_internal))); }
    if p.depth > 4 && p.depth < SITEMAP_ONLY { out.push(make("deep_page", fu, format!("{} clicks from the start page", p.depth))); }
    if let Ok(pu) = Url::parse(fu) {
        let path = pu.path();
        let issues: Vec<&str> = [
            (path.len() > 115, "over 115 characters"), (path.chars().any(|c| c.is_ascii_uppercase()), "uppercase letters"),
            (path.contains('_'), "underscores"), (pu.query_pairs().count() > 3, "more than 3 parameters"),
        ].iter().filter(|x| x.0).map(|x| x.1).collect();
        if !issues.is_empty() { out.push(make("url_structure", fu, issues.join(", "))); }
    }
    out
}

pub fn security_checks(p: &PageRecord) -> Vec<Finding> {
    let mut out = Vec::new();
    if p.status != 200 { return out; }
    let fu = p.final_url.as_str();
    if fu.starts_with("https://") && !p.security_headers.iter().any(|h| h == "strict-transport-security") { out.push(make("missing_hsts", fu, "No Strict-Transport-Security header")); }
    let wanted = ["content-security-policy", "x-content-type-options", "referrer-policy"];
    let missing: Vec<&str> = wanted.iter().filter(|h| !p.security_headers.iter().any(|x| x == *h)).copied().collect();
    let frame_ok = p.security_headers.iter().any(|h| h == "x-frame-options" || h == "content-security-policy");
    let mut m: Vec<String> = missing.iter().map(|s| s.to_string()).collect();
    if !frame_ok { m.push("x-frame-options".into()); }
    if !m.is_empty() { out.push(make("missing_security_headers", fu, format!("Missing: {}", m.join(", ")))); }
    out
}

fn chain_str(p: &PageRecord) -> String {
    let mut s: Vec<String> = p.redirect_chain.iter().map(|h| format!("{} ({})", h.url, h.status)).collect();
    s.push(format!("{} ({})", p.final_url, p.status));
    s.join(" → ")
}

pub fn valid_hreflang(v: &str) -> bool {
    let v = v.to_lowercase();
    if v == "x-default" { return true; }
    let re = regex::Regex::new(r"^[a-z]{2,3}(-([a-z]{4}))?(-([a-z]{2}|\d{3}))?$").unwrap();
    re.is_match(&v)
}

/// Run every check over a finished crawl, store findings, return the HEO health score.
pub fn run_site(app: &App, crawl_id: i64, ctx: &SiteContext) -> Result<u8> {
    let mut pages = crawl::load_pages(app, crawl_id)?;
    let inl = crawl::inlink_counts(app, crawl_id)?;
    for p in pages.iter_mut() {
        p.inlinks = inl.get(&p.url).copied().unwrap_or(0).max(inl.get(&p.final_url).copied().unwrap_or(0));
    }
    let mut out: Vec<Finding> = Vec::new();
    for p in &pages { out.extend(page_checks(p)); }
    if let Some(home) = pages.iter().find(|p| p.depth == 0) { out.extend(security_checks(home)); }
    let origin = ctx.start.origin().ascii_serialization();
    if ctx.robots_status != 200 { out.push(make("robots_missing", &format!("{origin}/robots.txt"), format!("robots.txt returned {}", if ctx.robots_status == 0 { "no response".to_string() } else { format!("HTTP {}", ctx.robots_status) }))); }
    if ctx.sitemap_files.is_empty() { out.push(make("sitemap_missing", &format!("{origin}/sitemap.xml"), "No sitemap in robots.txt and /sitemap.xml is missing or not XML")); }

    let by_url: HashMap<&str, &PageRecord> = pages.iter().flat_map(|p| [(p.url.as_str(), p), (p.final_url.as_str(), p)]).collect();
    // broken internal links + links to redirects
    {
        let c = app.db.conn.lock();
        let mut st = c.prepare("SELECT to_url, COUNT(*), MIN(from_url) FROM links WHERE crawl_id=?1 AND internal=1 GROUP BY to_url")?;
        let rows: Vec<(String, i64, String)> = st.query_map([crawl_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.filter_map(|r| r.ok()).collect();
        drop(st); drop(c);
        for (to, n, from) in rows {
            if let Some(t) = pages.iter().find(|p| p.url == to) {
                if t.status >= 400 || (t.status == 0 && t.error.is_some()) {
                    out.push(make("broken_internal_link", &from, format!("Links to {to} (HTTP {}); {n} link(s) across the site", t.status)));
                } else if !t.redirect_chain.is_empty() {
                    out.push(make("internal_redirect_link", &from, format!("Links to {to}, which redirects to {}; {n} link(s)", t.final_url)));
                }
            }
        }
    }
    // duplicates
    let idx: Vec<&PageRecord> = pages.iter().filter(|p| p.indexable).collect();
    let mut titles: HashMap<String, Vec<&str>> = HashMap::new();
    let mut descs: HashMap<String, Vec<&str>> = HashMap::new();
    for p in &idx {
        if let Some(t) = p.title.as_deref().filter(|t| !t.trim().is_empty()) { titles.entry(t.trim().to_lowercase()).or_default().push(&p.final_url); }
        if let Some(d) = p.meta_description.as_deref().filter(|t| !t.trim().is_empty()) { descs.entry(d.trim().to_lowercase()).or_default().push(&p.final_url); }
    }
    for (t, urls) in titles.iter().filter(|(_, v)| v.len() > 1) {
        for u in urls { out.push(make("title_duplicate", u, format!("\"{t}\" is shared by {} pages: {}", urls.len(), list(urls)))); }
    }
    for (_, urls) in descs.iter().filter(|(_, v)| v.len() > 1) {
        for u in urls { out.push(make("meta_description_duplicate", u, format!("Same description on {} pages: {}", urls.len(), list(urls)))); }
    }
    // near-duplicates via simhash (hamming distance <= 3), O(n^2) capped at 3000 pages
    let cand: Vec<&&PageRecord> = idx.iter().filter(|p| p.simhash != 0 && p.word_count >= 50).take(3000).collect();
    let mut dup_reported = HashSet::new();
    for i in 0..cand.len() {
        for j in (i + 1)..cand.len() {
            let d = (cand[i].simhash ^ cand[j].simhash).count_ones();
            if d <= 3 && dup_reported.insert(cand[j].final_url.clone()) {
                out.push(make("duplicate_content", &cand[j].final_url, format!("{}% similar to {}", 100 - d * 100 / 64, cand[i].final_url)));
            }
        }
    }
    // canonical target broken
    for p in &pages {
        if let Some(c) = &p.canonical {
            if crawl::trim_slash(c) != crawl::trim_slash(&p.final_url) {
                if let Some(t) = by_url.get(c.as_str()) {
                    if t.status != 200 || !t.redirect_chain.is_empty() { out.push(make("canonical_broken", &p.final_url, format!("Canonical {c} returns HTTP {} {}", t.status, if t.redirect_chain.is_empty() { "" } else { "(redirects)" }))); }
                }
            }
        }
    }
    // hreflang reciprocity
    for p in pages.iter().filter(|p| !p.hreflang.is_empty()) {
        for h in &p.hreflang {
            if crawl::trim_slash(&h.url) == crawl::trim_slash(&p.final_url) { continue; }
            if let Some(t) = by_url.get(h.url.as_str()) {
                if t.status == 200 && !t.hreflang.iter().any(|b| crawl::trim_slash(&b.url) == crawl::trim_slash(&p.final_url)) {
                    out.push(make("hreflang_no_return", &p.final_url, format!("{} ({}) does not link back", h.url, h.lang)));
                }
            }
        }
    }
    // sitemap checks + orphans
    for p in pages.iter().filter(|p| p.in_sitemap) {
        if p.status != 200 || !p.redirect_chain.is_empty() { out.push(make("sitemap_non200", &p.url, format!("HTTP {}{}", p.status, if p.redirect_chain.is_empty() { String::new() } else { format!(" → {}", p.final_url) }))); }
        else if !p.indexable && (p.robots_meta.as_deref().unwrap_or("").contains("noindex") || p.x_robots.as_deref().unwrap_or("").contains("noindex")) { out.push(make("noindex_in_sitemap", &p.url, "Listed in the sitemap but noindex")); }
        if p.depth > 0 && p.inlinks == 0 && p.status == 200 && p.redirect_chain.is_empty() { out.push(make("orphan_page", &p.url, "In the sitemap, no internal links found to it")); }
    }
    // store
    let score = findings::score(&out, pages.iter().filter(|p| p.status == 200).count());
    {
        let c = app.db.conn.lock();
        let tx = c.unchecked_transaction()?;
        tx.execute("DELETE FROM findings WHERE crawl_id=?1", [crawl_id])?;
        for f in &out {
            tx.execute("INSERT INTO findings (crawl_id, code, severity, url, data) VALUES (?1,?2,?3,?4,?5)",
                rusqlite::params![crawl_id, f.code, f.severity, f.url, serde_json::to_string(f)?])?;
        }
        for p in &pages {
            tx.execute("UPDATE pages SET data=?1 WHERE id=?2", rusqlite::params![serde_json::to_string(p)?, p.id])?;
        }
        tx.commit()?;
    }
    Ok(score)
}

fn list(urls: &[&str]) -> String {
    let mut s: Vec<&str> = urls.iter().take(5).copied().collect();
    let more = urls.len().saturating_sub(5);
    let mut out = s.drain(..).collect::<Vec<_>>().join(", ");
    if more > 0 { out.push_str(&format!(" and {more} more")); }
    out
}

pub fn load_findings(app: &App, crawl_id: i64) -> Result<Vec<Finding>> {
    let c = app.db.conn.lock();
    let mut st = c.prepare("SELECT id, data FROM findings WHERE crawl_id=?1")?;
    let rows = st.query_map([crawl_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = Vec::new();
    for r in rows { let (id, d) = r?; if let Ok(mut f) = serde_json::from_str::<Finding>(&d) { f.id = id; out.push(f); } }
    out.sort_by(|a, b| findings::severity_rank(&a.severity).cmp(&findings::severity_rank(&b.severity)).then(a.code.cmp(&b.code)));
    Ok(out)
}
