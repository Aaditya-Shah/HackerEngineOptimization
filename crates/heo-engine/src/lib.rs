//! HEO engine: the shared core used by the CLI, the HTTP API, the desktop window and the MCP server.
//! One database, one set of analyzers, one MCP tool catalog.

pub mod config;
pub mod db;
pub mod net;
pub mod html;
pub mod robots;
pub mod crawl;
pub mod audit;
pub mod aeo;
pub mod geo;
pub mod llms;
pub mod schema;
pub mod keywords;
pub mod ai;
pub mod visibility;
pub mod report;
pub mod automation;
pub mod mcp;
pub mod app;
pub mod findings;
pub mod integrations;
pub mod cwv;
pub mod render;
pub mod rank;
pub mod google;
pub mod compare;
pub mod xlsx;
pub mod content;
pub mod backlinks;
pub mod cms;
pub mod cms_more;
pub mod agent;
pub mod clients;
pub mod plugins;
pub mod alerts;
pub mod deliver;
pub mod mentions;
pub mod local;
pub mod team;

pub use app::App;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const AUTHOR: &str = "Aaditya Shah";
pub const AUTHOR_LINKEDIN: &str = "https://www.linkedin.com/in/skillaaditya/";
pub const AUTHOR_GITHUB: &str = "https://github.com/Aaditya-Shah";

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
