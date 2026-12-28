//! HTTP client and SSRF guard: by default HEO refuses private, loopback and link-local targets.
use anyhow::{bail, Result};
use std::net::IpAddr;
use url::Url;

pub fn is_private_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            v.is_private() || v.is_loopback() || v.is_link_local() || v.is_broadcast() || v.is_unspecified()
                || v.is_documentation() || v.octets()[0] == 100 && (v.octets()[1] & 0xC0) == 64 // CGNAT 100.64/10
                || v.octets()[0] == 0 || v.octets()[0] >= 224
        }
        IpAddr::V6(v) => {
            v.is_loopback() || v.is_unspecified() || v.is_multicast()
                || (v.segments()[0] & 0xfe00) == 0xfc00 // unique local
                || (v.segments()[0] & 0xffc0) == 0xfe80 // link local
                || v.to_ipv4_mapped().map(|m| is_private_ip(&IpAddr::V4(m))).unwrap_or(false)
        }
    }
}

/// Resolve the host and refuse private targets unless allowed. Also stops DNS rebinding at check time.
pub async fn check_target(url: &Url, allow_private: bool) -> Result<()> {
    match url.scheme() { "http" | "https" => {}, s => bail!("scheme {s} not allowed") }
    if allow_private { return Ok(()); }
    let host = url.host_str().ok_or_else(|| anyhow::anyhow!("URL has no host"))?;
    let port = url.port_or_known_default().unwrap_or(80);
    if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>() {
        if is_private_ip(&ip) { bail!("{host} is a private address (enable 'allow private' to crawl local sites)"); }
        return Ok(());
    }
    let addrs: Vec<_> = match tokio::net::lookup_host((host, port)).await {
        Ok(a) => a.collect(),
        // Behind an HTTP proxy the proxy resolves names; local DNS may not exist. Private-IP literals are still refused above.
        Err(_) if proxy_configured() => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if addrs.is_empty() { bail!("{host} did not resolve"); }
    for a in addrs {
        if is_private_ip(&a.ip()) { bail!("{host} resolves to a private address {}", a.ip()); }
    }
    Ok(())
}

fn proxy_configured() -> bool {
    ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY"].iter().any(|k| std::env::var(k).map(|v| !v.is_empty()).unwrap_or(false))
}

/// Extra trusted CA certificates (PEM bundle) from $HEO_CA_BUNDLE, for company proxies that inspect TLS.
fn with_extra_ca(mut b: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    if let Ok(path) = std::env::var("HEO_CA_BUNDLE") {
        if let Ok(pem) = std::fs::read(&path) {
            if let Ok(certs) = reqwest::Certificate::from_pem_bundle(&pem) { for c in certs { b = b.add_root_certificate(c); } }
        }
    }
    b
}

pub fn client(user_agent: &str, timeout_secs: u64) -> reqwest::Client {
    with_extra_ca(reqwest::Client::builder())
        .user_agent(user_agent)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .connect_timeout(std::time::Duration::from_secs(10))
        .pool_max_idle_per_host(16)
        .build()
        .expect("http client")
}

/// Client for AI provider APIs (follows redirects, long timeout).
pub fn api_client(timeout_secs: u64) -> reqwest::Client {
    with_extra_ca(reqwest::Client::builder())
        .user_agent(format!("HEO/{}", crate::VERSION))
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build()
        .expect("http client")
}

pub fn normalize_url(input: &str) -> Result<Url> {
    let t = input.trim();
    let s = if t.contains("://") { t.to_string() } else { format!("https://{t}") };
    let mut u = Url::parse(&s)?;
    u.set_fragment(None);
    if u.path().is_empty() { u.set_path("/"); }
    Ok(u)
}

pub fn registrable_host(host: &str) -> String {
    host.trim_start_matches("www.").to_lowercase()
}

pub struct Fetched {
    pub url: Url,
    pub final_url: Url,
    pub status: u16,
    pub chain: Vec<(String, u16)>,
    pub headers: reqwest::header::HeaderMap,
    pub body: Vec<u8>,
    pub ms: u64,
    pub loop_detected: bool,
}

/// GET with manual redirect following (records the chain, re-checks SSRF at every hop).
pub async fn fetch(client: &reqwest::Client, url: &Url, allow_private: bool, max_bytes: usize) -> Result<Fetched> {
    let start = std::time::Instant::now();
    let mut cur = url.clone();
    let mut chain = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut loop_detected = false;
    for _ in 0..10 {
        check_target(&cur, allow_private).await?;
        seen.insert(cur.to_string());
        let resp = client.get(cur.clone()).send().await?;
        let status = resp.status().as_u16();
        if (300..400).contains(&status) {
            if let Some(loc) = resp.headers().get("location").and_then(|v| v.to_str().ok()) {
                chain.push((cur.to_string(), status));
                let next = cur.join(loc)?;
                if seen.contains(next.as_str()) { loop_detected = true; break; }
                cur = next;
                continue;
            }
        }
        let headers = resp.headers().clone();
        let mut body = Vec::new();
        let mut stream = resp;
        while let Some(chunk) = stream.chunk().await? {
            body.extend_from_slice(&chunk);
            if body.len() > max_bytes { break; }
        }
        return Ok(Fetched { url: url.clone(), final_url: cur, status, chain, headers, body, ms: start.elapsed().as_millis() as u64, loop_detected });
    }
    Ok(Fetched { url: url.clone(), final_url: cur, status: if loop_detected { 310 } else { 399 }, chain, headers: Default::default(), body: vec![], ms: start.elapsed().as_millis() as u64, loop_detected: true })
}
