//! Headless browser helpers: JavaScript rendering (DOM dump), PDF printing, local Lighthouse.
//! Uses a browser already installed on the machine (Edge, Chrome, Brave, Chromium).
use anyhow::{anyhow, bail, Result};
use std::path::PathBuf;

pub fn browser_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("HEO_BROWSER") { v.push(PathBuf::from(p)); }
    #[cfg(windows)]
    for base in [std::env::var("ProgramFiles(x86)").ok(), std::env::var("ProgramFiles").ok(), std::env::var("LOCALAPPDATA").ok()].into_iter().flatten() {
        v.push(PathBuf::from(&base).join("Microsoft\\Edge\\Application\\msedge.exe"));
        v.push(PathBuf::from(&base).join("Google\\Chrome\\Application\\chrome.exe"));
        v.push(PathBuf::from(&base).join("BraveSoftware\\Brave-Browser\\Application\\brave.exe"));
    }
    #[cfg(target_os = "macos")]
    for p in ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge", "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser", "/Applications/Chromium.app/Contents/MacOS/Chromium"] { v.push(PathBuf::from(p)); }
    #[cfg(all(unix, not(target_os = "macos")))]
    for n in ["microsoft-edge", "google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "brave-browser"] { if let Some(p) = which(n) { v.push(p); } }
    v
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for d in std::env::split_paths(&path) {
        for ext in ["", ".cmd", ".exe"] { let f = d.join(format!("{name}{ext}")); if f.is_file() { return Some(f); } }
    }
    None
}

pub fn browser_path() -> Option<PathBuf> { browser_candidates().into_iter().find(|p| p.exists()) }
pub fn lighthouse_path() -> Option<PathBuf> { which("lighthouse") }

fn tmp_profile() -> PathBuf {
    std::env::temp_dir().join(format!("heo-headless-{}-{}", std::process::id(), rand::random::<u32>()))
}

/// Render a page with JavaScript and return the final DOM as HTML.
pub async fn render_dom(url: &str, budget_ms: u64) -> Result<String> {
    let exe = browser_path().ok_or_else(|| anyhow!("JavaScript rendering needs Microsoft Edge, Google Chrome, Brave or Chromium installed"))?;
    let prof = tmp_profile();
    let out = tokio::time::timeout(std::time::Duration::from_millis(budget_ms + 30_000), tokio::process::Command::new(exe)
        .args(["--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check", "--hide-scrollbars", "--mute-audio"])
        .arg(format!("--user-data-dir={}", prof.display())).arg(format!("--virtual-time-budget={budget_ms}")).arg("--dump-dom").arg(url)
        .kill_on_drop(true).output()).await.map_err(|_| anyhow!("browser timed out"))??;
    let _ = std::fs::remove_dir_all(&prof);
    if !out.status.success() && out.stdout.is_empty() { bail!("browser failed: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")); }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Print an HTML document to PDF with the installed browser.
pub async fn html_to_pdf(html: &[u8]) -> Result<Vec<u8>> {
    let exe = browser_path().ok_or_else(|| anyhow!("PDF export needs Microsoft Edge, Google Chrome, Brave or Chromium installed (HTML, Markdown, XLSX and CSV work without it)"))?;
    let dir = tmp_profile();
    std::fs::create_dir_all(&dir)?;
    let src = dir.join("report.html"); let pdf = dir.join("report.pdf");
    std::fs::write(&src, html)?;
    let file_url = url::Url::from_file_path(&src).map_err(|_| anyhow!("bad temp path"))?;
    let st = tokio::time::timeout(std::time::Duration::from_secs(60), tokio::process::Command::new(exe)
        .args(["--headless=new", "--disable-gpu", "--no-first-run", "--no-pdf-header-footer"])
        .arg(format!("--user-data-dir={}", dir.join("p").display())).arg(format!("--print-to-pdf={}", pdf.display())).arg(file_url.as_str())
        .kill_on_drop(true).output()).await.map_err(|_| anyhow!("browser timed out"))??;
    let bytes = std::fs::read(&pdf).map_err(|_| anyhow!("browser did not write the PDF: {}", String::from_utf8_lossy(&st.stderr).lines().last().unwrap_or("")))?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(bytes)
}

/// Run the local Lighthouse CLI and return its JSON report.
pub async fn lighthouse(url: &str, strategy: &str) -> Result<serde_json::Value> {
    let lh = lighthouse_path().ok_or_else(|| anyhow!("Lighthouse CLI not found (npm install -g lighthouse)"))?;
    let mut cmd = tokio::process::Command::new(lh);
    cmd.arg(url).args(["--output=json", "--quiet", "--only-categories=performance,seo,accessibility,best-practices"]);
    cmd.arg("--chrome-flags=--headless=new --no-first-run");
    if strategy == "desktop" { cmd.arg("--preset=desktop"); }
    if let Some(b) = browser_path() { cmd.env("CHROME_PATH", b); }
    let out = tokio::time::timeout(std::time::Duration::from_secs(180), cmd.kill_on_drop(true).output()).await.map_err(|_| anyhow!("Lighthouse timed out"))??;
    if !out.status.success() { bail!("Lighthouse failed: {}", String::from_utf8_lossy(&out.stderr).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("")); }
    Ok(serde_json::from_slice(&out.stdout)?)
}
