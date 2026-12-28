# Security

Report vulnerabilities privately to the maintainer via GitHub (https://github.com/Aaditya-Shah). Please do not open public issues for security problems.

Built-in protections: token-authenticated API and MCP HTTP, loopback binding by default, Host/Origin validation, SSRF guard for crawls and fetches, encrypted provider keys, schema-validated MCP tools with a write switch and confirmation for destructive actions, robots.txt respected by default, no automatic publishing to websites. See docs/PLATFORM_ARCHITECTURE.md.

## Website publishing (0.3)
- CMS credentials (WordPress application passwords, Shopify Admin API tokens) are sealed in the vault and never returned by the API, the CLI or MCP.
- Every change is stored as a proposal with its before value. Publishing re-reads the live value and refuses if it changed since the proposal; rollback writes the stored before value back.
- The REST publish and rollback routes require `{"confirm": true}`; the CLI requires `--yes`; MCP publishing is off until the user enables it in Settings and then needs `confirm=true` per call.

## Plugins (0.4)
- A plugin is data (a JSON manifest), not code. HEO runs no plugin code; workflows can only call HEO's own tools.
- Plugins install disabled. Tools that change data need the plugin's `write` permission; `cms_publish_change`, `cms_rollback_change` and `seo_delete_site` are refused for every plugin.
- A plugin's optional external MCP server is registered only when you enable the plugin and is not exposed to agents until you turn on Expose in MCP Hub. Treat external servers like any program you install.

## Delivery (0.5)
- SMTP passwords and webhook URLs are sealed in the vault; the API shows only the webhook host.
- HEO sends only to destinations you add. Webhook URLs must be https (loopback allowed for testing).

## Team server (0.6)
- `heo serve` listens on 127.0.0.1 only unless you pass `--bind`. On any other address, put HTTPS in front (a reverse proxy); HEO itself speaks plain HTTP.
- Passwords: PBKDF2-HMAC-SHA256, 210,000 rounds, random salt. Sign-in tokens are random, stored only as SHA-256 hashes, and expire after 12 hours; disabling a user or changing their password signs them out.
- Every non-read request, sign-in and refusal is written to the activity log with the user and result.
- The owner's API token (Settings) stays an admin key. Keep it private.

## Windows installer (0.6)
- Installs per user in `%LOCALAPPDATA%\Programs\HEO`; no administrator rights, no services, no drivers. Not code-signed yet.
- Uninstall keeps your data in `%APPDATA%\HEO` unless you choose `--remove-data`.
