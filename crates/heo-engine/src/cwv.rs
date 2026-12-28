//! Core Web Vitals: PageSpeed Insights (CrUX field data + Lighthouse lab) or the local Lighthouse CLI.
use crate::app::{bad, App};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};

const FIELD: &[(&str, &str, f64, f64, &str)] = &[
    // (PSI key, short name, good <=, poor >, unit)
    ("LARGEST_CONTENTFUL_PAINT_MS", "LCP", 2500.0, 4000.0, "ms"),
    ("INTERACTION_TO_NEXT_PAINT", "INP", 200.0, 500.0, "ms"),
    ("CUMULATIVE_LAYOUT_SHIFT_SCORE", "CLS", 0.1, 0.25, ""),
    ("FIRST_CONTENTFUL_PAINT_MS", "FCP", 1800.0, 3000.0, "ms"),
    ("EXPERIMENTAL_TIME_TO_FIRST_BYTE", "TTFB", 800.0, 1800.0, "ms"),
];

fn rate(v: f64, good: f64, poor: f64) -> &'static str { if v <= good { "good" } else if v > poor { "poor" } else { "needs-improvement" } }

/// Turn a Lighthouse result (from PSI or the CLI) + optional CrUX block into HEO's CWV shape.
pub fn summarize(url: &str, strategy: &str, source: &str, lhr: &Value, crux: Option<&Value>, origin_crux: Option<&Value>) -> Value {
    let field = |c: Option<&Value>| -> Value {
        let Some(c) = c else { return Value::Null };
        let m = &c["metrics"];
        if !m.is_object() { return Value::Null; }
        let mut out = serde_json::Map::new();
        for (k, short, good, poor, unit) in FIELD {
            if let Some(p) = m[*k]["percentile"].as_f64() {
                let v = if *short == "CLS" { p / 100.0 } else { p };
                out.insert(short.to_string(), json!({"p75": v, "unit": unit, "rating": rate(v, *good, *poor), "distributions": m[*k]["distributions"]}));
            }
        }
        json!({"metrics": out, "overall": c["overall_category"]})
    };
    let cat = |k: &str| lhr["categories"][k]["score"].as_f64().map(|s| (s * 100.0).round());
    let audit = |k: &str| lhr["audits"][k]["numericValue"].as_f64();
    let mut opps: Vec<Value> = lhr["audits"].as_object().map(|a| a.values().filter(|x| x["details"]["type"] == "opportunity" && x["details"]["overallSavingsMs"].as_f64().unwrap_or(0.0) > 0.0)
        .map(|x| json!({"id": x["id"], "title": x["title"], "description": x["description"], "savings_ms": x["details"]["overallSavingsMs"], "savings_bytes": x["details"]["overallSavingsBytes"], "display": x["displayValue"]})).collect()).unwrap_or_default();
    opps.sort_by(|a, b| b["savings_ms"].as_f64().partial_cmp(&a["savings_ms"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
    let diags: Vec<Value> = ["largest-contentful-paint-element", "layout-shifts", "long-tasks", "render-blocking-resources", "unused-javascript", "total-byte-weight", "dom-size", "third-party-summary"]
        .iter().filter_map(|k| { let a = &lhr["audits"][*k]; if a.is_object() && a["score"].as_f64().map(|s| s < 0.9).unwrap_or(false) { Some(json!({"id": k, "title": a["title"], "display": a["displayValue"]})) } else { None } }).collect();
    json!({
        "url": url, "strategy": strategy, "source": source,
        "fetched_at": crate::now(),
        "field": field(crux), "origin_field": field(origin_crux),
        "field_note": if crux.map(|c| c["metrics"].is_object()).unwrap_or(false) { "Real-user data from the Chrome UX Report (last 28 days, 75th percentile)." } else { "No real-user (CrUX) data for this URL; the page may not have enough Chrome traffic. Lab data below is a simulation." },
        "lab": {"performance": cat("performance"), "seo": cat("seo"), "accessibility": cat("accessibility"), "best_practices": cat("best-practices"),
                "lcp_ms": audit("largest-contentful-paint"), "cls": audit("cumulative-layout-shift"), "tbt_ms": audit("total-blocking-time"), "fcp_ms": audit("first-contentful-paint"), "si_ms": audit("speed-index"), "ttfb_ms": audit("server-response-time")},
        "opportunities": opps.into_iter().take(12).collect::<Vec<_>>(),
        "diagnostics": diags,
        "lighthouse_version": lhr["lighthouseVersion"],
    })
}

pub async fn pagespeed(app: &App, url: &str, strategy: &str) -> Result<Value> {
    let key = app.integration("pagespeed")?.and_then(|v| v["api_key"].as_str().map(String::from)).filter(|k| !k.is_empty());
    let mut q: Vec<(&str, String)> = vec![("url", url.to_string()), ("strategy", strategy.to_string())];
    for c in ["performance", "seo", "accessibility", "best-practices"] { q.push(("category", c.to_string())); }
    if let Some(k) = key { q.push(("key", k)); }
    let r = crate::net::api_client(120).get("https://www.googleapis.com/pagespeedonline/v5/runPagespeed").query(&q).send().await?;
    let status = r.status();
    let v: Value = r.json().await?;
    if !status.is_success() { return Err(anyhow!("PageSpeed Insights: {}", v["error"]["message"].as_str().unwrap_or("request failed"))); }
    Ok(summarize(url, strategy, "pagespeed", &v["lighthouseResult"], Some(&v["loadingExperience"]), Some(&v["originLoadingExperience"])))
}

impl App {
    /// source: "auto" (PSI, then local Lighthouse), "pagespeed" or "lighthouse".
    pub async fn core_web_vitals(&self, b: &Value) -> Result<Value> {
        let url = crate::net::normalize_url(b["url"].as_str().ok_or_else(|| bad("url is required"))?).map_err(|e| bad(e.to_string()))?.to_string();
        let strategy = match b["strategy"].as_str().unwrap_or("mobile") { "desktop" => "desktop", _ => "mobile" };
        let source = b["source"].as_str().unwrap_or("auto");
        let res = match source {
            "lighthouse" => crate::render::lighthouse(&url, strategy).await.map(|l| summarize(&url, strategy, "lighthouse", &l, None, None)),
            "pagespeed" => pagespeed(self, &url, strategy).await,
            _ => match pagespeed(self, &url, strategy).await {
                Ok(v) => Ok(v),
                Err(e) => match crate::render::lighthouse(&url, strategy).await {
                    Ok(l) => Ok(summarize(&url, strategy, "lighthouse", &l, None, None)),
                    Err(e2) => Err(anyhow!("{e}; local Lighthouse also unavailable: {e2}")),
                },
            },
        }.map_err(|e| bad(e.to_string()))?;
        let site_id = match b["site_id"].as_i64() { Some(s) => Some(s), None => self.find_site_by_url(&url).ok().flatten() };
        self.db.insert("INSERT INTO cwv_results (site_id, url, strategy, source, data, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            rusqlite::params![site_id, url, strategy, res["source"].as_str().unwrap_or(""), res.to_string(), crate::now()])?;
        Ok(res)
    }
    pub fn cwv_history(&self, site_id: Option<i64>, url: Option<&str>) -> Result<Vec<Value>> {
        let rows = match (site_id, url) {
            (_, Some(u)) => self.db.rows("SELECT id, data FROM cwv_results WHERE url=?1 ORDER BY id DESC LIMIT 100", [u])?,
            (Some(s), None) => self.db.rows("SELECT id, data FROM cwv_results WHERE site_id=?1 ORDER BY id DESC LIMIT 100", [s])?,
            _ => self.db.rows("SELECT id, data FROM cwv_results ORDER BY id DESC LIMIT 100", [])?,
        };
        Ok(rows.into_iter().filter_map(|r| { let mut v: Value = serde_json::from_str(r["data"].as_str()?).ok()?; v["id"] = r["id"].clone(); Some(v) }).collect())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_psi_shape() {
        let lhr = serde_json::json!({"categories": {"performance": {"score": 0.72}, "seo": {"score": 1.0}}, "audits": {
            "largest-contentful-paint": {"numericValue": 3100.0}, "cumulative-layout-shift": {"numericValue": 0.02},
            "render-blocking-resources": {"id": "render-blocking-resources", "title": "Eliminate render-blocking resources", "score": 0.3, "details": {"type": "opportunity", "overallSavingsMs": 540.0}}}});
        let crux = serde_json::json!({"metrics": {"LARGEST_CONTENTFUL_PAINT_MS": {"percentile": 2900}, "CUMULATIVE_LAYOUT_SHIFT_SCORE": {"percentile": 5}, "INTERACTION_TO_NEXT_PAINT": {"percentile": 650}}, "overall_category": "SLOW"});
        let v = super::summarize("https://x.test/", "mobile", "pagespeed", &lhr, Some(&crux), None);
        assert_eq!(v["field"]["metrics"]["LCP"]["rating"], "needs-improvement");
        assert_eq!(v["field"]["metrics"]["CLS"]["p75"], 0.05);
        assert_eq!(v["field"]["metrics"]["INP"]["rating"], "poor");
        assert_eq!(v["lab"]["performance"], 72.0);
        assert_eq!(v["opportunities"][0]["savings_ms"], 540.0);
    }
}
