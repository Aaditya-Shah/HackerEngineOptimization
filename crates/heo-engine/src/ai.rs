//! AI provider adapters (OpenAI, Anthropic, Gemini, Perplexity, OpenRouter, Ollama and any OpenAI-compatible server).
//! Native citations are read from each provider's own fields; nothing is invented.
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderCfg { pub id: i64, pub name: String, pub kind: String, pub base_url: String, pub model: String, #[serde(skip)] pub api_key: Option<String>, pub web_search: bool }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Citation { pub url: String, pub domain: String, pub source: String }

#[derive(Clone, Debug)]
pub struct Answer { pub text: String, pub citations: Vec<Citation>, pub raw: Value, pub latency_ms: u64 }

pub struct Preset { pub kind: &'static str, pub name: &'static str, pub base_url: &'static str, pub default_model: &'static str, pub needs_key: bool, pub supports_citations: bool }

pub const PRESETS: &[Preset] = &[
    Preset { kind: "openai", name: "OpenAI", base_url: "https://api.openai.com/v1", default_model: "gpt-4.1-mini", needs_key: true, supports_citations: true },
    Preset { kind: "anthropic", name: "Anthropic Claude", base_url: "https://api.anthropic.com/v1", default_model: "claude-sonnet-4-5", needs_key: true, supports_citations: true },
    Preset { kind: "gemini", name: "Google Gemini", base_url: "https://generativelanguage.googleapis.com/v1beta", default_model: "gemini-2.5-flash", needs_key: true, supports_citations: true },
    Preset { kind: "perplexity", name: "Perplexity Sonar", base_url: "https://api.perplexity.ai", default_model: "sonar", needs_key: true, supports_citations: true },
    Preset { kind: "openrouter", name: "OpenRouter", base_url: "https://openrouter.ai/api/v1", default_model: "openai/gpt-4.1-mini", needs_key: true, supports_citations: false },
    Preset { kind: "openai_compatible", name: "DeepSeek", base_url: "https://api.deepseek.com/v1", default_model: "deepseek-chat", needs_key: true, supports_citations: false },
    Preset { kind: "openai_compatible", name: "xAI Grok", base_url: "https://api.x.ai/v1", default_model: "grok-3-mini", needs_key: true, supports_citations: false },
    Preset { kind: "openai_compatible", name: "Groq", base_url: "https://api.groq.com/openai/v1", default_model: "llama-3.3-70b-versatile", needs_key: true, supports_citations: false },
    Preset { kind: "ollama", name: "Ollama (local)", base_url: "http://127.0.0.1:11434/v1", default_model: "llama3.2", needs_key: false, supports_citations: false },
    Preset { kind: "openai_compatible", name: "LM Studio (local)", base_url: "http://127.0.0.1:1234/v1", default_model: "local-model", needs_key: false, supports_citations: false },
];

pub fn domain_of(u: &str) -> String { url::Url::parse(u).ok().and_then(|x| x.host_str().map(crate::net::registrable_host)).unwrap_or_default() }

fn cite(url: &str, source: &str) -> Citation { Citation { url: url.to_string(), domain: domain_of(url), source: source.into() } }

pub async fn ask(p: &ProviderCfg, system: Option<&str>, prompt: &str) -> Result<Answer> {
    let client = crate::net::api_client(180);
    let start = std::time::Instant::now();
    let base = p.base_url.trim_end_matches('/');
    let key = p.api_key.clone().unwrap_or_default();
    let (text, mut cites, raw) = match p.kind.as_str() {
        "anthropic" => {
            let mut body = json!({"model": p.model, "max_tokens": 2048, "messages": [{"role":"user","content": prompt}]});
            if let Some(s) = system { body["system"] = json!(s); }
            if p.web_search { body["tools"] = json!([{"type":"web_search_20250305","name":"web_search","max_uses":5}]); }
            let r = client.post(format!("{base}/messages")).header("x-api-key", &key).header("anthropic-version", "2023-06-01").json(&body).send().await?;
            let v = check(r).await?;
            let mut text = String::new(); let mut c = Vec::new();
            for b in v["content"].as_array().cloned().unwrap_or_default() {
                if b["type"] == "text" {
                    text.push_str(b["text"].as_str().unwrap_or(""));
                    for ci in b["citations"].as_array().cloned().unwrap_or_default() { if let Some(u) = ci["url"].as_str() { c.push(cite(u, "native")); } }
                }
            }
            (text, c, v)
        }
        "gemini" => {
            let mut body = json!({"contents":[{"role":"user","parts":[{"text": prompt}]}]});
            if let Some(s) = system { body["systemInstruction"] = json!({"parts":[{"text": s}]}); }
            if p.web_search { body["tools"] = json!([{"google_search": {}}]); }
            let r = client.post(format!("{base}/models/{}:generateContent", p.model)).header("x-goog-api-key", &key).json(&body).send().await?;
            let v = check(r).await?;
            let cand = &v["candidates"][0];
            let text = cand["content"]["parts"].as_array().cloned().unwrap_or_default().iter().filter_map(|x| x["text"].as_str()).collect::<Vec<_>>().join("");
            let mut c = Vec::new();
            for ch in cand["groundingMetadata"]["groundingChunks"].as_array().cloned().unwrap_or_default() {
                if let Some(u) = ch["web"]["uri"].as_str() {
                    // Gemini returns redirect links; keep the title (the source domain) as the domain
                    let mut ci = cite(u, "native");
                    if let Some(t) = ch["web"]["title"].as_str() { if t.contains('.') { ci.domain = crate::net::registrable_host(t); } }
                    c.push(ci);
                }
            }
            (text, c, v)
        }
        "openai" if p.web_search => {
            let mut body = json!({"model": p.model, "input": prompt, "tools":[{"type":"web_search"}]});
            if let Some(s) = system { body["instructions"] = json!(s); }
            let r = client.post(format!("{base}/responses")).bearer_auth(&key).json(&body).send().await?;
            let v = check(r).await?;
            let mut text = String::new(); let mut c = Vec::new();
            for item in v["output"].as_array().cloned().unwrap_or_default() {
                for part in item["content"].as_array().cloned().unwrap_or_default() {
                    if part["type"] == "output_text" {
                        text.push_str(part["text"].as_str().unwrap_or(""));
                        for a in part["annotations"].as_array().cloned().unwrap_or_default() { if a["type"] == "url_citation" { if let Some(u) = a["url"].as_str() { c.push(cite(u, "native")); } } }
                    }
                }
            }
            (text, c, v)
        }
        "openai" | "openai_compatible" | "openrouter" | "ollama" | "perplexity" => {
            let mut msgs = vec![];
            if let Some(s) = system { msgs.push(json!({"role":"system","content": s})); }
            msgs.push(json!({"role":"user","content": prompt}));
            let url = if p.kind == "perplexity" { format!("{base}/chat/completions") } else { format!("{base}/chat/completions") };
            let mut req = client.post(url).json(&json!({"model": p.model, "messages": msgs}));
            if !key.is_empty() { req = req.bearer_auth(&key); }
            let v = check(req.send().await?).await?;
            let text = v["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string();
            let mut c = Vec::new();
            for u in v["citations"].as_array().cloned().unwrap_or_default() { if let Some(s) = u.as_str() { c.push(cite(s, "native")); } }
            for r in v["search_results"].as_array().cloned().unwrap_or_default() { if let Some(s) = r["url"].as_str() { if !c.iter().any(|x| x.url == s) { c.push(cite(s, "native")); } } }
            for a in v["choices"][0]["message"]["annotations"].as_array().cloned().unwrap_or_default() { if let Some(s) = a["url_citation"]["url"].as_str() { c.push(cite(s, "native")); } }
            (text, c, v)
        }
        k => bail!("unknown provider kind {k}"),
    };
    // URLs written in the answer text are recorded separately as "text" (not native citations)
    let url_re = regex::Regex::new(r#"https?://[^\s)\]>"'`,]+"#).unwrap();
    for m in url_re.find_iter(&text) {
        let u = m.as_str().trim_end_matches(['.', ';', ':']);
        if !cites.iter().any(|c| c.url == u) { cites.push(cite(u, "text")); }
    }
    Ok(Answer { text, citations: cites, raw, latency_ms: start.elapsed().as_millis() as u64 })
}

async fn check(r: reqwest::Response) -> Result<Value> {
    let status = r.status();
    let txt = r.text().await?;
    if !status.is_success() {
        let msg = serde_json::from_str::<Value>(&txt).ok().and_then(|v| v["error"]["message"].as_str().or(v["error"].as_str()).map(String::from)).unwrap_or_else(|| txt.chars().take(300).collect());
        return Err(anyhow!("provider returned HTTP {}: {}", status.as_u16(), msg));
    }
    Ok(serde_json::from_str(&txt)?)
}

/// Live model list from the provider's own API (OpenRouter's list needs no key).
pub async fn list_models(kind: &str, base_url: &str, api_key: Option<&str>) -> anyhow::Result<Vec<Value>> {
    let c = crate::net::api_client(30);
    let base = base_url.trim_end_matches('/');
    let key = api_key.unwrap_or("");
    let mut out: Vec<Value> = match kind {
        "anthropic" => {
            if key.is_empty() { anyhow::bail!("an API key is needed to list Anthropic models"); }
            let v: Value = c.get(format!("{base}/models?limit=1000")).header("x-api-key", key).header("anthropic-version", "2023-06-01").send().await?.error_for_status()?.json().await?;
            v["data"].as_array().cloned().unwrap_or_default().iter().map(|m| json!({"id": m["id"], "name": m["display_name"].as_str().unwrap_or(m["id"].as_str().unwrap_or(""))})).collect()
        }
        "gemini" => {
            if key.is_empty() { anyhow::bail!("an API key is needed to list Gemini models"); }
            let v: Value = c.get(format!("{base}/models?pageSize=1000")).header("x-goog-api-key", key).send().await?.error_for_status()?.json().await?;
            v["models"].as_array().cloned().unwrap_or_default().iter()
                .filter(|m| m["supportedGenerationMethods"].as_array().map(|a| a.iter().any(|x| x == "generateContent")).unwrap_or(true))
                .map(|m| json!({"id": m["name"].as_str().unwrap_or("").trim_start_matches("models/"), "name": m["displayName"], "context_length": m["inputTokenLimit"]})).collect()
        }
        "ollama" => {
            let root = base.trim_end_matches("/v1").trim_end_matches("/api");
            let v: Value = c.get(format!("{root}/api/tags")).send().await?.error_for_status()?.json().await?;
            v["models"].as_array().cloned().unwrap_or_default().iter().map(|m| json!({"id": m["name"], "name": m["name"]})).collect()
        }
        "perplexity" => ["sonar", "sonar-pro", "sonar-reasoning", "sonar-reasoning-pro", "sonar-deep-research"].iter().map(|m| json!({"id": m, "name": m, "note": "Perplexity has no model-list API; this is its published list"})).collect(),
        _ => {
            let mut req = c.get(format!("{base}/models"));
            if !key.is_empty() { req = req.bearer_auth(key); }
            let v: Value = req.send().await?.error_for_status()?.json().await?;
            v["data"].as_array().cloned().unwrap_or_default().iter().map(|m| json!({"id": m["id"], "name": m["name"].as_str().unwrap_or(m["id"].as_str().unwrap_or("")),
                "context_length": m["context_length"], "prompt_price_per_mtok": m["pricing"]["prompt"].as_str().and_then(|p| p.parse::<f64>().ok()).map(|p| (p * 1e6 * 100.0).round() / 100.0),
                "completion_price_per_mtok": m["pricing"]["completion"].as_str().and_then(|p| p.parse::<f64>().ok()).map(|p| (p * 1e6 * 100.0).round() / 100.0)})).collect()
        }
    };
    out.sort_by(|a, b| a["id"].as_str().unwrap_or("").cmp(b["id"].as_str().unwrap_or("")));
    out.dedup_by(|a, b| a["id"] == b["id"]);
    Ok(out)
}
