# Security

Report vulnerabilities privately to the maintainer via GitHub (https://github.com/Aaditya-Shah). Please do not open public issues for security problems.

Built-in protections: token-authenticated API and MCP HTTP, loopback binding by default, Host/Origin validation, SSRF guard for crawls and fetches, encrypted provider keys, schema-validated MCP tools with a write switch and confirmation for destructive actions, robots.txt respected by default, no automatic publishing to websites. See docs/PLATFORM_ARCHITECTURE.md.

## Website publishing (0.3)
- CMS credentials (WordPress application passwords, Shopify Admin API tokens) are sealed in the vault and never returned by the API, the CLI or MCP.
- Every change is stored as a proposal with its before value. Publishing re-reads the live value and refuses if it changed since the proposal; rollback writes the stored before value back.
- The REST publish and rollback routes require `{"confirm": true}`; the CLI requires `--yes`; MCP publishing is off until the user enables it in Settings and then needs `confirm=true` per call.
