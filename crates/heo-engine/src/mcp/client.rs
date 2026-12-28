//! MCP client: connect HEO to other MCP servers over stdio (child process) or Streamable HTTP.
//! External results are treated as untrusted data and only shown or passed through, never executed.
use crate::app::{bad, not_found, App};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{oneshot, Mutex};

pub enum Transport {
    Stdio { stdin: Mutex<tokio::process::ChildStdin>, pending: Arc<Mutex<HashMap<i64, oneshot::Sender<Value>>>>, _child: Mutex<tokio::process::Child> },
    Http { url: String, headers: HashMap<String, String>, session: Mutex<Option<String>>, http: reqwest::Client },
}

pub struct Client { pub transport: Transport, next: AtomicI64, pub protocol_version: Mutex<String>, pub server_info: Mutex<Value> }

impl Client {
    pub async fn stdio(command: &str, args: &[String]) -> Result<Client> {
        let mut cmd = tokio::process::Command::new(command);
        cmd.args(args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).kill_on_drop(true);
        #[cfg(windows)] { cmd.creation_flags(0x08000000); }
        let mut child = cmd.spawn().map_err(|e| anyhow!("could not start {command}: {e}"))?;
        let stdin = child.stdin.take().ok_or_else(|| anyhow!("no stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?;
        let pending: Arc<Mutex<HashMap<i64, oneshot::Sender<Value>>>> = Default::default();
        let p2 = pending.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                if let Some(id) = v.get("id").and_then(|i| i.as_i64()) { if v.get("method").is_none() { if let Some(tx) = p2.lock().await.remove(&id) { let _ = tx.send(v); } } }
            }
        });
        Ok(Client { transport: Transport::Stdio { stdin: Mutex::new(stdin), pending, _child: Mutex::new(child) }, next: AtomicI64::new(1), protocol_version: Mutex::new(String::new()), server_info: Mutex::new(Value::Null) })
    }

    pub fn http(url: &str, headers: HashMap<String, String>) -> Client {
        Client { transport: Transport::Http { url: url.to_string(), headers, session: Mutex::new(None), http: crate::net::api_client(120) }, next: AtomicI64::new(1), protocol_version: Mutex::new(String::new()), server_info: Mutex::new(Value::Null) }
    }

    async fn send(&self, msg: Value, expect_reply: bool) -> Result<Option<Value>> {
        match &self.transport {
            Transport::Stdio { stdin, pending, .. } => {
                let rx = if expect_reply { let (tx, rx) = oneshot::channel(); pending.lock().await.insert(msg["id"].as_i64().unwrap_or(0), tx); Some(rx) } else { None };
                let mut s = serde_json::to_string(&msg)?; s.push('\n');
                stdin.lock().await.write_all(s.as_bytes()).await?;
                stdin.lock().await.flush().await?;
                match rx { Some(rx) => Ok(Some(tokio::time::timeout(std::time::Duration::from_secs(120), rx).await.map_err(|_| anyhow!("timed out waiting for the server"))??)), None => Ok(None) }
            }
            Transport::Http { url, headers, session, http } => {
                let mut req = http.post(url).header("Accept", "application/json, text/event-stream").header("Content-Type", "application/json").json(&msg);
                let pv = self.protocol_version.lock().await.clone();
                if !pv.is_empty() { req = req.header("MCP-Protocol-Version", pv); }
                if let Some(sid) = session.lock().await.clone() { req = req.header("Mcp-Session-Id", sid); }
                for (k, v) in headers { req = req.header(k, v); }
                let resp = req.send().await?;
                if let Some(sid) = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) { *session.lock().await = Some(sid.to_string()); }
                let status = resp.status();
                let ct = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                let body = resp.text().await?;
                if !status.is_success() && status.as_u16() != 202 { bail!("server returned HTTP {}: {}", status.as_u16(), body.chars().take(200).collect::<String>()); }
                if !expect_reply { return Ok(None); }
                if ct.contains("text/event-stream") {
                    for line in body.lines() {
                        if let Some(d) = line.strip_prefix("data:") {
                            if let Ok(v) = serde_json::from_str::<Value>(d.trim()) { if v.get("id") == msg.get("id") && v.get("method").is_none() { return Ok(Some(v)); } }
                        }
                    }
                    bail!("no response in event stream")
                }
                Ok(Some(serde_json::from_str(&body)?))
            }
        }
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let r = self.send(json!({"jsonrpc":"2.0","id": id, "method": method, "params": params}), true).await?.unwrap_or(Value::Null);
        if let Some(e) = r.get("error") { bail!("{} (code {})", e["message"].as_str().unwrap_or("error"), e["code"]); }
        Ok(r.get("result").cloned().unwrap_or(Value::Null))
    }

    pub async fn initialize(&self) -> Result<Value> {
        let r = self.request("initialize", json!({"protocolVersion": super::PROTOCOL_VERSIONS[0], "capabilities": {}, "clientInfo": {"name": "heo", "version": crate::VERSION}})).await?;
        *self.protocol_version.lock().await = r["protocolVersion"].as_str().unwrap_or(super::PROTOCOL_VERSIONS[0]).to_string();
        *self.server_info.lock().await = r["serverInfo"].clone();
        self.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}), false).await?;
        Ok(r)
    }
}

impl App {
    fn mcp_json(mut m: serde_json::Map<String, Value>) -> Value { crate::db::parse_json_cols(&mut m, &["args", "headers"]); crate::db::bool_cols(&mut m, &["expose"]); m.remove("tools"); m.remove("headers"); Value::Object(m) }
    pub fn list_mcp_servers(&self) -> Result<Vec<Value>> { Ok(self.db.rows("SELECT * FROM mcp_servers ORDER BY id", [])?.into_iter().map(Self::mcp_json).collect()) }
    pub fn create_mcp_server(&self, b: &Value) -> Result<Value> {
        let name = b["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| bad("name is required"))?;
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Err(bad("name may use letters, digits, - and _ only")); }
        let tr = b["transport"].as_str().unwrap_or("stdio");
        match tr { "stdio" => { if b["command"].as_str().unwrap_or("").is_empty() { return Err(bad("command is required for stdio")); } }
                   "http" => { let u = b["url"].as_str().unwrap_or(""); if !(u.starts_with("http://") || u.starts_with("https://")) { return Err(bad("url must start with http:// or https://")); } }
                   _ => return Err(bad("transport must be stdio or http")) }
        let id = self.db.insert("INSERT INTO mcp_servers (name, transport, command, args, url, headers, expose) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            rusqlite::params![name, tr, b["command"].as_str(), b.get("args").cloned().unwrap_or(json!([])).to_string(), b["url"].as_str(), b.get("headers").cloned().unwrap_or(json!({})).to_string(), b["expose"].as_bool().unwrap_or(false) as i64])?;
        Ok(Self::mcp_json(self.db.row("SELECT * FROM mcp_servers WHERE id=?1", [id])?.unwrap()))
    }
    pub async fn delete_mcp_server(&self, id: i64) -> Result<Value> { self.mcp_clients.lock().await.remove(&id); self.db.exec("DELETE FROM mcp_servers WHERE id=?1", [id])?; Ok(json!({"ok":true})) }

    async fn mcp_client(&self, id: i64, fresh: bool) -> Result<Arc<Client>> {
        if !fresh { if let Some(c) = self.mcp_clients.lock().await.get(&id) { return Ok(c.clone()); } }
        let r = self.db.row("SELECT * FROM mcp_servers WHERE id=?1", [id])?.ok_or_else(|| not_found("MCP server"))?;
        let c = if r["transport"] == "http" {
            let headers: HashMap<String, String> = serde_json::from_str(r["headers"].as_str().unwrap_or("{}")).unwrap_or_default();
            Client::http(r["url"].as_str().unwrap_or(""), headers)
        } else {
            let args: Vec<String> = serde_json::from_str(r["args"].as_str().unwrap_or("[]")).unwrap_or_default();
            Client::stdio(r["command"].as_str().unwrap_or(""), &args).await?
        };
        c.initialize().await?;
        let c = Arc::new(c);
        self.mcp_clients.lock().await.insert(id, c.clone());
        Ok(c)
    }

    pub async fn connect_mcp_server(&self, id: i64) -> Result<Value> {
        let res: Result<Value> = async {
            let c = self.mcp_client(id, true).await?;
            let tools = c.request("tools/list", json!({})).await.map(|v| v["tools"].clone()).unwrap_or(json!([]));
            let resources = c.request("resources/list", json!({})).await.map(|v| v["resources"].clone()).unwrap_or(json!([]));
            let prompts = c.request("prompts/list", json!({})).await.map(|v| v["prompts"].clone()).unwrap_or(json!([]));
            let tl: Vec<Value> = tools.as_array().cloned().unwrap_or_default().iter().map(|t| json!({"name": t["name"], "description": t["description"], "input_schema": t["inputSchema"]})).collect();
            self.db.exec("UPDATE mcp_servers SET last_status='connected', tool_count=?1, tools=?2 WHERE id=?3", rusqlite::params![tl.len() as i64, json!(tl).to_string(), id])?;
            Ok(json!({"ok": true, "server_info": *c.server_info.lock().await, "protocol_version": *c.protocol_version.lock().await, "tools": tl,
                "resources": resources.as_array().cloned().unwrap_or_default().iter().map(|r| json!({"uri": r["uri"], "name": r["name"]})).collect::<Vec<_>>(),
                "prompts": prompts.as_array().cloned().unwrap_or_default().iter().map(|p| json!({"name": p["name"]})).collect::<Vec<_>>(), "error": null}))
        }.await;
        match res {
            Ok(v) => Ok(v),
            Err(e) => { let _ = self.db.exec("UPDATE mcp_servers SET last_status=?1 WHERE id=?2", rusqlite::params![format!("error: {e}"), id]); Ok(json!({"ok": false, "error": e.to_string(), "tools": [], "resources": [], "prompts": []})) }
        }
    }

    pub async fn call_mcp_tool(&self, id: i64, tool: &str, args: &Value) -> Result<Value> {
        let name = self.db.row("SELECT name FROM mcp_servers WHERE id=?1", [id])?.ok_or_else(|| not_found("MCP server"))?["name"].as_str().unwrap_or("").to_string();
        let t0 = std::time::Instant::now();
        let r = async { let c = self.mcp_client(id, false).await?; c.request("tools/call", json!({"name": tool, "arguments": args})).await }.await;
        let ms = t0.elapsed().as_millis() as i64;
        let _ = self.db.insert("INSERT INTO mcp_log (direction, server, tool, ok, ms, at, summary) VALUES ('out',?1,?2,?3,?4,?5,?6)",
            rusqlite::params![name, tool, r.is_ok() as i64, ms, crate::now(), match &r { Ok(v) => if v["isError"] == true { "tool reported an error".into() } else { "ok".to_string() }, Err(e) => e.to_string().chars().take(200).collect() }]);
        match r { Ok(v) => Ok(json!({"ok": v["isError"] != true, "result": v, "error": null, "ms": ms})), Err(e) => Ok(json!({"ok": false, "result": null, "error": e.to_string(), "ms": ms})) }
    }

    pub fn mcp_log(&self, limit: i64) -> Result<Vec<Value>> {
        Ok(self.db.rows("SELECT * FROM mcp_log ORDER BY id DESC LIMIT ?1", [limit.clamp(1, 1000)])?.into_iter().map(|mut m| { crate::db::bool_cols(&mut m, &["ok"]); Value::Object(m) }).collect())
    }
}

/// External tools the user marked as exposed, renamed ext__<server>__<tool> for HEO's own MCP server.
pub fn exposed_tools(app: &App) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for r in app.db.rows("SELECT name, tools FROM mcp_servers WHERE expose=1", [])? {
        let server = r["name"].as_str().unwrap_or("").to_string();
        for t in serde_json::from_str::<Vec<Value>>(r["tools"].as_str().unwrap_or("[]")).unwrap_or_default() {
            out.push(json!({"server": server, "name": t["name"], "bridge_name": format!("ext__{}__{}", server, t["name"].as_str().unwrap_or("")), "description": t["description"], "input_schema": t["input_schema"]}));
        }
    }
    Ok(out)
}

pub async fn call_bridged(app: &App, rest: &str, args: &Value) -> Result<Value> {
    let (server, tool) = rest.split_once("__").ok_or_else(|| anyhow!("bad bridged tool name"))?;
    let id = app.db.opt_i64("SELECT id FROM mcp_servers WHERE name=?1 AND expose=1", [server])?.ok_or_else(|| anyhow!("external server {server} is not exposed"))?;
    if !app.config.read().mcp_allow_writes { bail!("HEO settings do not allow MCP clients to call external tools"); }
    let r = app.call_mcp_tool(id, tool, args).await?;
    if r["ok"] != true { bail!("{}", r["error"].as_str().map(String::from).unwrap_or_else(|| r["result"].to_string())); }
    Ok(json!({"untrusted_external_result": r["result"], "server": server}))
}
