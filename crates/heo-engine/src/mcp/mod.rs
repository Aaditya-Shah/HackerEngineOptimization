//! Model Context Protocol: HEO as a server (stdio + Streamable HTTP) and as a client of other MCP servers.
//! JSON-RPC 2.0 is implemented directly so the wire format is fully under our control.
pub mod client;
pub mod server;
pub mod tools;

/// Protocol revisions HEO speaks, newest first. If a client asks for one of these we echo it,
/// otherwise we answer with the newest and let the client decide.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub fn negotiate(requested: Option<&str>) -> &'static str {
    requested.and_then(|r| PROTOCOL_VERSIONS.iter().find(|v| **v == r).copied()).unwrap_or(PROTOCOL_VERSIONS[0])
}
