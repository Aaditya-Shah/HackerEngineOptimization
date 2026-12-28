//! HTML extraction: everything the audits need from one parse.
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Link { pub url: String, pub text: String, pub nofollow: bool, pub internal: bool }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Img { pub src: String, pub alt: Option<String> }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Heading { pub level: u8, pub text: String }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PageData {
    pub title: Option<String>,
    pub meta_description: Option<String>,
    pub canonical: Option<String>,
    pub robots_meta: Option<String>,
    pub viewport: bool,
    pub lang: Option<String>,
    pub headings: Vec<Heading>,
    pub links: Vec<Link>,
    pub images: Vec<Img>,
    pub hreflang: Vec<(String, String)>,
    pub og: std::collections::BTreeMap<String, String>,
    pub twitter: std::collections::BTreeMap<String, String>,
    pub jsonld: Vec<serde_json::Value>,
    pub jsonld_errors: Vec<String>,
    pub microdata_types: Vec<String>,
    pub text: String,
    pub word_count: usize,
    pub script_count: usize,
    pub http_resources: usize,
    pub lists: usize,
    pub tables: usize,
    pub md_alternate: Option<String>,
    pub author_meta: Option<String>,
    pub time_tags: usize,
    /// Paragraph text following each heading (for AEO answer extraction).
    pub sections: Vec<(Heading, String)>,
}

fn sel(s: &str) -> Selector { Selector::parse(s).expect("selector") }

fn clean(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }

pub fn parse(html: &str, base: &Url) -> PageData {
    let doc = Html::parse_document(html);
    let mut p = PageData::default();
    let host = base.host_str().map(crate::net::registrable_host).unwrap_or_default();

    p.title = doc.select(&sel("title")).next().map(|e| clean(&e.text().collect::<String>()));
    for m in doc.select(&sel("meta")) {
        let v = m.value();
        let name = v.attr("name").or(v.attr("property")).unwrap_or("").to_lowercase();
        let content = v.attr("content").unwrap_or("").trim().to_string();
        match name.as_str() {
            "description" => p.meta_description = Some(content),
            "robots" | "googlebot" => { p.robots_meta = Some(match p.robots_meta.take() { Some(x) => format!("{x}, {content}"), None => content }) }
            "viewport" => p.viewport = true,
            "author" => p.author_meta = Some(content),
            n if n.starts_with("og:") => { p.og.insert(n[3..].to_string(), content); }
            n if n.starts_with("twitter:") => { p.twitter.insert(n[8..].to_string(), content); }
            _ => {}
        }
    }
    p.lang = doc.select(&sel("html")).next().and_then(|h| h.value().attr("lang")).map(|s| s.to_string());
    for l in doc.select(&sel("link[rel]")) {
        let v = l.value();
        let rel = v.attr("rel").unwrap_or("").to_lowercase();
        let href = v.attr("href").and_then(|h| base.join(h).ok()).map(|u| u.to_string());
        if rel.split_whitespace().any(|r| r == "canonical") { p.canonical = href.clone(); }
        if rel.contains("alternate") {
            if let (Some(hl), Some(h)) = (v.attr("hreflang"), href.clone()) { p.hreflang.push((hl.to_string(), h)); }
            if v.attr("type").map(|t| t.contains("markdown")).unwrap_or(false) { p.md_alternate = href.clone(); }
        }
    }
    let hsel = sel("h1, h2, h3, h4, h5, h6");
    for h in doc.select(&hsel) {
        let level = h.value().name()[1..].parse().unwrap_or(2);
        p.headings.push(Heading { level, text: clean(&h.text().collect::<String>()) });
    }
    // sections: text of p/li siblings after each heading until the next heading
    for h in doc.select(&hsel) {
        let level = h.value().name()[1..].parse().unwrap_or(2);
        let mut buf = String::new();
        let mut node = h.next_sibling();
        let mut steps = 0;
        while let Some(n) = node {
            steps += 1; if steps > 40 { break; }
            if let Some(e) = ElementRef::wrap(n) {
                let nm = e.value().name();
                if nm.len() == 2 && nm.starts_with('h') && nm.as_bytes()[1].is_ascii_digit() { break; }
                if matches!(nm, "p" | "ul" | "ol" | "div" | "dl" | "table" | "section") {
                    let t = clean(&e.text().collect::<String>());
                    if !t.is_empty() { if !buf.is_empty() { buf.push('\n'); } buf.push_str(&t); }
                    if buf.len() > 3000 { break; }
                }
            }
            node = n.next_sibling();
        }
        p.sections.push((Heading { level, text: clean(&h.text().collect::<String>()) }, buf));
    }
    for a in doc.select(&sel("a[href]")) {
        let v = a.value();
        let href = v.attr("href").unwrap_or("").trim();
        if href.starts_with('#') || href.starts_with("javascript:") || href.starts_with("mailto:") || href.starts_with("tel:") { continue; }
        if let Ok(mut u) = base.join(href) {
            if !matches!(u.scheme(), "http" | "https") { continue; }
            u.set_fragment(None);
            let internal = u.host_str().map(crate::net::registrable_host).unwrap_or_default() == host;
            let rel = v.attr("rel").unwrap_or("").to_lowercase();
            p.links.push(Link { url: u.to_string(), text: clean(&a.text().collect::<String>()), nofollow: rel.contains("nofollow"), internal });
        }
    }
    for i in doc.select(&sel("img")) {
        let v = i.value();
        let src = v.attr("src").or(v.attr("data-src")).and_then(|s| base.join(s).ok()).map(|u| u.to_string()).unwrap_or_default();
        p.images.push(Img { src, alt: v.attr("alt").map(|s| s.to_string()) });
    }
    for s in doc.select(&sel("script[type='application/ld+json']")) {
        let raw: String = s.text().collect();
        match serde_json::from_str::<serde_json::Value>(raw.trim()) {
            Ok(v) => p.jsonld.push(v),
            Err(e) => p.jsonld_errors.push(format!("JSON-LD parse error: {e}")),
        }
    }
    for m in doc.select(&sel("[itemtype]")) {
        if let Some(t) = m.value().attr("itemtype") { p.microdata_types.push(t.rsplit('/').next().unwrap_or(t).to_string()); }
    }
    p.script_count = doc.select(&sel("script[src], script")).count();
    if base.scheme() == "https" {
        for e in doc.select(&sel("img[src], script[src], link[rel=stylesheet][href], iframe[src]")) {
            let v = e.value();
            if v.attr("src").or(v.attr("href")).map(|s| s.starts_with("http://")).unwrap_or(false) { p.http_resources += 1; }
        }
    }
    p.lists = doc.select(&sel("ul, ol")).count();
    p.tables = doc.select(&sel("table")).count();
    p.time_tags = doc.select(&sel("time")).count();
    p.text = visible_text(&doc);
    p.word_count = p.text.split_whitespace().count();
    p
}

fn visible_text(doc: &Html) -> String {
    let body = match doc.select(&sel("body")).next() { Some(b) => b, None => return String::new() };
    let mut out = String::new();
    walk_text(body, &mut out);
    clean(&out)
}

fn walk_text(e: ElementRef, out: &mut String) {
    for c in e.children() {
        if let Some(t) = c.value().as_text() { out.push_str(t); out.push(' '); }
        else if let Some(ce) = ElementRef::wrap(c) {
            if matches!(ce.value().name(), "script" | "style" | "noscript" | "svg" | "template" | "nav" | "footer") { continue; }
            walk_text(ce, out);
        }
    }
}

/// Convert the main content of an HTML page to Markdown (for llms-full.txt and Markdown exports).
pub fn to_markdown(html: &str, base: &Url) -> String {
    let doc = Html::parse_document(html);
    let root = doc.select(&sel("main")).next()
        .or_else(|| doc.select(&sel("article")).next())
        .or_else(|| doc.select(&sel("body")).next());
    let mut out = String::new();
    if let Some(r) = root { md_walk(r, base, &mut out); }
    let re = regex::Regex::new(r"\n{3,}").unwrap();
    re.replace_all(out.trim(), "\n\n").to_string()
}

fn md_walk(e: ElementRef, base: &Url, out: &mut String) {
    for c in e.children() {
        if let Some(t) = c.value().as_text() {
            let s = t.split_whitespace().collect::<Vec<_>>().join(" ");
            if !s.is_empty() { if !out.ends_with(['\n', ' ', '(', '[']) && !out.is_empty() { out.push(' '); } out.push_str(&s); }
            continue;
        }
        let Some(ce) = ElementRef::wrap(c) else { continue };
        let name = ce.value().name();
        match name {
            "script" | "style" | "noscript" | "svg" | "template" | "nav" | "footer" | "header" | "form" | "button" => {}
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let lvl = name[1..].parse::<usize>().unwrap_or(2);
                out.push_str("\n\n"); out.push_str(&"#".repeat(lvl)); out.push(' ');
                out.push_str(&clean(&ce.text().collect::<String>())); out.push_str("\n\n");
            }
            "p" | "div" | "section" | "article" | "blockquote" => { out.push_str("\n\n"); md_walk(ce, base, out); out.push_str("\n\n"); }
            "br" => out.push('\n'),
            "li" => { out.push_str("\n- "); md_walk(ce, base, out); }
            "ul" | "ol" => { out.push('\n'); md_walk(ce, base, out); out.push('\n'); }
            "pre" => { out.push_str("\n\n```\n"); out.push_str(&ce.text().collect::<String>()); out.push_str("\n```\n\n"); }
            "code" => { out.push('`'); out.push_str(&ce.text().collect::<String>()); out.push('`'); }
            "strong" | "b" => { out.push_str(" **"); out.push_str(&clean(&ce.text().collect::<String>())); out.push_str("**"); }
            "em" | "i" => { out.push_str(" *"); out.push_str(&clean(&ce.text().collect::<String>())); out.push('*'); }
            "a" => {
                let t = clean(&ce.text().collect::<String>());
                match ce.value().attr("href").and_then(|h| base.join(h).ok()) {
                    Some(u) if !t.is_empty() => { out.push_str(&format!(" [{t}]({u})")); }
                    _ => { out.push(' '); out.push_str(&t); }
                }
            }
            "img" => { if let Some(alt) = ce.value().attr("alt") { if !alt.is_empty() { out.push_str(&format!(" ![{alt}]")); } } }
            "tr" => { out.push_str("\n| "); for cell in ce.children().filter_map(ElementRef::wrap) { out.push_str(&clean(&cell.text().collect::<String>())); out.push_str(" | "); } }
            "table" | "tbody" | "thead" => { out.push('\n'); md_walk(ce, base, out); out.push('\n'); }
            _ => md_walk(ce, base, out),
        }
    }
}

/// 64-bit SimHash over word 3-shingles, for near-duplicate detection.
pub fn simhash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let words: Vec<String> = text.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.len() < 3 { return 0; }
    let mut v = [0i32; 64];
    for w in words.windows(3) {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        w.hash(&mut h);
        let x = h.finish();
        for (i, slot) in v.iter_mut().enumerate() { if (x >> i) & 1 == 1 { *slot += 1 } else { *slot -= 1 } }
    }
    let mut out = 0u64;
    for (i, slot) in v.iter().enumerate() { if *slot > 0 { out |= 1 << i; } }
    out
}

/// Flesch reading ease (English approximation).
pub fn flesch(text: &str) -> f64 {
    let sentences = text.split(['.', '!', '?']).filter(|s| s.split_whitespace().count() > 0).count().max(1) as f64;
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() { return 0.0; }
    let syl: usize = words.iter().map(|w| syllables(w)).sum();
    let wc = words.len() as f64;
    206.835 - 1.015 * (wc / sentences) - 84.6 * (syl as f64 / wc)
}

fn syllables(w: &str) -> usize {
    let w: String = w.to_lowercase().chars().filter(|c| c.is_alphabetic()).collect();
    if w.is_empty() { return 0; }
    let mut count = 0; let mut prev = false;
    for c in w.chars() { let v = "aeiouy".contains(c); if v && !prev { count += 1; } prev = v; }
    if w.ends_with('e') && count > 1 { count -= 1; }
    count.max(1)
}

/// Collect @type values from JSON-LD (handles @graph and arrays).
pub fn jsonld_types(values: &[serde_json::Value]) -> Vec<String> {
    let mut out = Vec::new();
    for v in values { collect_types(v, &mut out); }
    out.sort(); out.dedup(); out
}

pub fn jsonld_items(values: &[serde_json::Value]) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    fn go(v: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
        match v {
            serde_json::Value::Array(a) => a.iter().for_each(|x| go(x, out)),
            serde_json::Value::Object(o) => {
                if let Some(g) = o.get("@graph") { go(g, out); }
                if o.contains_key("@type") { out.push(v.clone()); }
            }
            _ => {}
        }
    }
    for v in values { go(v, &mut out); }
    out
}

fn collect_types(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Array(a) => a.iter().for_each(|x| collect_types(x, out)),
        serde_json::Value::Object(o) => {
            match o.get("@type") {
                Some(serde_json::Value::String(s)) => out.push(s.clone()),
                Some(serde_json::Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).for_each(|s| out.push(s.to_string())),
                _ => {}
            }
            for (k, val) in o { if k != "@type" { collect_types(val, out); } }
        }
        _ => {}
    }
}
