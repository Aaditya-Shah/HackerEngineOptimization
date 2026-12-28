# HEO plugins

A plugin is one `plugin.json` (or a `.zip` with `plugin.json` at its root). Drag it onto **Plugins** in HEO, or run `heo plugin install file.json`. Plugins install **disabled**; enable them after reading what they do.

```json
{
  "id": "my-plugin",                    // lowercase letters, digits, hyphens
  "name": "My plugin", "version": "1.0.0", "description": "...", "author": "...",
  "permissions": ["read"],              // add "write" if a workflow adds or changes data in HEO
  "agent_instructions": "Markdown added to HEO's system playbook for AI agents",
  "playbooks": [{ "name": "x", "title": "...", "description": "...", "body": "Markdown" }],
  "prompts":   [{ "name": "x", "title": "...", "description": "...", "arguments": [{"name": "url", "required": true}], "text": "... {{url}} ..." }],
  "workflows": [{
    "id": "check", "title": "...", "description": "...",
    "inputs": { "url": { "type": "string", "required": true }, "n": { "type": "integer", "default": 5 } },
    "steps": [
      { "tool": "seo_audit_page", "args": { "url": "{{inputs.url}}" }, "save_as": "audit" },
      { "tool": "geo_audit_page", "args": { "url": "{{steps.audit.final_url}}" }, "continue_on_error": true }
    ],
    "output": { "audit": "{{steps.audit}}" }
  }],
  "mcp_server": { "command": "npx", "args": ["some-mcp-server"] }   // optional; registered on enable, not exposed until you allow it
}
```

Rules HEO enforces:
- Workflows may only call HEO's own tools. Tools that change data need the `write` permission.
- `cms_publish_change`, `cms_rollback_change` and `seo_delete_site` can never be called by a plugin.
- `{{inputs.x}}` and `{{steps.name.path}}` are filled in; a value that is only a placeholder keeps its type (number, object…).
- Each enabled workflow becomes an MCP tool named `plugin__<id>__<workflow>`; prompts become `plugin__<id>__<prompt>`; playbooks are readable as `heo://playbooks/<id>/<name>`.
