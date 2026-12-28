// The double-click desktop app (no console window on Windows).
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    let dir = heo_engine::config::default_data_dir();
    match heo_engine::App::open(dir) {
        Ok(app) => { if let Err(e) = heo::desktop::run_native(app) { eprintln!("HEO could not start: {e}"); } }
        Err(e) => { eprintln!("HEO could not start: {e}"); }
    }
}

#[cfg(not(windows))]
#[tokio::main]
async fn main() {
    let dir = heo_engine::config::default_data_dir();
    match heo_engine::App::open(dir) {
        Ok(app) => { let _ = heo::desktop::run(app).await; }
        Err(e) => { eprintln!("HEO could not start: {e}"); }
    }
}
