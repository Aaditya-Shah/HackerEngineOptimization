//! Reports: self-contained HTML, Markdown, JSON and CSV.
use crate::{crawl::PageRecord, findings::{self, Finding}};
use anyhow::Result;
use serde_json::{json, Map, Value};

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn csv_cell(s: &str) -> String { if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() } }

pub fn crawl_report(site: &Map<String, Value>, crawl: &Value, pages: &[PageRecord], f: &[Finding], format: &str) -> Result<(String, String, Vec<u8>)> {
    let host = site["host"].as_str().unwrap_or("site");
    let id = crawl["id"].as_i64().unwrap_or(0);
    let mut counts = std::collections::BTreeMap::new();
    for x in f { *counts.entry(findings::severity_rank(&x.severity)).or_insert(0usize) += 1; }
    let sev_names = ["critical", "high", "medium", "low", "info"];
    let score = crawl["score"].as_i64().map(|s| s.to_string()).unwrap_or_else(|| "—".into());
    match format {
        "json" => {
            let v = json!({"site": site, "crawl": crawl, "pages": pages.iter().map(crate::app::public_page).collect::<Vec<_>>(), "findings": f, "generator": format!("HEO {}", crate::VERSION)});
            Ok(("application/json".into(), format!("heo-{host}-crawl{id}.json"), serde_json::to_vec_pretty(&v)?))
        }
        "csv" => {
            let mut s = String::from("severity,code,category,url,title,evidence,fix\n");
            for x in f { s.push_str(&[x.severity.as_str(), &x.code, &x.category, &x.url, &x.title, &x.evidence, &x.fix].iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",")); s.push('\n'); }
            Ok(("text/csv".into(), format!("heo-{host}-crawl{id}-findings.csv"), s.into_bytes()))
        }
        "md" | "markdown" => {
            let mut s = format!("# HEO audit: {host}\n\nCrawl #{id} · {} pages · HEO health score **{score}/100** (HEO's own score, not a Google metric)\n\n", pages.len());
            s.push_str("| Severity | Count |\n|---|---|\n");
            for (i, n) in sev_names.iter().enumerate() { s.push_str(&format!("| {n} | {} |\n", counts.get(&(i as u8)).unwrap_or(&0))); }
            let mut by_code: Vec<(&str, Vec<&Finding>)> = Vec::new();
            for x in f { match by_code.iter_mut().find(|(c, _)| *c == x.code) { Some(e) => e.1.push(x), None => by_code.push((&x.code, vec![x])) } }
            for (_, items) in by_code {
                let d = items[0];
                s.push_str(&format!("\n## [{}] {} ({})\n\n{}\n\n**Why it matters:** {}\n\n**Fix:** {}\n\n", d.severity, d.title, items.len(), d.explanation, d.why, d.fix));
                if !d.example.is_empty() { s.push_str(&format!("```\n{}\n```\n\n", d.example)); }
                s.push_str(&format!("**Verify:** {}\n\n", d.verify));
                for it in items.iter().take(50) { s.push_str(&format!("- {} — {}\n", it.url, it.evidence)); }
                if items.len() > 50 { s.push_str(&format!("- …and {} more\n", items.len() - 50)); }
            }
            Ok(("text/markdown".into(), format!("heo-{host}-crawl{id}.md"), s.into_bytes()))
        }
        _ => {
            let mut rows = String::new();
            let mut by_code: Vec<(&str, Vec<&Finding>)> = Vec::new();
            for x in f { match by_code.iter_mut().find(|(c, _)| *c == x.code) { Some(e) => e.1.push(x), None => by_code.push((&x.code, vec![x])) } }
            for (_, items) in &by_code {
                let d = items[0];
                let urls: String = items.iter().take(100).map(|i| format!("<li><a href=\"{0}\">{0}</a> <span class=ev>{1}</span></li>", esc(&i.url), esc(&i.evidence))).collect();
                rows.push_str(&format!("<details class=\"f {sev}\"><summary><span class=badge>{sev}</span> {title} <b>{n}</b></summary><p>{ex}</p><p><b>Why it matters.</b> {why}</p><p><b>Fix.</b> {fix}</p>{example}<p><b>Verify.</b> {ver}</p><ul>{urls}</ul></details>",
                    sev = esc(&d.severity), title = esc(&d.title), n = items.len(), ex = esc(&d.explanation), why = esc(&d.why), fix = esc(&d.fix),
                    example = if d.example.is_empty() { String::new() } else { format!("<pre>{}</pre>", esc(&d.example)) }, ver = esc(&d.verify)));
            }
            let cards: String = sev_names.iter().enumerate().map(|(i, n)| format!("<div class=\"card {n}\"><div class=num>{}</div><div>{n}</div></div>", counts.get(&(i as u8)).unwrap_or(&0))).collect();
            let html = format!(r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>HEO audit · {host}</title>
<style>:root{{color-scheme:light dark;--bg:#f5f5f7;--fg:#1d1d1f;--card:#fff;--mut:#6e6e73}}@media(prefers-color-scheme:dark){{:root{{--bg:#111114;--fg:#f5f5f7;--card:#1c1c20;--mut:#a1a1a6}}}}
body{{margin:0;font:15px/1.55 -apple-system,"SF Pro Text","Segoe UI Variable","Segoe UI",system-ui,sans-serif;background:var(--bg);color:var(--fg)}}main{{max-width:1000px;margin:auto;padding:40px 24px}}
h1{{font-size:32px;margin:0 0 4px}}.mut{{color:var(--mut)}}.grid{{display:grid;grid-template-columns:repeat(6,1fr);gap:12px;margin:24px 0}}.card{{background:var(--card);border-radius:14px;padding:16px;box-shadow:0 1px 3px #0001}}
.num{{font-size:28px;font-weight:700}}.score .num{{color:#5b5bf7}}details{{background:var(--card);border-radius:12px;margin:10px 0;padding:12px 16px;box-shadow:0 1px 3px #0001}}summary{{cursor:pointer;font-weight:600}}
.badge{{font-size:11px;text-transform:uppercase;padding:2px 8px;border-radius:99px;margin-right:8px;background:#8884;}}.critical .badge{{background:#ff3b30;color:#fff}}.high .badge{{background:#ff9500;color:#fff}}.medium .badge{{background:#ffcc00;color:#000}}.low .badge{{background:#34c759;color:#fff}}
pre{{background:#8882;padding:10px;border-radius:8px;overflow:auto}}li{{word-break:break-all}}.ev{{color:var(--mut);font-size:13px}}footer{{margin-top:40px;color:var(--mut);font-size:13px}}</style></head>
<body><main><h1>SEO audit · {host}</h1><div class=mut>Crawl #{id} · {pages} pages · started {started}</div>
<div class=grid><div class="card score"><div class=num>{score}</div><div>HEO health score</div></div>{cards}</div>
<p class=mut>The health score is HEO's own weighted summary of the findings below. It is not a Google metric and does not predict rankings.</p>{rows}
<footer>Generated by HEO {ver} · HackerEngineOptimization by {author}</footer></main></body></html>"#,
                pages = pages.len(), started = esc(crawl["started_at"].as_str().unwrap_or("")), ver = crate::VERSION, author = crate::AUTHOR);
            Ok(("text/html; charset=utf-8".into(), format!("heo-{host}-crawl{id}.html"), html.into_bytes()))
        }
    }
}
