// The double-click desktop app (no console window on Windows).
#![cfg_attr(windows, windows_subsystem = "windows")]

#[tokio::main]
async fn main() {
    let dir = heo_engine::config::default_data_dir();
    match heo_engine::App::open(dir) {
        Ok(app) => { let _ = heo::desktop::run(app).await; }
        Err(e) => { eprintln!("HEO could not start: {e}"); }
    }
}
