//! Desktop mode: start the local server on a free loopback port and open HEO in its own app window
//! (Microsoft Edge or Chrome "app" window with a private profile; falls back to the default browser).
use heo_engine::App;
use std::path::PathBuf;

fn candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(windows)]
    {
        for base in [std::env::var("ProgramFiles(x86)").ok(), std::env::var("ProgramFiles").ok(), std::env::var("LOCALAPPDATA").ok()].into_iter().flatten() {
            v.push(PathBuf::from(&base).join("Microsoft\\Edge\\Application\\msedge.exe"));
            v.push(PathBuf::from(&base).join("Google\\Chrome\\Application\\chrome.exe"));
            v.push(PathBuf::from(&base).join("BraveSoftware\\Brave-Browser\\Application\\brave.exe"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        v.push(PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"));
        v.push(PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"));
        v.push(PathBuf::from("/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for n in ["microsoft-edge", "google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "brave-browser"] {
            if let Some(p) = std::env::var_os("PATH") { for d in std::env::split_paths(&p) { let f = d.join(n); if f.exists() { v.push(f); } } }
        }
    }
    v
}

pub async fn run(app: App) -> anyhow::Result<()> {
    let port = app.config.read().api_port;
    let (listener, addr) = crate::server::bind_free(&app, "127.0.0.1", port).await?;
    let url = format!("http://127.0.0.1:{}/", addr.port());
    eprintln!("HEO is running at {url}");
    let srv = tokio::spawn(crate::server::serve_listener(app.clone(), listener));
    let profile = app.data_dir.join("window-profile");
    let mut opened = None;
    for exe in candidates().into_iter().filter(|p| p.exists()) {
        let mut cmd = tokio::process::Command::new(&exe);
        cmd.arg(format!("--app={url}")).arg(format!("--user-data-dir={}", profile.display())).arg("--window-size=1440,920").arg("--no-first-run").arg("--no-default-browser-check");
        if let Ok(child) = cmd.spawn() { opened = Some(child); break; }
    }
    match opened {
        Some(mut child) => {
            // HEO closes when its window closes
            tokio::select! { _ = child.wait() => {}, _ = tokio::signal::ctrl_c() => {} }
        }
        None => {
            let _ = open::that(&url);
            eprintln!("Opened HEO in your browser. Press Ctrl+C to stop.");
            tokio::select! { _ = srv => {}, _ = tokio::signal::ctrl_c() => {} }
        }
    }
    Ok(())
}

/// Native window (Windows): HEO in its own WebView2 window, no browser involved. The local server runs on a
/// background runtime; external links open in the default browser. Falls back to `run` if WebView2 is missing.
#[cfg(windows)]
pub fn run_native(app: App) -> anyhow::Result<()> {
    use tao::{dpi::LogicalSize, event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder}, window::WindowBuilder};
    let rt = tokio::runtime::Runtime::new()?;
    let port = app.config.read().api_port;
    let (listener, addr) = rt.block_on(crate::server::bind_free(&app, "127.0.0.1", port))?;
    let url = format!("http://127.0.0.1:{}/", addr.port());
    rt.spawn(crate::server::serve_listener(app.clone(), listener));
    let event_loop = EventLoopBuilder::new().build();
    let window = WindowBuilder::new().with_title("HEO — HackerEngineOptimization").with_inner_size(LogicalSize::new(1440.0, 920.0)).with_min_inner_size(LogicalSize::new(900.0, 600.0)).with_window_icon(tao::window::Icon::from_rgba(include_bytes!("../../../assets/icon-64.rgba").to_vec(), 64, 64).ok()).build(&event_loop)?;
    let mut ctx = wry::WebContext::new(Some(app.data_dir.join("webview")));
    let origin = url.clone();
    let built = wry::WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(&url)
        .with_navigation_handler(move |u| { if u.starts_with(&origin) || u.starts_with("about:") || u.starts_with("blob:") || u.starts_with("data:") { true } else { let _ = open::that(&u); false } })
        .with_new_window_req_handler(|u, _| { let _ = open::that(&u); wry::NewWindowResponse::Deny })
        .with_devtools(false)
        .build(&window);
    let webview = match built {
        Ok(w) => w,
        Err(e) => {
            // No WebView2 runtime: use the Edge/Chrome app window instead.
            eprintln!("Native window unavailable ({e}); using the browser app window.");
            drop(window);
            return rt.block_on(run(app));
        }
    };
    event_loop.run(move |event, _, cf| {
        *cf = ControlFlow::Wait;
        let _keep = (&webview, &rt);
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event { *cf = ControlFlow::Exit; }
    });
}
