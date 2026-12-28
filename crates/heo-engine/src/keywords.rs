//! Keyword tools that work without paid data: intent, question detection, clustering, cannibalization.
//! Search volume and difficulty stay empty unless a data provider supplies them.
use std::collections::{HashMap, HashSet};

pub fn intent(k: &str) -> &'static str {
    let t = format!(" {} ", k.to_lowercase());
    let has = |ws: &[&str]| ws.iter().any(|w| t.contains(&format!(" {w} ")));
    if has(&["near me", "near", "nearby", "open now", "in my area"]) { return "local"; }
    if has(&["buy", "price", "pricing", "cheap", "discount", "coupon", "order", "deal", "subscribe", "download", "hire", "quote", "cost"]) { return "transactional"; }
    if has(&["best", "top", "vs", "versus", "review", "reviews", "alternative", "alternatives", "compare", "comparison"]) { return "commercial"; }
    if has(&["login", "log in", "sign in", "website", "official", "app"]) { return "navigational"; }
    "informational"
}

pub fn is_question(k: &str) -> bool { crate::aeo::is_question(k) }

const STOP: &[&str] = &["a", "an", "the", "for", "to", "of", "in", "on", "and", "or", "with", "is", "are", "how", "what", "why", "best", "vs", "my", "your", "do", "does", "i", "can"];

pub fn tokens(k: &str) -> HashSet<String> {
    k.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !STOP.contains(w)).map(stem).collect()
}

fn stem(w: &str) -> String {
    for suf in ["ing", "ers", "er", "es", "s", "ed"] {
        if w.len() > suf.len() + 3 && w.ends_with(suf) { return w[..w.len() - suf.len()].to_string(); }
    }
    w.to_string()
}

/// Greedy clustering on shared stemmed tokens (Jaccard >= 0.5 against the cluster seed).
pub fn cluster(words: &[String]) -> Vec<(String, Vec<String>)> {
    let mut clusters: Vec<(HashSet<String>, Vec<String>)> = Vec::new();
    let mut sorted: Vec<&String> = words.iter().collect();
    sorted.sort_by_key(|k| k.split_whitespace().count());
    for k in sorted {
        let t = tokens(k);
        let best = clusters.iter_mut().map(|c| { let i = c.0.intersection(&t).count() as f64; let u = c.0.union(&t).count().max(1) as f64; (i / u, c) })
            .filter(|(j, _)| *j >= 0.5).max_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        match best { Some((_, c)) => c.1.push(k.clone()), None => clusters.push((t, vec![k.clone()])) }
    }
    clusters.into_iter().map(|(_, ks)| (ks[0].clone(), ks)).collect()
}

/// Keywords whose tokens all appear in the title or H1 of more than one indexable page.
pub fn cannibalization(keywords: &[String], pages: &[crate::crawl::PageRecord]) -> Vec<(String, Vec<String>)> {
    let page_tokens: Vec<(String, HashSet<String>)> = pages.iter().filter(|p| p.indexable).map(|p| {
        let mut s = p.title.clone().unwrap_or_default(); s.push(' '); s.push_str(&p.h1.join(" "));
        (p.final_url.clone(), tokens(&s))
    }).collect();
    let mut out = Vec::new();
    for k in keywords {
        let t = tokens(k);
        if t.is_empty() { continue; }
        let hits: Vec<String> = page_tokens.iter().filter(|(_, pt)| t.is_subset(pt)).map(|(u, _)| u.clone()).collect();
        if hits.len() > 1 { out.push((k.clone(), hits)); }
    }
    out
}

pub fn parse_csv(csv: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut group_col: Option<usize> = None;
    let mut kw_col = 0usize;
    for (i, line) in csv.lines().enumerate() {
        let cols: Vec<String> = line.split([',', ';', '\t']).map(|c| c.trim().trim_matches('"').to_string()).collect();
        if i == 0 {
            let lower: Vec<String> = cols.iter().map(|c| c.to_lowercase()).collect();
            if lower.iter().any(|c| c == "keyword" || c == "keywords" || c == "query") {
                kw_col = lower.iter().position(|c| c == "keyword" || c == "keywords" || c == "query").unwrap_or(0);
                group_col = lower.iter().position(|c| c == "group" || c == "cluster" || c == "category");
                continue;
            }
        }
        if let Some(k) = cols.get(kw_col).filter(|k| !k.is_empty()) {
            out.push((k.clone(), group_col.and_then(|g| cols.get(g).cloned()).unwrap_or_default()));
        }
    }
    let _ = HashMap::<u8, u8>::new();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basics() {
        assert_eq!(intent("best crm for startups"), "commercial");
        assert_eq!(intent("buy running shoes"), "transactional");
        assert_eq!(intent("plumber near me"), "local");
        let c = cluster(&["seo audit tool".into(), "seo audit tools".into(), "rust crawler".into()]);
        assert_eq!(c.len(), 2);
    }
}
