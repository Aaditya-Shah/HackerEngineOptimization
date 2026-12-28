# Contributing

- `cargo build` · `cargo test` · `tests/e2e.sh` (needs Python 3; starts a local test site with planted SEO problems).
- New check: add a `Def` to `crates/heo-engine/src/findings.rs`, emit it in `audit.rs`/`aeo.rs`/`geo.rs`, add a planted case to `tests/site` and a line to `tests/e2e.sh`.
- New feature: add an operation to `App` (JSON in, JSON out), then expose it in `server.rs` (REST), `main.rs` (CLI) and `mcp/tools.rs` (MCP) so all three stay in step.
- Never add invented data, never copy code from GPL/AGPL/unlicensed projects (see docs/LICENSE_AUDIT.md).
- Windows build from Linux: `rustup target add x86_64-pc-windows-gnu`, install mingw-w64, `cargo build --release --target x86_64-pc-windows-gnu`.
