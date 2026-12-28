use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    /// Bearer token for the REST API and the MCP HTTP transport.
    pub api_token: String,
    #[serde(default = "default_port")]
    pub api_port: u16,
    /// Let crawls reach private/loopback addresses by default (off: SSRF protection).
    #[serde(default)]
    pub allow_private_default: bool,
    /// Let MCP clients run tools that change data (add/delete, live calls to AI providers).
    #[serde(default = "yes")]
    pub mcp_allow_writes: bool,
    #[serde(default = "default_ua")]
    pub user_agent: String,
    /// Let MCP clients publish approved CMS changes (off by default; publishing from the app or CLI always works).
    #[serde(default)]
    pub mcp_allow_publish: bool,
}

fn yes() -> bool { true }
fn default_port() -> u16 { 7878 }
pub fn default_ua() -> String {
    format!("HEO-Bot/{} (+https://github.com/Aaditya-Shah; SEO audit)", crate::VERSION)
}

impl Config {
    pub fn load_or_create(dir: &Path) -> Result<Config> {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let path = dir.join("config.json");
        if path.exists() {
            let txt = std::fs::read_to_string(&path)?;
            let c: Config = serde_json::from_str(&txt).context("config.json is not valid")?;
            return Ok(c);
        }
        let c = Config {
            api_token: random_token(),
            api_port: default_port(),
            allow_private_default: false,
            mcp_allow_writes: true,
            user_agent: default_ua(),
            mcp_allow_publish: false,
        };
        c.save(dir)?;
        Ok(c)
    }
    pub fn save(&self, dir: &Path) -> Result<()> {
        let path = dir.join("config.json");
        std::fs::write(&path, serde_json::to_string_pretty(self)?)?;
        restrict(&path);
        Ok(())
    }
}

pub fn random_token() -> String {
    use rand::RngCore;
    let mut b = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut b);
    format!("heo_{}", hex::encode(b))
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("HEO_DATA_DIR") {
        return PathBuf::from(d);
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("HEO")
}

#[allow(unused_variables)]
pub fn restrict(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
}

/// Secret box for provider API keys (ChaCha20-Poly1305 with a per-install key file).
pub struct Vault { key: [u8; 32] }

impl Vault {
    pub fn open(dir: &Path) -> Result<Vault> {
        let p = dir.join("vault.key");
        let key = if p.exists() {
            let v = std::fs::read(&p)?;
            if v.len() != 32 { anyhow::bail!("vault.key is damaged"); }
            let mut k = [0u8; 32]; k.copy_from_slice(&v); k
        } else {
            use rand::RngCore;
            let mut k = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut k);
            std::fs::write(&p, k)?;
            restrict(&p);
            k
        };
        Ok(Vault { key })
    }
    pub fn seal(&self, plain: &str) -> Result<String> {
        use chacha20poly1305::{aead::{Aead, KeyInit}, ChaCha20Poly1305, Nonce};
        use rand::RngCore;
        let cipher = ChaCha20Poly1305::new((&self.key).into());
        let mut n = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut n);
        let ct = cipher.encrypt(Nonce::from_slice(&n), plain.as_bytes()).map_err(|_| anyhow::anyhow!("encrypt failed"))?;
        use base64::Engine;
        let mut all = n.to_vec(); all.extend(ct);
        Ok(base64::engine::general_purpose::STANDARD.encode(all))
    }
    pub fn open_secret(&self, sealed: &str) -> Result<String> {
        use chacha20poly1305::{aead::{Aead, KeyInit}, ChaCha20Poly1305, Nonce};
        use base64::Engine;
        let all = base64::engine::general_purpose::STANDARD.decode(sealed)?;
        if all.len() < 13 { anyhow::bail!("bad secret"); }
        let cipher = ChaCha20Poly1305::new((&self.key).into());
        let pt = cipher.decrypt(Nonce::from_slice(&all[..12]), &all[12..]).map_err(|_| anyhow::anyhow!("cannot decrypt secret (vault key changed?)"))?;
        Ok(String::from_utf8(pt)?)
    }
}
