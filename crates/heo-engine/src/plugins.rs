//! Plugin / extension system. A plugin is a declarative manifest (plugin.json, alone or in a .zip):
//! agent instructions, playbooks, prompts and workflows that chain HEO tools, plus an optional external MCP
//! server. Plugins run no code inside HEO; workflows can only call HEO tools their permissions allow, and can
//! never publish to websites or delete data. Plugins install disabled; the user enables them.
use crate::app::{bad, not_found, App};
use anyhow::Result;
use serde_json::{json, Value};

const FORBIDDEN: &[&str] = &["cms_publish_change", "cms_rollback_change", "seo_delete_site"];

fn valid_id(s: &str) -> bool { !s.is_empty() && s.len() <= 48 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !s.starts_with('-') }

/// Validate a manifest and return a cleaned copy plus warnings.
pub fn validate_manifest(m: &Value) -> Result<(Value, Vec<String>)> {
    let mut warn = Vec::new();
    let id = m["id"].as_str().unwrap_or("");
    if !valid_id(id) { return Err(bad("plugin id must be 1-48 lowercase letters, digits or hyphens")); }
    let name = m["name"].as_str().filter(|s| !s.trim().is_empty()).ok_or_else(|| bad("plugin name is required"))?;
    let perms: Vec<String> = m["permissions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_else(|| vec!["read".into()]);
    for p in &perms { if !["read", "write"].contains(&p.as_str()) { return Err(bad(format!("unknown permission {p}; plugins may ask for read and write"))); } }
    let can_write = perms.iter().any(|p| p == "write");
    let mut wfs = Vec::new();
    for w in m["workflows"].as_array().cloned().unwrap_or_default() {
        let wid = w["id"].as_str().unwrap_or("");
        if !valid_id(&wid.replace('_', "-")) { return Err(bad(format!("workflow id {wid:?} must be lowercase letters, digits, - or _"))); }
        let steps = w["steps"].as_array().cloned().unwrap_or_default();
        if steps.is_empty() || steps.len() > 25 { return Err(bad(format!("workflow {wid} needs 1-25 steps"))); }
        for s in &steps {
            let tool = s["tool"].as_str().unwrap_or("");
            if FORBIDDEN.contains(&tool) { return Err(bad(format!("workflow {wid}: plugins may not call {tool} (publishing and deleting stay with the user)"))); }
            let t = crate::mcp::tools::TOOLS.iter().find(|t| t.name == tool).ok_or_else(|| bad(format!("workflow {wid}: unknown HEO tool {tool}")))?;
            if !t.read_only && !can_write { return Err(bad(format!("workflow {wid}: {tool} changes data, so the plugin must ask for the write permission"))); }
        }
        wfs.push(json!({"id": wid, "title": w["title"].as_str().unwrap_or(wid), "description": w["description"].as_str().unwrap_or(""), "inputs": w["inputs"].clone(), "steps": steps, "output": w["output"].clone()}));
    }
    let mut pbs = Vec::new();
    for p in m["playbooks"].as_array().cloned().unwrap_or_default() {
        let n = p["name"].as_str().unwrap_or(""); if !valid_id(&n.replace('_', "-")) { return Err(bad("playbook names must be lowercase letters, digits, - or _")); }
        if p["body"].as_str().unwrap_or("").len() > 40_000 { return Err(bad(format!("playbook {n} is over 40 KB"))); }
        pbs.push(json!({"name": n, "title": p["title"].as_str().unwrap_or(n), "description": p["description"].as_str().unwrap_or(""), "body": p["body"].as_str().unwrap_or("")}));
    }
    let instr = m["agent_instructions"].as_str().unwrap_or("");
    if instr.len() > 20_000 { return Err(bad("agent_instructions is over 20 KB")); }
    if m["mcp_server"].is_object() { warn.push("This plugin includes an external MCP server. HEO registers it only when you enable the plugin, and does not expose its tools to agents until you turn on Expose in MCP Hub.".into()); }
    if can_write { warn.push("This plugin asks for write permission: its workflows can add sites, keywords, prompts, crawls or proposals (never publish or delete).".into()); }
    Ok((json!({"id": id, "name": name, "version": m["version"].as_str().unwrap_or("0.0.0"), "description": m["description"].as_str().unwrap_or(""), "author": m["author"].as_str().unwrap_or(""),
        "permissions": perms, "agent_instructions": instr, "playbooks": pbs, "prompts": m["prompts"].as_array().cloned().unwrap_or_default(), "workflows": wfs, "mcp_server": m["mcp_server"].clone()}), warn))
}

/// Read plugin.json from zip bytes (at the root or one folder down).
pub fn manifest_from_zip(bytes: &[u8]) -> Result<Value> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| bad(format!("not a valid zip: {e}")))?;
    let name = (0..z.len()).filter_map(|i| z.by_index(i).ok().map(|f| f.name().to_string()))
        .find(|n| n == "plugin.json" || (n.ends_with("/plugin.json") && n.matches('/').count() == 1)).ok_or_else(|| bad("the zip has no plugin.json"))?;
    let mut f = z.by_name(&name)?;
    if f.size() > 512 * 1024 { return Err(bad("plugin.json is over 512 KB")); }
    let mut s = String::new(); std::io::Read::read_to_string(&mut f, &mut s)?;
    Ok(serde_json::from_str(&s).map_err(|e| bad(format!("plugin.json is not valid JSON: {e}")))?)
}

fn fill(v: &Value, ctx: &Value) -> Value {
    match v {
        Value::String(s) => {
            let re = regex::Regex::new(r"\{\{\s*([a-zA-Z0-9_.]+)\s*\}\}").unwrap();
            let lookup = |path: &str| -> Value { let mut cur = ctx; for p in path.split('.') { cur = match p.parse::<usize>() { Ok(i) if cur.is_array() => &cur[i], _ => &cur[p] }; } cur.clone() };
            if let Some(c) = re.captures(s) { if c.get(0).map(|m| m.as_str() == s.trim()).unwrap_or(false) { return lookup(&c[1]); } }
            Value::String(re.replace_all(s, |c: &regex::Captures| { let x = lookup(&c[1]); match x { Value::String(t) => t, Value::Null => String::new(), o => o.to_string() } }).to_string())
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| fill(x, ctx)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), fill(x, ctx))).collect()),
        o => o.clone(),
    }
}

impl App {
    pub fn list_plugins(&self) -> Result<Vec<Value>> {
        Ok(self.db.rows("SELECT id, manifest, enabled, installed_at, source FROM plugins ORDER BY id", [])?.into_iter().map(|r| {
            let mut m: Value = serde_json::from_str(r["manifest"].as_str().unwrap_or("{}")).unwrap_or(json!({}));
            m["enabled"] = json!(r["enabled"].as_i64() == Some(1)); m["installed_at"] = r["installed_at"].clone(); m["source"] = r["source"].clone(); m
        }).collect())
    }
    pub fn enabled_plugins(&self) -> Result<Vec<Value>> { Ok(self.list_plugins()?.into_iter().filter(|p| p["enabled"] == true).collect()) }
    pub fn plugin(&self, id: &str) -> Result<Value> { self.list_plugins()?.into_iter().find(|p| p["id"] == id).ok_or_else(|| not_found("plugin")) }

    /// Install from `{manifest}` (object or JSON text) or `{zip_base64}`. Installs disabled.
    pub fn install_plugin(&self, b: &Value) -> Result<Value> {
        let raw = if let Some(z) = b["zip_base64"].as_str() {
            use base64::Engine;
            let bytes = base64::engine::general_purpose::STANDARD.decode(z.split(',').last().unwrap_or(z).trim()).map_err(|_| bad("zip_base64 is not valid base64"))?;
            if bytes.len() > 5 * 1024 * 1024 { return Err(bad("plugin zip is over 5 MB")); }
            manifest_from_zip(&bytes)?
        } else if let Some(s) = b["manifest"].as_str() { serde_json::from_str(s).map_err(|e| bad(format!("manifest is not valid JSON: {e}")))? }
        else if b["manifest"].is_object() { b["manifest"].clone() } else { return Err(bad("send manifest or zip_base64")) };
        let (m, warnings) = validate_manifest(&raw)?;
        let id = m["id"].as_str().unwrap_or("").to_string();
        let existed = self.db.opt_i64("SELECT enabled FROM plugins WHERE id=?1", [&id])?;
        self.db.exec("INSERT INTO plugins (id, manifest, enabled, installed_at, source) VALUES (?1,?2,0,?3,?4) ON CONFLICT(id) DO UPDATE SET manifest=excluded.manifest, enabled=0, installed_at=excluded.installed_at, source=excluded.source",
            rusqlite::params![id, m.to_string(), crate::now(), b["source"].as_str().unwrap_or("import")])?;
        let mut p = self.plugin(&id)?;
        p["warnings"] = json!(warnings);
        p["updated"] = json!(existed.is_some());
        p["note"] = json!("Installed disabled. Review it, then enable it.");
        Ok(p)
    }
    pub async fn set_plugin_enabled(&self, id: &str, enabled: bool) -> Result<Value> {
        let p = self.plugin(id)?;
        self.db.exec("UPDATE plugins SET enabled=?1 WHERE id=?2", rusqlite::params![enabled as i64, id])?;
        if let Some(s) = p["mcp_server"].as_object() {
            let name = format!("plugin-{id}");
            if enabled {
                if self.db.opt_i64("SELECT id FROM mcp_servers WHERE name=?1", [&name])?.is_none() {
                    let tr = if s.get("url").and_then(|u| u.as_str()).is_some() { "http" } else { "stdio" };
                    self.create_mcp_server(&json!({"name": name, "transport": tr, "command": s.get("command"), "args": s.get("args"), "url": s.get("url"), "expose": false}))?;
                }
            } else if let Some(sid) = self.db.opt_i64("SELECT id FROM mcp_servers WHERE name=?1", [&name])? { self.delete_mcp_server(sid).await?; }
        }
        self.plugin(id)
    }
    pub async fn uninstall_plugin(&self, id: &str) -> Result<Value> {
        let _ = self.set_plugin_enabled(id, false).await;
        self.db.exec("DELETE FROM plugins WHERE id=?1", [id])?; Ok(json!({"ok": true}))
    }

    /// Run a plugin workflow: each step calls a HEO tool with arguments templated from inputs and earlier steps.
    pub async fn run_workflow(&self, plugin_id: &str, workflow: &str, inputs: &Value) -> Result<Value> {
        let p = self.plugin(plugin_id)?;
        if p["enabled"] != true { return Err(bad(format!("plugin {plugin_id} is disabled; enable it first"))); }
        let w = p["workflows"].as_array().cloned().unwrap_or_default().into_iter().find(|w| w["id"] == workflow).ok_or_else(|| bad(format!("plugin {plugin_id} has no workflow {workflow}")))?;
        // inputs: defaults + required check
        let mut inp = inputs.clone(); if !inp.is_object() { inp = json!({}); }
        if let Some(spec) = w["inputs"].as_object() {
            for (k, d) in spec {
                if inp[k].is_null() { if !d["default"].is_null() { inp[k] = d["default"].clone(); } else if d["required"] == true { return Err(bad(format!("input {k} is required"))); } }
            }
        }
        let run_id = self.db.insert("INSERT INTO plugin_runs (plugin_id, workflow, status, started_at) VALUES (?1,?2,'running',?3)", rusqlite::params![plugin_id, workflow, crate::now()])?;
        let mut ctx = json!({"inputs": inp, "steps": {}});
        let mut log = Vec::new();
        let mut result = Ok(());
        for (i, s) in w["steps"].as_array().cloned().unwrap_or_default().iter().enumerate() {
            let tool = s["tool"].as_str().unwrap_or("");
            if FORBIDDEN.contains(&tool) { result = Err(bad(format!("step {i}: {tool} is not allowed in plugins"))); break; }
            let mut args = fill(&s["args"], &ctx);
            if let Some(o) = args.as_object_mut() { o.retain(|_, v| !v.is_null()); } else { args = json!({}); }
            let key = s["save_as"].as_str().map(String::from).unwrap_or_else(|| format!("s{i}"));
            match crate::mcp::tools::call(self, tool, &args, None).await {
                Ok(v) => { log.push(json!({"step": i, "tool": tool, "ok": true})); ctx["steps"][&key] = v; }
                Err(e) => { log.push(json!({"step": i, "tool": tool, "ok": false, "error": e.to_string()})); if s["continue_on_error"] != true { result = Err(bad(format!("step {i} ({tool}) failed: {e}"))); break; } }
            }
        }
        let out = if w["output"].is_null() { ctx["steps"].clone() } else { fill(&w["output"], &ctx) };
        let status = if result.is_ok() { "done" } else { "failed" };
        self.db.exec("UPDATE plugin_runs SET status=?1, log=?2, result=?3, finished_at=?4 WHERE id=?5", rusqlite::params![status, json!(log).to_string(), out.to_string(), crate::now(), run_id])?;
        result?;
        Ok(json!({"run_id": run_id, "plugin": plugin_id, "workflow": workflow, "log": log, "result": out}))
    }
    pub fn plugin_runs(&self, plugin_id: &str) -> Result<Vec<Value>> {
        Ok(self.db.rows("SELECT id, workflow, status, log, started_at, finished_at FROM plugin_runs WHERE plugin_id=?1 ORDER BY id DESC LIMIT 50", [plugin_id])?.into_iter().map(|mut m| { crate::db::parse_json_cols(&mut m, &["log"]); Value::Object(m) }).collect())
    }

    /// MCP tool definitions for enabled plugin workflows.
    pub fn plugin_tools(&self) -> Vec<Value> {
        let mut v = Vec::new();
        for p in self.enabled_plugins().unwrap_or_default() {
            for w in p["workflows"].as_array().cloned().unwrap_or_default() {
                let mut props = serde_json::Map::new(); let mut req = Vec::new();
                for (k, d) in w["inputs"].as_object().cloned().unwrap_or_default() {
                    props.insert(k.clone(), json!({"type": d["type"].as_str().unwrap_or("string"), "description": d["description"].as_str().unwrap_or("")}));
                    if d["required"] == true && d["default"].is_null() { req.push(k); }
                }
                v.push(json!({"name": format!("plugin__{}__{}", p["id"].as_str().unwrap_or(""), w["id"].as_str().unwrap_or("")), "title": w["title"],
                    "description": format!("[plugin {}] {}", p["name"].as_str().unwrap_or(""), w["description"].as_str().unwrap_or("")),
                    "inputSchema": {"type": "object", "properties": props, "required": req}, "annotations": {"readOnlyHint": !p["permissions"].as_array().map(|a| a.iter().any(|x| x == "write")).unwrap_or(false)}}));
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    #[test]
    fn manifest_rules() {
        let ok = json!({"id": "demo", "name": "Demo", "workflows": [{"id": "check", "steps": [{"tool": "seo_audit_page", "args": {"url": "{{inputs.url}}"}}]}]});
        assert!(super::validate_manifest(&ok).is_ok());
        let publish = json!({"id": "bad", "name": "Bad", "permissions": ["read","write"], "workflows": [{"id": "x", "steps": [{"tool": "cms_publish_change"}]}]});
        assert!(super::validate_manifest(&publish).is_err());
        let needs_write = json!({"id": "w", "name": "W", "workflows": [{"id": "x", "steps": [{"tool": "seo_add_site"}]}]});
        assert!(super::validate_manifest(&needs_write).is_err());
        let ctx = json!({"inputs": {"url": "https://a.test", "n": 5}, "steps": {"s0": {"items": [{"k": "v"}]}}});
        assert_eq!(super::fill(&json!({"u": "{{inputs.url}}", "n": "{{inputs.n}}", "t": "x {{steps.s0.items.0.k}}"}), &ctx), json!({"u": "https://a.test", "n": 5, "t": "x v"}));
    }
}
