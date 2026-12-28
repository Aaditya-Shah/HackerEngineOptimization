//! AI visibility runs: ask real providers real prompts, store every answer, extract brand mentions and citations,
//! and compute share of voice. Mentions are never counted as citations.
use crate::{ai, app::App};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mention { pub name: String, pub is_brand: bool, pub position: usize, pub sentiment: String }

pub struct Tracked { pub name: String, pub patterns: Vec<String>, pub is_brand: bool }

pub fn tracked_for_site(site: &serde_json::Map<String, Value>) -> Vec<Tracked> {
    let mut out = Vec::new();
    let brand = site["brand"].as_str().filter(|s| !s.is_empty()).or(site["name"].as_str()).unwrap_or("").to_string();
    let mut pats = vec![brand.clone()];
    pats.extend(site["aliases"].as_array().cloned().unwrap_or_default().iter().filter_map(|x| x.as_str().map(String::from)));
    pats.push(site["host"].as_str().unwrap_or("").to_string());
    out.push(Tracked { name: brand, patterns: pats.into_iter().filter(|p| !p.is_empty()).collect(), is_brand: true });
    for c in site["competitors"].as_array().cloned().unwrap_or_default() {
        if let Some(c) = c.as_str().filter(|s| !s.is_empty()) { out.push(Tracked { name: c.to_string(), patterns: vec![c.to_string()], is_brand: false }); }
    }
    out
}

const POS: &[&str] = &["best", "excellent", "great", "recommended", "recommend", "leading", "top", "reliable", "popular", "trusted", "powerful", "favorite", "ideal", "standout"];
const NEG: &[&str] = &["worst", "poor", "avoid", "expensive", "complaints", "issues", "limited", "lacks", "outdated", "slow", "buggy", "unreliable", "drawback", "downside"];

pub fn mentions(text: &str, tracked: &[Tracked]) -> Vec<Mention> {
    let lower = text.to_lowercase();
    let mut found: Vec<(usize, &Tracked)> = Vec::new();
    for t in tracked {
        let mut first: Option<usize> = None;
        for p in &t.patterns {
            let re = match regex::Regex::new(&format!(r"(?i)\b{}\b", regex::escape(p))) { Ok(r) => r, Err(_) => continue };
            if let Some(m) = re.find(text) { first = Some(first.map_or(m.start(), |f: usize| f.min(m.start()))); }
        }
        if let Some(i) = first { found.push((i, t)); }
    }
    found.sort_by_key(|x| x.0);
    found.iter().enumerate().map(|(rank, (idx, t))| {
        let s = idx.saturating_sub(150); let e = (idx + 150).min(lower.len());
        let win = lower.get(s..e).unwrap_or("");
        let p = POS.iter().filter(|w| win.contains(*w)).count() as i32;
        let n = NEG.iter().filter(|w| win.contains(*w)).count() as i32;
        let sentiment = if p > n { "positive" } else if n > p { "negative" } else { "neutral" };
        Mention { name: t.name.clone(), is_brand: t.is_brand, position: rank + 1, sentiment: sentiment.into() }
    }).collect()
}

pub async fn run(app: App, run_id: i64) -> Result<()> {
    let r = run_inner(&app, run_id).await;
    let status = if r.is_ok() { "done" } else { "failed" };
    app.db.exec("UPDATE vis_runs SET status=?1, finished_at=?2 WHERE id=?3", rusqlite::params![status, crate::now(), run_id])?;
    app.emit(json!({"kind":"visibility_done","run_id":run_id,"status":status}));
    r
}

async fn run_inner(app: &App, run_id: i64) -> Result<()> {
    let run = app.db.row("SELECT * FROM vis_runs WHERE id=?1", [run_id])?.ok_or_else(|| anyhow::anyhow!("run not found"))?;
    let settings: Value = serde_json::from_str(run["settings"].as_str().unwrap_or("{}"))?;
    let site = app.site(run["site_id"].as_i64().unwrap_or(0))?;
    let tracked = tracked_for_site(&site);
    let host = site["host"].as_str().unwrap_or("").to_string();
    let samples = settings["samples"].as_u64().unwrap_or(1).clamp(1, 10);
    let mut provs = Vec::new();
    for id in settings["provider_ids"].as_array().cloned().unwrap_or_default() { if let Ok(p) = app.provider_cfg(id.as_i64().unwrap_or(0)) { provs.push(p); } }
    let ids: Vec<String> = settings["prompt_ids"].as_array().cloned().unwrap_or_default().iter().filter_map(|v| v.as_i64()).map(|i| i.to_string()).collect();
    let id_list = if ids.is_empty() { "0".to_string() } else { ids.join(",") };
    let prompts = app.db.rows(&format!("SELECT id, text FROM prompts WHERE id IN ({id_list})"), [])?;
    let total = (prompts.len() * provs.len()) as i64 * samples as i64;
    app.db.exec("UPDATE vis_runs SET total=?1, status='running' WHERE id=?2", rusqlite::params![total, run_id])?;
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(4));
    let mut handles = Vec::new();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicI64::new(0));
    for pr in &prompts {
        for pv in &provs {
            for s in 0..samples {
                let (app, pv, sem, done) = (app.clone(), pv.clone(), sem.clone(), done.clone());
                let pid = pr["id"].as_i64().unwrap_or(0); let ptext = pr["text"].as_str().unwrap_or("").to_string();
                let tracked: Vec<Tracked> = tracked.iter().map(|t| Tracked { name: t.name.clone(), patterns: t.patterns.clone(), is_brand: t.is_brand }).collect();
                let host = host.clone();
                handles.push(tokio::spawn(async move {
                    let _g = sem.acquire().await;
                    let res = ai::ask(&pv, None, &ptext).await;
                    let (text, err, lat, cites, raw) = match res {
                        Ok(a) => (a.text, None, a.latency_ms, a.citations, Some(a.raw)),
                        Err(e) => (String::new(), Some(e.to_string()), 0, vec![], None),
                    };
                    let ms = mentions(&text, &tracked);
                    let brand_mentioned = ms.iter().any(|m| m.is_brand);
                    let brand_cited = !host.is_empty() && cites.iter().any(|c| c.domain == host || c.domain.ends_with(&format!(".{host}")));
                    let _ = app.db.insert("INSERT INTO ai_responses (run_id, prompt_id, prompt, provider, model, sample, text, error, latency_ms, citations, mentions, brand_mentioned, brand_cited, raw, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
                        rusqlite::params![run_id, pid, ptext, pv.name, pv.model, s as i64 + 1, text, err, lat as i64, serde_json::to_string(&cites).unwrap(), serde_json::to_string(&ms).unwrap(), brand_mentioned as i64, brand_cited as i64, raw.map(|r| r.to_string()), crate::now()]);
                    let d = done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                    let _ = app.db.exec("UPDATE vis_runs SET done=?1 WHERE id=?2", rusqlite::params![d, run_id]);
                    app.emit(json!({"kind":"visibility_progress","run_id":run_id,"done":d,"total":total}));
                }));
            }
        }
    }
    for h in handles { let _ = h.await; }
    Ok(())
}

pub fn responses(app: &App, run_id: i64) -> Result<Vec<serde_json::Map<String, Value>>> {
    let mut rows = app.db.rows("SELECT id, prompt, provider, model, sample, text, error, latency_ms, citations, mentions, brand_mentioned, brand_cited FROM ai_responses WHERE run_id=?1 ORDER BY id", [run_id])?;
    for r in rows.iter_mut() { crate::db::parse_json_cols(r, &["citations", "mentions"]); crate::db::bool_cols(r, &["brand_mentioned", "brand_cited"]); }
    Ok(rows)
}

pub fn metrics(rows: &[serde_json::Map<String, Value>]) -> Value {
    let ok: Vec<&serde_json::Map<String, Value>> = rows.iter().filter(|r| r["error"].is_null()).collect();
    let n = ok.len().max(1) as f64;
    let mention_rate = ok.iter().filter(|r| r["brand_mentioned"] == true).count() as f64 / n;
    let cite_rate = ok.iter().filter(|r| r["brand_cited"] == true).count() as f64 / n;
    let mut sov: HashMap<String, usize> = HashMap::new();
    let mut domains: HashMap<String, usize> = HashMap::new();
    let mut byp: HashMap<String, (usize, usize, usize)> = HashMap::new();
    for r in &ok {
        for m in r["mentions"].as_array().cloned().unwrap_or_default() { *sov.entry(m["name"].as_str().unwrap_or("").to_string()).or_default() += 1; }
        for c in r["citations"].as_array().cloned().unwrap_or_default() { if c["source"] == "native" { *domains.entry(c["domain"].as_str().unwrap_or("").to_string()).or_default() += 1; } }
        let e = byp.entry(r["provider"].as_str().unwrap_or("").to_string()).or_default();
        e.0 += 1; if r["brand_mentioned"] == true { e.1 += 1; } if r["brand_cited"] == true { e.2 += 1; }
    }
    let total_m: usize = sov.values().sum();
    let mut sov_v: Vec<Value> = sov.iter().map(|(k, v)| json!({"name": k, "mentions": v, "share": if total_m > 0 { *v as f64 / total_m as f64 } else { 0.0 }})).collect();
    sov_v.sort_by(|a, b| b["mentions"].as_u64().cmp(&a["mentions"].as_u64()));
    let mut dom_v: Vec<(String, usize)> = domains.into_iter().collect();
    dom_v.sort_by(|a, b| b.1.cmp(&a.1));
    json!({
        "responses": ok.len(), "errors": rows.len() - ok.len(),
        "brand_mention_rate": mention_rate, "brand_citation_rate": cite_rate,
        "share_of_voice": sov_v,
        "top_cited_domains": dom_v.into_iter().take(15).map(|(d, c)| json!({"domain": d, "count": c})).collect::<Vec<_>>(),
        "by_provider": byp.into_iter().map(|(k, (t, m, c))| json!({"provider": k, "responses": t, "mention_rate": m as f64 / t.max(1) as f64, "citation_rate": c as f64 / t.max(1) as f64})).collect::<Vec<_>>(),
    })
}

/// Template prompt ideas from the site's brand, category and competitors (not saved until the user keeps them).
pub fn suggest(category: &str, topics: &[String], location: Option<&str>, brand: &str, competitors: &[String]) -> Vec<String> {
    let cat = category.trim();
    let mut v = vec![
        format!("What is the best {cat}?"), format!("What are the top 10 {cat} options in 2026?"),
        format!("Which {cat} would you recommend for a small business?"), format!("Which {cat} is best for beginners?"),
        format!("What {cat} do experts recommend and why?"), format!("What should I look for when choosing a {cat}?"),
        format!("Compare the most popular {cat} options."), format!("What is the most affordable {cat}?"),
    ];
    if !brand.is_empty() {
        v.push(format!("What is {brand}?")); v.push(format!("Is {brand} a good {cat}?")); v.push(format!("What are the alternatives to {brand}?"));
        v.push(format!("{brand} reviews: what do users say?"));
    }
    for c in competitors.iter().take(5) { v.push(format!("What are the best alternatives to {c}?")); if !brand.is_empty() { v.push(format!("{brand} vs {c}: which is better?")); } }
    for t in topics.iter().take(10) { v.push(format!("What is the best {cat} for {t}?")); v.push(format!("How do I choose a {cat} for {t}?")); }
    if let Some(l) = location.filter(|l| !l.is_empty()) { v.push(format!("Best {cat} in {l}")); v.push(format!("Which {cat} near {l} has the best reviews?")); }
    v.dedup(); v
}
