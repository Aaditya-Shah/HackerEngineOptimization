//! Ghost (Admin API) and Webflow (Data API v2) connectors for the same propose → publish → rollback workflow.
use crate::{app::{bad, App}, cms::Conn};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

pub const GHOST_FIELDS: &[&str] = &["title", "html", "custom_excerpt", "meta_title", "meta_description", "slug"];

/// Ghost Admin API token: HS256 JWT signed with the hex secret of an "id:secret" Admin API key.
pub fn ghost_jwt(admin_key: &str, now: i64) -> Result<String> {
    use base64::Engine; use hmac::{Hmac, Mac};
    let (id, secret) = admin_key.split_once(':').ok_or_else(|| bad("the Ghost Admin API key looks like id:secret"))?;
    let key = hex::decode(secret).map_err(|_| bad("the secret part of the Ghost Admin API key must be hex"))?;
    let b64 = |v: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v);
    let head = b64(json!({"alg": "HS256", "typ": "JWT", "kid": id}).to_string().as_bytes());
    let body = b64(json!({"iat": now, "exp": now + 300, "aud": "/admin/"}).to_string().as_bytes());
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(&key).map_err(|e| anyhow!("{e}"))?;
    mac.update(format!("{head}.{body}").as_bytes());
    Ok(format!("{head}.{body}.{}", b64(&mac.finalize().into_bytes())))
}

impl App {
    pub fn more_connect(&self, kind: &str, b: &Value) -> Result<(String, Value)> {
        match kind {
            "ghost" => {
                let base = crate::net::normalize_url(b["base_url"].as_str().ok_or_else(|| bad("base_url (your Ghost site address) is required"))?).map_err(|e| bad(e.to_string()))?.to_string().trim_end_matches('/').to_string();
                let key = b["access_token"].as_str().or(b["admin_key"].as_str()).filter(|s| !s.is_empty()).ok_or_else(|| bad("an Admin API key is required (Ghost Admin → Settings → Integrations → Add custom integration)"))?;
                ghost_jwt(key, 0)?;
                Ok((base, json!({"admin_key": key})))
            }
            "webflow" => {
                let site = b["base_url"].as_str().or(b["webflow_site_id"].as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).ok_or_else(|| bad("the Webflow site ID is required (Site settings → General → Site ID)"))?;
                let tok = b["access_token"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| bad("a Webflow site API token with CMS read/write access is required (Site settings → Apps & integrations → API access)"))?;
                Ok((site, json!({"access_token": tok})))
            }
            _ => Err(bad("unknown CMS")),
        }
    }

    async fn ghost(&self, c: &Conn, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        let tok = ghost_jwt(c.data["admin_key"].as_str().unwrap_or(""), chrono::Utc::now().timestamp())?;
        let url = format!("{}/ghost/api/admin{}", c.base, path);
        let mut req = crate::net::api_client(60).request(method, &url).header("Authorization", format!("Ghost {tok}")).header("Accept-Version", "v5.0");
        if let Some(b) = body { req = req.json(&b); }
        let r = req.send().await?;
        let st = r.status();
        if st.as_u16() == 204 { return Ok(json!({})); }
        let v: Value = r.json().await.map_err(|_| anyhow!("Ghost did not answer with JSON at {url}"))?;
        if !st.is_success() { bail!("Ghost ({}): {}", st.as_u16(), v["errors"][0]["message"].as_str().unwrap_or("request failed")); }
        Ok(v)
    }
    async fn webflow(&self, c: &Conn, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        let url = format!("https://api.webflow.com/v2{path}");
        let mut req = crate::net::api_client(60).request(method, &url).bearer_auth(c.data["access_token"].as_str().unwrap_or(""));
        if let Some(b) = body { req = req.json(&b); }
        let r = req.send().await?;
        let st = r.status();
        let v: Value = r.json().await.unwrap_or(json!({}));
        if !st.is_success() { bail!("Webflow ({}): {}", st.as_u16(), v["message"].as_str().unwrap_or("request failed")); }
        Ok(v)
    }

    pub async fn more_test(&self, c: &Conn) -> Result<String> {
        if c.kind == "ghost" { let s = self.ghost(c, reqwest::Method::GET, "/site/", None).await?; Ok(format!("Connected to Ghost site {}.", s["site"]["title"].as_str().unwrap_or(""))) }
        else { let s = self.webflow(c, reqwest::Method::GET, &format!("/sites/{}", c.base), None).await?; Ok(format!("Connected to Webflow site {}.", s["displayName"].as_str().unwrap_or(""))) }
    }

    async fn webflow_collections(&self, c: &Conn) -> Result<Vec<Value>> {
        let v = self.webflow(c, reqwest::Method::GET, &format!("/sites/{}/collections", c.base), None).await?;
        Ok(v["collections"].as_array().cloned().unwrap_or_default().iter().map(|x| json!({"value": x["id"], "label": x["displayName"]})).collect())
    }

    pub async fn more_items(&self, c: &Conn, item_type: &str, search: Option<&str>) -> Result<Value> {
        let matches = |t: &str| search.filter(|s| !s.is_empty()).map(|s| t.to_lowercase().contains(&s.to_lowercase())).unwrap_or(true);
        if c.kind == "ghost" {
            let t = if item_type == "page" { "pages" } else { "posts" };
            let v = self.ghost(c, reqwest::Method::GET, &format!("/{t}/?limit=50&fields=id,title,url,status,updated_at&order=updated_at%20desc"), None).await?;
            let items: Vec<Value> = v[t].as_array().cloned().unwrap_or_default().iter().filter(|p| matches(p["title"].as_str().unwrap_or(""))).map(|p| json!({"id": p["id"], "title": p["title"], "url": p["url"], "status": p["status"], "modified": p["updated_at"]})).collect();
            return Ok(json!({"kind": "ghost", "item_type": item_type, "types": [{"value": "post", "label": "Posts"}, {"value": "page", "label": "Pages"}], "items": items, "fields": GHOST_FIELDS}));
        }
        let types = self.webflow_collections(c).await?;
        let cid = if types.iter().any(|t| t["value"] == item_type) { item_type.to_string() } else { types.first().and_then(|t| t["value"].as_str()).map(String::from).ok_or_else(|| bad("this Webflow site has no CMS collections"))? };
        let v = self.webflow(c, reqwest::Method::GET, &format!("/collections/{cid}/items/live?limit=100"), None).await?;
        let items: Vec<Value> = v["items"].as_array().cloned().unwrap_or_default().iter().filter(|i| matches(i["fieldData"]["name"].as_str().unwrap_or(""))).map(|i| json!({"id": i["id"], "title": i["fieldData"]["name"], "url": Value::Null, "status": if i["isDraft"] == true { "draft" } else { "published" }, "modified": i["lastUpdated"]})).collect();
        Ok(json!({"kind": "webflow", "item_type": cid, "types": types, "items": items, "fields": []}))
    }

    pub async fn more_item(&self, c: &Conn, item_type: &str, id: &str) -> Result<Value> {
        if c.kind == "ghost" {
            let t = if item_type == "page" { "pages" } else { "posts" };
            let v = self.ghost(c, reqwest::Method::GET, &format!("/{t}/{id}/?formats=html"), None).await?;
            let p = &v[t][0];
            let mut f = serde_json::Map::new();
            for k in GHOST_FIELDS { f.insert(k.to_string(), json!(p[*k].as_str().unwrap_or(""))); }
            return Ok(json!({"id": id, "title": p["title"], "url": p["url"], "status": p["status"], "updated_at": p["updated_at"], "fields": f}));
        }
        let v = self.webflow(c, reqwest::Method::GET, &format!("/collections/{item_type}/items/{id}/live"), None).await?;
        let mut f = serde_json::Map::new();
        for (k, x) in v["fieldData"].as_object().cloned().unwrap_or_default() { if let Some(s) = x.as_str() { f.insert(k, json!(s)); } }
        Ok(json!({"id": id, "title": v["fieldData"]["name"], "url": Value::Null, "status": if v["isDraft"] == true { "draft" } else { "published" }, "fields": f}))
    }

    pub async fn more_write(&self, c: &Conn, item_type: &str, id: &str, field: &str, value: &str) -> Result<()> {
        if c.kind == "ghost" {
            let t = if item_type == "page" { "pages" } else { "posts" };
            let cur = self.more_item(c, item_type, id).await?;
            let q = if field == "html" { "?source=html" } else { "" };
            self.ghost(c, reqwest::Method::PUT, &format!("/{t}/{id}/{q}"), Some(json!({t: [{field: value, "updated_at": cur["updated_at"]}]}))).await?;
        } else {
            self.webflow(c, reqwest::Method::PATCH, &format!("/collections/{item_type}/items/{id}/live"), Some(json!({"fieldData": {field: value}}))).await?;
        }
        Ok(())
    }

    pub async fn ghost_create_draft(&self, c: &Conn, title: &str, markdown: &str) -> Result<(String, String)> {
        let html = crate::content::markdown_to_html(markdown);
        let v = self.ghost(c, reqwest::Method::POST, "/posts/?source=html", Some(json!({"posts": [{"title": title, "html": html, "status": "draft"}]}))).await?;
        Ok((v["posts"][0]["id"].as_str().unwrap_or("").to_string(), v["posts"][0]["url"].as_str().unwrap_or("").to_string()))
    }
    pub async fn ghost_delete(&self, c: &Conn, id: &str) -> Result<()> { self.ghost(c, reqwest::Method::DELETE, &format!("/posts/{id}/"), None).await?; Ok(()) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn jwt_shape() {
        let t = super::ghost_jwt("6489abc:0123456789abcdef0123456789abcdef", 1_700_000_000).unwrap();
        assert_eq!(t.split('.').count(), 3);
        assert!(super::ghost_jwt("nocolon", 0).is_err());
    }
}
