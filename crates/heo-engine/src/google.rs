//! Google Search Console, GA4 and Bing Webmaster Tools. OAuth 2.0 for installed apps (loopback + PKCE),
//! with the user's own OAuth client; the refresh token is sealed in the vault.
use crate::app::{bad, App};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

pub const SCOPES: &str = "https://www.googleapis.com/auth/webmasters.readonly https://www.googleapis.com/auth/analytics.readonly";
pub const AI_SOURCES: &[(&str, &str)] = &[
    ("chatgpt.com", "ChatGPT"), ("chat.openai.com", "ChatGPT"), ("perplexity.ai", "Perplexity"), ("gemini.google.com", "Gemini"), ("bard.google.com", "Gemini"),
    ("copilot.microsoft.com", "Copilot"), ("claude.ai", "Claude"), ("you.com", "You.com"), ("phind.com", "Phind"), ("poe.com", "Poe"), ("meta.ai", "Meta AI"),
    ("chat.deepseek.com", "DeepSeek"), ("deepseek.com", "DeepSeek"), ("grok.com", "Grok"), ("chat.mistral.ai", "Mistral"), ("kagi.com", "Kagi"),
];

fn b64url(b: &[u8]) -> String { use base64::Engine; base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b) }
fn rand_str(n: usize) -> String { use rand::RngCore; let mut b = vec![0u8; n]; rand::thread_rng().fill_bytes(&mut b); b64url(&b) }

pub fn ai_label(source: &str) -> Option<&'static str> {
    let s = source.to_lowercase();
    AI_SOURCES.iter().find(|(d, _)| s == *d || s.ends_with(&format!(".{d}")) || s.starts_with(&format!("{d}/")) ).map(|x| x.1)
}

impl App {
    /// Step 1: build the Google consent URL (redirect must be a loopback URL HEO listens on).
    pub fn google_auth_url(&self, redirect_uri: &str) -> Result<Value> {
        let k = self.require_integration("google")?;
        let cid = k["client_id"].as_str().ok_or_else(|| bad("Google OAuth client ID is missing"))?;
        let verifier = rand_str(48);
        use sha2::Digest;
        let challenge = b64url(&sha2::Sha256::digest(verifier.as_bytes()));
        let state = rand_str(18);
        let meta = json!({"pending": {"state": state, "verifier": verifier, "redirect_uri": redirect_uri, "at": crate::now()}});
        self.save_integration_data("google", &k, &meta)?;
        let mut u = url::Url::parse("https://accounts.google.com/o/oauth2/v2/auth")?;
        u.query_pairs_mut().append_pair("client_id", cid).append_pair("redirect_uri", redirect_uri).append_pair("response_type", "code").append_pair("scope", SCOPES)
            .append_pair("access_type", "offline").append_pair("prompt", "consent").append_pair("code_challenge", &challenge).append_pair("code_challenge_method", "S256").append_pair("state", &state);
        Ok(json!({"auth_url": u.to_string()}))
    }

    /// Step 2: exchange the code from the loopback redirect for tokens.
    pub async fn google_finish(&self, code: &str, state: &str) -> Result<Value> {
        let mut k = self.require_integration("google")?;
        let meta: Value = self.db.row("SELECT meta FROM integrations WHERE name='google'", [])?.and_then(|r| serde_json::from_str(r["meta"].as_str().unwrap_or("{}")).ok()).unwrap_or(json!({}));
        let p = &meta["pending"];
        if p["state"].as_str() != Some(state) || state.is_empty() { bail!("sign-in state does not match; start Connect Google again"); }
        let r = crate::net::api_client(30).post("https://oauth2.googleapis.com/token").form(&[
            ("code", code), ("client_id", k["client_id"].as_str().unwrap_or("")), ("client_secret", k["client_secret"].as_str().unwrap_or("")),
            ("redirect_uri", p["redirect_uri"].as_str().unwrap_or("")), ("grant_type", "authorization_code"), ("code_verifier", p["verifier"].as_str().unwrap_or(""))]).send().await?;
        let v: Value = r.json().await?;
        let rt = v["refresh_token"].as_str().ok_or_else(|| anyhow!("Google did not return a refresh token: {}", v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("unknown error")))?;
        k["refresh_token"] = json!(rt);
        self.save_integration_data("google", &k, &json!({"connected_at": crate::now(), "scopes": v["scope"]}))?;
        Ok(json!({"ok": true}))
    }

    pub async fn google_token(&self) -> Result<String> {
        let k = self.require_integration("google")?;
        let rt = k["refresh_token"].as_str().ok_or_else(|| bad("Google is not connected yet: press Connect Google (or run heo google connect)"))?;
        let v: Value = crate::net::api_client(30).post("https://oauth2.googleapis.com/token").form(&[("client_id", k["client_id"].as_str().unwrap_or("")), ("client_secret", k["client_secret"].as_str().unwrap_or("")), ("refresh_token", rt), ("grant_type", "refresh_token")]).send().await?.json().await?;
        v["access_token"].as_str().map(String::from).ok_or_else(|| anyhow!("Google refused the saved sign-in ({}); connect again", v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("unknown")))
    }

    async fn gget(&self, url: &str) -> Result<Value> {
        let t = self.google_token().await?;
        let r = crate::net::api_client(60).get(url).bearer_auth(t).send().await?;
        gcheck(r).await
    }
    async fn gpost(&self, url: &str, body: Value) -> Result<Value> {
        let t = self.google_token().await?;
        let r = crate::net::api_client(90).post(url).bearer_auth(t).json(&body).send().await?;
        gcheck(r).await
    }

    pub fn set_site_links(&self, site_id: i64, b: &Value) -> Result<Value> {
        let cur: Value = self.db.row("SELECT links FROM sites WHERE id=?1", [site_id])?.ok_or_else(|| crate::app::not_found("site"))?["links"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(json!({}));
        let mut m = cur.as_object().cloned().unwrap_or_default();
        for k in ["gsc_property", "ga4_property", "bing_site"] { if let Some(v) = b.get(k) { if v.is_null() || v.as_str() == Some("") { m.remove(k); } else { m.insert(k.into(), v.clone()); } } }
        self.db.exec("UPDATE sites SET links=?1 WHERE id=?2", rusqlite::params![Value::Object(m.clone()).to_string(), site_id])?;
        Ok(Value::Object(m))
    }
    pub fn site_links(&self, site_id: i64) -> Result<Value> {
        Ok(self.db.row("SELECT links FROM sites WHERE id=?1", [site_id])?.ok_or_else(|| crate::app::not_found("site"))?["links"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(json!({})))
    }

    /// Search Console analytics. dimension: query|page|date|country|device. Compares with the previous period of equal length.
    pub async fn gsc_performance(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        let prop = match b["property"].as_str().or(self.site_links(site_id)?["gsc_property"].as_str()) { Some(p) => p.to_string(), None => return Err(bad("pick the Search Console property for this site first")) };
        let days = b["days"].as_i64().unwrap_or(28).clamp(1, 480);
        let dim = b["dimension"].as_str().unwrap_or("query");
        if !["query", "page", "date", "country", "device"].contains(&dim) { return Err(bad("dimension must be query, page, date, country or device")); }
        // Search Console data lags by ~2-3 days
        let end = chrono::Utc::now().date_naive() - chrono::Duration::days(3);
        let start = end - chrono::Duration::days(days - 1);
        let pend = start - chrono::Duration::days(1);
        let pstart = pend - chrono::Duration::days(days - 1);
        let url = format!("https://www.googleapis.com/webmasters/v3/sites/{}/searchAnalytics/query", urlencode(&prop));
        let q = |s: chrono::NaiveDate, e: chrono::NaiveDate, d: &str, lim: i64| json!({"startDate": s.to_string(), "endDate": e.to_string(), "dimensions": [d], "rowLimit": lim, "dataState": "final"});
        let cur = self.gpost(&url, q(start, end, dim, b["limit"].as_i64().unwrap_or(250).clamp(1, 25000))).await?;
        let prev = self.gpost(&url, q(pstart, pend, dim, 25000)).await.unwrap_or(json!({}));
        let tot_cur = self.gpost(&url, json!({"startDate": start.to_string(), "endDate": end.to_string(), "dataState": "final"})).await.unwrap_or(json!({}));
        let tot_prev = self.gpost(&url, json!({"startDate": pstart.to_string(), "endDate": pend.to_string(), "dataState": "final"})).await.unwrap_or(json!({}));
        let pmap: std::collections::HashMap<String, Value> = prev["rows"].as_array().cloned().unwrap_or_default().into_iter().map(|r| (r["keys"][0].as_str().unwrap_or("").to_string(), r)).collect();
        let rows: Vec<Value> = cur["rows"].as_array().cloned().unwrap_or_default().into_iter().map(|r| {
            let key = r["keys"][0].as_str().unwrap_or("").to_string();
            let p = pmap.get(&key);
            json!({"key": key, "clicks": r["clicks"], "impressions": r["impressions"], "ctr": r["ctr"], "position": r["position"],
                   "prev_clicks": p.map(|x| x["clicks"].clone()), "prev_position": p.map(|x| x["position"].clone())})
        }).collect();
        let tot = |v: &Value| v["rows"].get(0).map(|r| json!({"clicks": r["clicks"], "impressions": r["impressions"], "ctr": r["ctr"], "position": r["position"]})).unwrap_or(Value::Null);
        Ok(json!({"property": prop, "dimension": dim, "start": start.to_string(), "end": end.to_string(), "previous": {"start": pstart.to_string(), "end": pend.to_string()},
                  "totals": tot(&tot_cur), "previous_totals": tot(&tot_prev), "rows": rows, "source": "Google Search Console (final data)"}))
    }

    pub async fn ga4_properties(&self) -> Result<Value> {
        let v = self.gget("https://analyticsadmin.googleapis.com/v1beta/accountSummaries?pageSize=200").await?;
        let mut out = Vec::new();
        for a in v["accountSummaries"].as_array().cloned().unwrap_or_default() {
            for p in a["propertySummaries"].as_array().cloned().unwrap_or_default() {
                out.push(json!({"property": p["property"], "name": p["displayName"], "account": a["displayName"]}));
            }
        }
        Ok(json!(out))
    }

    /// GA4 sessions by source, with AI assistants called out, and a daily AI trend.
    pub async fn ga4_traffic(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        let prop = match b["property"].as_str().or(self.site_links(site_id)?["ga4_property"].as_str()) { Some(p) => p.to_string(), None => return Err(bad("pick the GA4 property for this site first")) };
        let prop = if prop.starts_with("properties/") { prop } else { format!("properties/{prop}") };
        let days = b["days"].as_i64().unwrap_or(28).clamp(1, 400);
        let range = json!([{"startDate": format!("{days}daysAgo"), "endDate": "yesterday"}]);
        let metrics = json!([{"name": "sessions"}, {"name": "engagedSessions"}, {"name": "keyEvents"}, {"name": "totalUsers"}]);
        let url = format!("https://analyticsdata.googleapis.com/v1beta/{prop}:runReport");
        let src = self.gpost(&url, json!({"dateRanges": range, "dimensions": [{"name": "sessionSource"}, {"name": "sessionMedium"}], "metrics": metrics, "limit": 500, "orderBys": [{"metric": {"metricName": "sessions"}, "desc": true}]})).await?;
        let rx = AI_SOURCES.iter().map(|(d, _)| regex::escape(d)).collect::<Vec<_>>().join("|");
        let filter = json!({"filter": {"fieldName": "sessionSource", "stringFilter": {"matchType": "FULL_REGEX", "value": format!("(.*\\.)?({rx})(/.*)?"), "caseSensitive": false}}});
        let daily = self.gpost(&url, json!({"dateRanges": range, "dimensions": [{"name": "date"}], "metrics": [{"name": "sessions"}], "dimensionFilter": filter, "orderBys": [{"dimension": {"dimensionName": "date"}}]})).await.unwrap_or(json!({}));
        let pages = self.gpost(&url, json!({"dateRanges": range, "dimensions": [{"name": "landingPagePlusQueryString"}], "metrics": [{"name": "sessions"}], "dimensionFilter": filter, "limit": 25, "orderBys": [{"metric": {"metricName": "sessions"}, "desc": true}]})).await.unwrap_or(json!({}));
        let num = |r: &Value, i: usize| r["metricValues"][i]["value"].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
        let mut total = 0.0; let mut ai_total = 0.0;
        let mut by_ai: std::collections::BTreeMap<String, f64> = Default::default();
        let sources: Vec<Value> = src["rows"].as_array().cloned().unwrap_or_default().iter().map(|r| {
            let s = r["dimensionValues"][0]["value"].as_str().unwrap_or("").to_string();
            let ai = ai_label(&s);
            let sess = num(r, 0); total += sess;
            if let Some(a) = ai { ai_total += sess; *by_ai.entry(a.to_string()).or_default() += sess; }
            json!({"source": s, "medium": r["dimensionValues"][1]["value"], "sessions": sess, "engaged_sessions": num(r, 1), "key_events": num(r, 2), "users": num(r, 3), "ai_assistant": ai})
        }).collect();
        Ok(json!({"property": prop, "days": days, "sessions": total, "ai_sessions": ai_total, "ai_share": if total > 0.0 { ai_total / total } else { 0.0 },
            "ai_by_assistant": by_ai.into_iter().map(|(k, v)| json!({"assistant": k, "sessions": v})).collect::<Vec<_>>(),
            "ai_daily": daily["rows"].as_array().cloned().unwrap_or_default().iter().map(|r| json!({"date": r["dimensionValues"][0]["value"], "sessions": num(r, 0)})).collect::<Vec<_>>(),
            "ai_landing_pages": pages["rows"].as_array().cloned().unwrap_or_default().iter().map(|r| json!({"page": r["dimensionValues"][0]["value"], "sessions": num(r, 0)})).collect::<Vec<_>>(),
            "sources": sources, "source": "Google Analytics 4 Data API", "note": "AI assistant traffic is identified by referrer domain; assistants that send no referrer appear as direct traffic."}))
    }

    pub async fn bing_queries(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        let k = self.require_integration("bing")?;
        let site = match b["site_url"].as_str().map(String::from).or(self.site_links(site_id)?["bing_site"].as_str().map(String::from)) { Some(s) => s, None => self.site(site_id)?["url"].as_str().unwrap_or("").to_string() };
        let v: Value = crate::net::api_client(60).get("https://ssl.bing.com/webmaster/api.svc/json/GetQueryStats").query(&[("siteUrl", site.as_str()), ("apikey", k["api_key"].as_str().unwrap_or(""))]).send().await?.json().await?;
        if let Some(m) = v["Message"].as_str() { bail!("Bing Webmaster: {m}"); }
        let mut agg: std::collections::HashMap<String, (f64, f64, f64, f64)> = Default::default();
        for r in v["d"].as_array().cloned().unwrap_or_default() {
            let e = agg.entry(r["Query"].as_str().unwrap_or("").to_string()).or_default();
            let imp = r["Impressions"].as_f64().unwrap_or(0.0);
            e.0 += r["Clicks"].as_f64().unwrap_or(0.0); e.1 += imp; e.2 += r["AvgImpressionPosition"].as_f64().unwrap_or(0.0) * imp; e.3 += imp;
        }
        let mut rows: Vec<Value> = agg.into_iter().map(|(q, (c, i, pw, w))| json!({"key": q, "clicks": c, "impressions": i, "ctr": if i > 0.0 { c / i } else { 0.0 }, "position": if w > 0.0 { (pw / w * 10.0).round() / 10.0 } else { 0.0 }})).collect();
        rows.sort_by(|a, b| b["clicks"].as_f64().partial_cmp(&a["clicks"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
        Ok(json!({"site_url": site, "rows": rows, "source": "Bing Webmaster Tools (last ~6 months, weekly buckets)"}))
    }
}

pub async fn gsc_sites(app: &App) -> Result<Value> {
    let v = app.gget("https://www.googleapis.com/webmasters/v3/sites").await?;
    Ok(json!(v["siteEntry"].as_array().cloned().unwrap_or_default().iter().map(|s| json!({"property": s["siteUrl"], "permission": s["permissionLevel"]})).collect::<Vec<_>>()))
}
pub async fn bing_sites(app: &App) -> Result<Value> {
    let k = app.require_integration("bing")?;
    let v: Value = crate::net::api_client(30).get("https://ssl.bing.com/webmaster/api.svc/json/GetUserSites").query(&[("apikey", k["api_key"].as_str().unwrap_or(""))]).send().await?.json().await?;
    if let Some(m) = v["Message"].as_str() { bail!("Bing Webmaster: {m}"); }
    Ok(json!(v["d"].as_array().cloned().unwrap_or_default().iter().map(|s| json!({"site_url": s["Url"], "verified": s["IsVerified"]})).collect::<Vec<_>>()))
}

async fn gcheck(r: reqwest::Response) -> Result<Value> {
    let st = r.status();
    let v: Value = r.json().await.unwrap_or(json!({}));
    if !st.is_success() { bail!("Google API ({}): {}", st.as_u16(), v["error"]["message"].as_str().unwrap_or("request failed")); }
    Ok(v)
}

pub fn urlencode(s: &str) -> String { url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20") }

#[cfg(test)]
mod tests {
    #[test]
    fn ai_sources() {
        assert_eq!(super::ai_label("chatgpt.com"), Some("ChatGPT"));
        assert_eq!(super::ai_label("www.perplexity.ai"), Some("Perplexity"));
        assert_eq!(super::ai_label("google"), None);
    }
}
