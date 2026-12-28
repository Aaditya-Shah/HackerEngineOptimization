//! CMS publishing (WordPress, Shopify) with a strict propose → preview → publish → rollback workflow.
//! Nothing is written to a website until someone presses Publish on a specific change.
use crate::app::{bad, not_found, App};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

const SHOPIFY_API: &str = "2025-10";

pub struct Conn { pub kind: String, pub base: String, pub data: Value }

impl App {
    pub fn cms_connection(&self, site_id: i64) -> Result<Option<Conn>> {
        let Some(r) = self.db.row("SELECT kind, base_url, data_sealed FROM cms_connections WHERE site_id=?1", [site_id])? else { return Ok(None) };
        Ok(Some(Conn { kind: r["kind"].as_str().unwrap_or("").into(), base: r["base_url"].as_str().unwrap_or("").into(), data: serde_json::from_str(&self.vault.open_secret(r["data_sealed"].as_str().unwrap_or(""))?)? }))
    }
    fn conn(&self, site_id: i64) -> Result<Conn> { self.cms_connection(site_id)?.ok_or_else(|| bad("this site has no CMS connection yet (Publishing → Connect)")) }

    pub fn cms_status(&self, site_id: i64) -> Result<Value> {
        Ok(match self.cms_connection(site_id)? {
            Some(c) => json!({"connected": true, "kind": c.kind, "base_url": c.base, "user": c.data["username"]}),
            None => json!({"connected": false}),
        })
    }
    pub fn cms_connect(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        self.site(site_id)?;
        let kind = b["kind"].as_str().unwrap_or("");
        let (base, data) = match kind {
            "wordpress" => {
                let base = crate::net::normalize_url(b["base_url"].as_str().ok_or_else(|| bad("base_url (your WordPress site address) is required"))?).map_err(|e| bad(e.to_string()))?.to_string().trim_end_matches('/').to_string();
                let user = b["username"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| bad("username is required"))?;
                let pw = b["app_password"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| bad("an Application Password is required (WordPress → Users → Profile → Application Passwords)"))?;
                (base, json!({"username": user, "app_password": pw}))
            }
            "shopify" => {
                let shop = b["base_url"].as_str().ok_or_else(|| bad("base_url (your-store.myshopify.com) is required"))?.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_string();
                if !shop.ends_with(".myshopify.com") { return Err(bad("use the store's myshopify.com address, e.g. your-store.myshopify.com")); }
                let tok = b["access_token"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| bad("an Admin API access token is required (Shopify admin → Apps → Develop apps)"))?;
                (format!("https://{shop}"), json!({"access_token": tok}))
            }
            k @ ("ghost" | "webflow") => self.more_connect(k, b)?,
            _ => return Err(bad("kind must be wordpress, shopify, ghost or webflow")),
        };
        self.db.exec("INSERT INTO cms_connections (site_id, kind, base_url, data_sealed, updated_at) VALUES (?1,?2,?3,?4,?5) ON CONFLICT(site_id) DO UPDATE SET kind=excluded.kind, base_url=excluded.base_url, data_sealed=excluded.data_sealed, updated_at=excluded.updated_at",
            rusqlite::params![site_id, kind, base, self.vault.seal(&data.to_string())?, crate::now()])?;
        self.cms_status(site_id)
    }
    pub fn cms_disconnect(&self, site_id: i64) -> Result<Value> { self.db.exec("DELETE FROM cms_connections WHERE site_id=?1", [site_id])?; Ok(json!({"ok": true})) }

    async fn wp(&self, c: &Conn, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        let url = format!("{}/wp-json/wp/v2{}", c.base, path);
        let mut req = crate::net::api_client(60).request(method, &url).basic_auth(c.data["username"].as_str().unwrap_or(""), c.data["app_password"].as_str());
        if let Some(b) = body { req = req.json(&b); }
        let r = req.send().await?;
        let st = r.status();
        let v: Value = r.json().await.map_err(|_| anyhow!("WordPress did not answer with JSON at {url} (is the REST API enabled?)"))?;
        if !st.is_success() { bail!("WordPress ({}): {}", st.as_u16(), v["message"].as_str().unwrap_or("request failed")); }
        Ok(v)
    }
    async fn shop(&self, c: &Conn, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        let url = format!("{}/admin/api/{SHOPIFY_API}{}", c.base, path);
        let mut req = crate::net::api_client(60).request(method, &url).header("X-Shopify-Access-Token", c.data["access_token"].as_str().unwrap_or(""));
        if let Some(b) = body { req = req.json(&b); }
        let r = req.send().await?;
        let st = r.status();
        let v: Value = r.json().await.unwrap_or(json!({}));
        if !st.is_success() { bail!("Shopify ({}): {}", st.as_u16(), v["errors"].to_string()); }
        Ok(v)
    }

    pub async fn cms_test(&self, site_id: i64) -> Result<Value> {
        let c = self.conn(site_id)?;
        let r: Result<String> = async {
            if c.kind == "ghost" || c.kind == "webflow" { return self.more_test(&c).await; }
            if c.kind == "wordpress" { let me = self.wp(&c, reqwest::Method::GET, "/users/me?context=edit", None).await?; Ok(format!("Signed in to WordPress as {} (roles: {}).", me["name"].as_str().unwrap_or(""), me["roles"])) }
            else { let s: Value = self.shop(&c, reqwest::Method::GET, "/shop.json", None).await?; Ok(format!("Connected to Shopify store {}.", s["shop"]["name"].as_str().unwrap_or(""))) }
        }.await;
        Ok(match r { Ok(m) => json!({"ok": true, "message": m}), Err(e) => json!({"ok": false, "message": e.to_string()}) })
    }

    /// List editable items: WordPress posts/pages, Shopify products/pages.
    pub async fn cms_items(&self, site_id: i64, item_type: &str, search: Option<&str>) -> Result<Value> {
        let c = self.conn(site_id)?;
        if c.kind == "ghost" || c.kind == "webflow" { return self.more_items(&c, item_type, search).await; }
        let q = search.filter(|s| !s.is_empty()).map(|s| format!("&search={}", crate::google::urlencode(s))).unwrap_or_default();
        let items: Vec<Value> = if c.kind == "wordpress" {
            let t = if item_type == "page" { "pages" } else { "posts" };
            let v = self.wp(&c, reqwest::Method::GET, &format!("/{t}?per_page=50&context=edit&status=publish,draft,pending,private&_fields=id,link,title,status,modified{q}"), None).await?;
            v.as_array().cloned().unwrap_or_default().iter().map(|p| json!({"id": p["id"].to_string(), "title": p["title"]["raw"], "url": p["link"], "status": p["status"], "modified": p["modified"]})).collect()
        } else {
            let t = if item_type == "page" { "pages" } else { "products" };
            let v = self.shop(&c, reqwest::Method::GET, &format!("/{t}.json?limit=50&fields=id,title,handle,updated_at,published_at"), None).await?;
            let base = c.base.clone();
            v[t].as_array().cloned().unwrap_or_default().iter().filter(|p| search.map(|s| p["title"].as_str().unwrap_or("").to_lowercase().contains(&s.to_lowercase())).unwrap_or(true))
                .map(|p| json!({"id": p["id"].to_string(), "title": p["title"], "url": format!("{base}/{}/{}", if t == "pages" { "pages" } else { "products" }, p["handle"].as_str().unwrap_or("")), "status": if p["published_at"].is_null() { "draft" } else { "published" }, "modified": p["updated_at"]})).collect()
        };
        let types = if c.kind == "shopify" { json!([{"value": "product", "label": "Products"}, {"value": "page", "label": "Pages"}]) } else { json!([{"value": "post", "label": "Posts"}, {"value": "page", "label": "Pages"}]) };
        Ok(json!({"kind": c.kind, "item_type": item_type, "types": types, "items": items, "fields": fields_for(&c.kind, item_type)}))
    }

    /// Current value of every editable field of one item.
    pub async fn cms_item(&self, site_id: i64, item_type: &str, id: &str) -> Result<Value> {
        let c = self.conn(site_id)?;
        if c.kind == "ghost" || c.kind == "webflow" { return self.more_item(&c, item_type, id).await; }
        if c.kind == "wordpress" {
            let t = if item_type == "page" { "pages" } else { "posts" };
            let p = self.wp(&c, reqwest::Method::GET, &format!("/{t}/{id}?context=edit"), None).await?;
            Ok(json!({"id": id, "title": p["title"]["raw"], "url": p["link"], "status": p["status"], "fields": {"title": p["title"]["raw"], "content": p["content"]["raw"], "excerpt": p["excerpt"]["raw"], "slug": p["slug"]}}))
        } else if item_type == "page" {
            let p = &self.shop(&c, reqwest::Method::GET, &format!("/pages/{id}.json"), None).await?["page"];
            Ok(json!({"id": id, "title": p["title"], "url": format!("{}/pages/{}", c.base, p["handle"].as_str().unwrap_or("")), "fields": {"title": p["title"], "body_html": p["body_html"]}}))
        } else {
            let p = self.shop(&c, reqwest::Method::GET, &format!("/products/{id}.json"), None).await?["product"].clone();
            let mf = self.shop(&c, reqwest::Method::GET, &format!("/products/{id}/metafields.json?namespace=global"), None).await.unwrap_or(json!({}));
            let get = |k: &str| mf["metafields"].as_array().and_then(|a| a.iter().find(|m| m["key"] == k)).map(|m| m["value"].clone()).unwrap_or(json!(""));
            Ok(json!({"id": id, "title": p["title"], "url": format!("{}/products/{}", c.base, p["handle"].as_str().unwrap_or("")), "fields": {"title": p["title"], "body_html": p["body_html"], "seo_title": get("title_tag"), "seo_description": get("description_tag")}}))
        }
    }

    async fn cms_write(&self, c: &Conn, item_type: &str, id: &str, field: &str, value: &str) -> Result<()> {
        if c.kind == "ghost" || c.kind == "webflow" { return self.more_write(c, item_type, id, field, value).await; }
        if c.kind == "wordpress" {
            let t = if item_type == "page" { "pages" } else { "posts" };
            self.wp(c, reqwest::Method::POST, &format!("/{t}/{id}"), Some(json!({field: value}))).await?;
        } else if item_type == "page" {
            self.shop(c, reqwest::Method::PUT, &format!("/pages/{id}.json"), Some(json!({"page": {"id": id.parse::<i64>().unwrap_or(0), field: value}}))).await?;
        } else {
            let (k, v) = match field { "seo_title" => ("metafields_global_title_tag", value), "seo_description" => ("metafields_global_description_tag", value), f => (f, value) };
            self.shop(c, reqwest::Method::PUT, &format!("/products/{id}.json"), Some(json!({"product": {"id": id.parse::<i64>().unwrap_or(0), k: v}}))).await?;
        }
        Ok(())
    }

    /// Propose a change (stores the current value as `before`). Nothing is published.
    pub async fn cms_propose(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        let c = self.conn(site_id)?;
        let item_type = b["item_type"].as_str().unwrap_or("post").to_string();
        let field = b["field"].as_str().ok_or_else(|| bad("field is required"))?.to_string();
        let after = b["value"].as_str().ok_or_else(|| bad("value is required"))?.to_string();
        let proposed_by = b["proposed_by"].as_str().unwrap_or("user").to_string();
        let note = b["note"].as_str().unwrap_or("").to_string();
        if field == "new_draft" {
            if c.kind != "wordpress" && c.kind != "ghost" { return Err(bad("new drafts are supported for WordPress and Ghost posts")); }
            let title = b["title"].as_str().unwrap_or("Untitled draft");
            let id = self.db.insert("INSERT INTO cms_changes (site_id, kind, item_type, item_id, item_title, field, before_value, after_value, note, proposed_by, created_at) VALUES (?1,?2,'post','new',?3,'new_draft',NULL,?4,?5,?6,?7)",
                rusqlite::params![site_id, c.kind, title, json!({"title": title, "content": after}).to_string(), note, proposed_by, crate::now()])?;
            return self.cms_change(id);
        }
        let id_s = b["item_id"].as_str().map(String::from).or(b["item_id"].as_i64().map(|i| i.to_string())).ok_or_else(|| bad("item_id is required"))?;
        if c.kind != "webflow" && !fields_for(&c.kind, &item_type).iter().any(|f| f == &field) { return Err(bad(format!("field must be one of {}", fields_for(&c.kind, &item_type).join(", ")))); }
        let item = self.cms_item(site_id, &item_type, &id_s).await?;
        if !item["fields"].as_object().map(|o| o.contains_key(&field)).unwrap_or(false) { return Err(bad(format!("this item has no text field {field}; fields: {}", item["fields"].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>().join(", ")).unwrap_or_default()))); }
        let before = item["fields"][&field].as_str().unwrap_or("").to_string();
        if before == after { return Err(bad("the new value is the same as the current one")); }
        let id = self.db.insert("INSERT INTO cms_changes (site_id, kind, item_type, item_id, item_title, item_url, field, before_value, after_value, note, proposed_by, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            rusqlite::params![site_id, c.kind, item_type, id_s, item["title"].as_str().unwrap_or(""), item["url"].as_str(), field, before, after, note, proposed_by, crate::now()])?;
        self.cms_change(id)
    }

    pub fn cms_changes(&self, site_id: i64, status: Option<&str>) -> Result<Vec<Value>> {
        let rows = match status.filter(|s| !s.is_empty()) {
            Some(st) => self.db.rows("SELECT id, site_id, kind, item_type, item_id, item_title, item_url, field, note, proposed_by, status, error, created_at, published_at, rolled_back_at FROM cms_changes WHERE site_id=?1 AND status=?2 ORDER BY id DESC", rusqlite::params![site_id, st])?,
            None => self.db.rows("SELECT id, site_id, kind, item_type, item_id, item_title, item_url, field, note, proposed_by, status, error, created_at, published_at, rolled_back_at FROM cms_changes WHERE site_id=?1 ORDER BY id DESC LIMIT 300", [site_id])?,
        };
        Ok(rows.into_iter().map(Value::Object).collect())
    }

    pub fn cms_change(&self, id: i64) -> Result<Value> {
        let mut m = self.db.row("SELECT * FROM cms_changes WHERE id=?1", [id])?.ok_or_else(|| not_found("change"))?;
        let before = m["before_value"].as_str().unwrap_or("").to_string();
        let after = m["after_value"].as_str().unwrap_or("").to_string();
        let diff = similar::TextDiff::from_lines(&before, &after);
        let lines: Vec<Value> = diff.iter_all_changes().map(|c| json!({"tag": match c.tag() { similar::ChangeTag::Delete => "-", similar::ChangeTag::Insert => "+", similar::ChangeTag::Equal => " " }, "text": c.value().trim_end_matches('\n')})).collect();
        m.insert("diff".into(), json!(lines));
        Ok(Value::Object(m))
    }

    pub fn cms_reject(&self, id: i64) -> Result<Value> {
        let n = self.db.exec("UPDATE cms_changes SET status='rejected' WHERE id=?1 AND status IN ('proposed','failed')", [id])?;
        if n == 0 { return Err(bad("only proposed or failed changes can be rejected")); }
        self.cms_change(id)
    }

    /// Publish one change to the live site. Refuses if the live value changed since it was proposed (unless force).
    pub async fn cms_publish(&self, id: i64, force: bool) -> Result<Value> {
        let ch = self.cms_change(id)?;
        if !matches!(ch["status"].as_str(), Some("proposed") | Some("failed")) { return Err(bad(format!("change is {}; only proposed changes can be published", ch["status"].as_str().unwrap_or("")))); }
        let site_id = ch["site_id"].as_i64().unwrap_or(0);
        let c = self.conn(site_id)?;
        let item_type = ch["item_type"].as_str().unwrap_or("post").to_string();
        let field = ch["field"].as_str().unwrap_or("").to_string();
        let after = ch["after_value"].as_str().unwrap_or("").to_string();
        let res: Result<Option<(String, String)>> = async {
            if field == "new_draft" {
                let d: Value = serde_json::from_str(&after)?;
                if c.kind == "ghost" { return Ok(Some(self.ghost_create_draft(&c, d["title"].as_str().unwrap_or("Untitled"), d["content"].as_str().unwrap_or("")).await?)); }
                let content = crate::content::markdown_to_html(d["content"].as_str().unwrap_or(""));
                let p = self.wp(&c, reqwest::Method::POST, "/posts", Some(json!({"title": d["title"], "content": content, "status": "draft"}))).await?;
                return Ok(Some((p["id"].to_string(), p["link"].as_str().unwrap_or("").to_string())));
            }
            let item_id = ch["item_id"].as_str().unwrap_or("").to_string();
            let live = self.cms_item(site_id, &item_type, &item_id).await?;
            let live_v = live["fields"][&field].as_str().unwrap_or("").to_string();
            if !force && live_v.trim() != ch["before_value"].as_str().unwrap_or("").trim() { bail!("the live {field} changed since this change was proposed; review it again or publish with force"); }
            self.cms_write(&c, &item_type, &item_id, &field, &after).await?;
            Ok(None)
        }.await;
        match res {
            Ok(created) => {
                if let Some((nid, link)) = created { self.db.exec("UPDATE cms_changes SET item_id=?1, item_url=?2 WHERE id=?3", rusqlite::params![nid, link, id])?; }
                self.db.exec("UPDATE cms_changes SET status='published', error=NULL, published_at=?1 WHERE id=?2", rusqlite::params![crate::now(), id])?;
            }
            Err(e) => { self.db.exec("UPDATE cms_changes SET status='failed', error=?1 WHERE id=?2", rusqlite::params![e.to_string(), id])?; return Err(bad(e.to_string())); }
        }
        self.cms_change(id)
    }

    /// Put the previous value back (or move a created draft to the trash).
    pub async fn cms_rollback(&self, id: i64) -> Result<Value> {
        let ch = self.cms_change(id)?;
        if ch["status"] != "published" { return Err(bad("only published changes can be rolled back")); }
        let site_id = ch["site_id"].as_i64().unwrap_or(0);
        let c = self.conn(site_id)?;
        let item_id = ch["item_id"].as_str().unwrap_or("").to_string();
        let field = ch["field"].as_str().unwrap_or("").to_string();
        if field == "new_draft" && c.kind == "ghost" { self.ghost_delete(&c, &item_id).await.map_err(|e| bad(e.to_string()))?; }
        else if field == "new_draft" { self.wp(&c, reqwest::Method::DELETE, &format!("/posts/{item_id}"), None).await.map_err(|e| bad(e.to_string()))?; }
        else { self.cms_write(&c, ch["item_type"].as_str().unwrap_or("post"), &item_id, &field, ch["before_value"].as_str().unwrap_or("")).await.map_err(|e| bad(e.to_string()))?; }
        self.db.exec("UPDATE cms_changes SET status='rolled_back', rolled_back_at=?1 WHERE id=?2", rusqlite::params![crate::now(), id])?;
        self.cms_change(id)
    }
}

pub fn fields_for(kind: &str, item_type: &str) -> Vec<String> {
    let v: &[&str] = match (kind, item_type) {
        ("wordpress", _) => &["title", "content", "excerpt", "slug"],
        ("shopify", "page") => &["title", "body_html"],
        ("shopify", _) => &["title", "body_html", "seo_title", "seo_description"],
        ("ghost", _) => crate::cms_more::GHOST_FIELDS,
        _ => &[],
    };
    v.iter().map(|s| s.to_string()).collect()
}
