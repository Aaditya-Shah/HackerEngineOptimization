//! One SQLite database for everything (sites, crawls, pages, findings, keywords, AI runs, MCP, automations).
use anyhow::Result;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
pub struct Db { pub conn: Arc<Mutex<Connection>> }

const MIGRATIONS: &[&str] = &[
r#"
CREATE TABLE sites (id INTEGER PRIMARY KEY, url TEXT NOT NULL, host TEXT NOT NULL, name TEXT NOT NULL, brand TEXT NOT NULL DEFAULT '',
  competitors TEXT NOT NULL DEFAULT '[]', aliases TEXT NOT NULL DEFAULT '[]', created_at TEXT NOT NULL);
CREATE TABLE crawls (id INTEGER PRIMARY KEY, site_id INTEGER REFERENCES sites(id) ON DELETE CASCADE, start_url TEXT NOT NULL, status TEXT NOT NULL,
  pages_done INTEGER NOT NULL DEFAULT 0, queued INTEGER NOT NULL DEFAULT 0, errors INTEGER NOT NULL DEFAULT 0, score INTEGER,
  started_at TEXT NOT NULL, finished_at TEXT, settings TEXT NOT NULL DEFAULT '{}', error TEXT);
CREATE INDEX crawls_site ON crawls(site_id);
CREATE TABLE pages (id INTEGER PRIMARY KEY, crawl_id INTEGER NOT NULL REFERENCES crawls(id) ON DELETE CASCADE, url TEXT NOT NULL, status INTEGER NOT NULL,
  depth INTEGER NOT NULL, simhash INTEGER NOT NULL DEFAULT 0, data TEXT NOT NULL);
CREATE INDEX pages_crawl ON pages(crawl_id);
CREATE UNIQUE INDEX pages_crawl_url ON pages(crawl_id, url);
CREATE TABLE links (crawl_id INTEGER NOT NULL REFERENCES crawls(id) ON DELETE CASCADE, from_url TEXT NOT NULL, to_url TEXT NOT NULL, nofollow INTEGER NOT NULL, internal INTEGER NOT NULL);
CREATE INDEX links_crawl_to ON links(crawl_id, to_url);
CREATE TABLE findings (id INTEGER PRIMARY KEY, crawl_id INTEGER NOT NULL REFERENCES crawls(id) ON DELETE CASCADE, code TEXT NOT NULL, severity TEXT NOT NULL, url TEXT NOT NULL, data TEXT NOT NULL);
CREATE INDEX findings_crawl ON findings(crawl_id);
CREATE TABLE keywords (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, keyword TEXT NOT NULL, grp TEXT NOT NULL DEFAULT '',
  intent TEXT NOT NULL, is_question INTEGER NOT NULL, volume INTEGER, difficulty REAL, source TEXT NOT NULL, UNIQUE(site_id, keyword));
CREATE TABLE providers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, base_url TEXT NOT NULL, model TEXT NOT NULL, key_sealed TEXT,
  web_search INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL);
CREATE TABLE prompts (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, text TEXT NOT NULL, category TEXT NOT NULL DEFAULT 'general', created_at TEXT NOT NULL);
CREATE TABLE vis_runs (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, status TEXT NOT NULL, total INTEGER NOT NULL, done INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL, finished_at TEXT, settings TEXT NOT NULL DEFAULT '{}');
CREATE TABLE ai_responses (id INTEGER PRIMARY KEY, run_id INTEGER NOT NULL REFERENCES vis_runs(id) ON DELETE CASCADE, prompt_id INTEGER, prompt TEXT NOT NULL, provider TEXT NOT NULL, model TEXT NOT NULL,
  sample INTEGER NOT NULL, text TEXT NOT NULL DEFAULT '', error TEXT, latency_ms INTEGER NOT NULL DEFAULT 0, citations TEXT NOT NULL DEFAULT '[]', mentions TEXT NOT NULL DEFAULT '[]',
  brand_mentioned INTEGER NOT NULL DEFAULT 0, brand_cited INTEGER NOT NULL DEFAULT 0, raw TEXT, created_at TEXT NOT NULL);
CREATE INDEX ai_responses_run ON ai_responses(run_id);
CREATE TABLE mcp_servers (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, transport TEXT NOT NULL, command TEXT, args TEXT NOT NULL DEFAULT '[]', url TEXT,
  headers TEXT NOT NULL DEFAULT '{}', expose INTEGER NOT NULL DEFAULT 0, last_status TEXT, tool_count INTEGER, tools TEXT NOT NULL DEFAULT '[]');
CREATE TABLE mcp_log (id INTEGER PRIMARY KEY, direction TEXT NOT NULL, server TEXT NOT NULL, tool TEXT NOT NULL, ok INTEGER NOT NULL, ms INTEGER NOT NULL, at TEXT NOT NULL, summary TEXT NOT NULL);
CREATE TABLE automations (id INTEGER PRIMARY KEY, name TEXT NOT NULL, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, steps TEXT NOT NULL, every_hours INTEGER NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1, provider_ids TEXT NOT NULL DEFAULT '[]', next_run_at TEXT NOT NULL, last_run_at TEXT, last_status TEXT);
CREATE TABLE automation_runs (id INTEGER PRIMARY KEY, automation_id INTEGER NOT NULL REFERENCES automations(id) ON DELETE CASCADE, status TEXT NOT NULL, started_at TEXT NOT NULL,
  finished_at TEXT, log TEXT NOT NULL DEFAULT '[]');
"#,
r#"
CREATE TABLE integrations (name TEXT PRIMARY KEY, data_sealed TEXT NOT NULL, meta TEXT NOT NULL DEFAULT '{}', updated_at TEXT NOT NULL);
CREATE TABLE cwv_results (id INTEGER PRIMARY KEY, site_id INTEGER REFERENCES sites(id) ON DELETE CASCADE, url TEXT NOT NULL, strategy TEXT NOT NULL, source TEXT NOT NULL,
  data TEXT NOT NULL, created_at TEXT NOT NULL);
CREATE INDEX cwv_site ON cwv_results(site_id, url);
CREATE TABLE rank_checks (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, keyword TEXT NOT NULL, provider TEXT NOT NULL,
  location TEXT NOT NULL DEFAULT '', device TEXT NOT NULL DEFAULT 'desktop', position INTEGER, url TEXT, features TEXT NOT NULL DEFAULT '[]', top TEXT NOT NULL DEFAULT '[]',
  error TEXT, checked_at TEXT NOT NULL);
CREATE INDEX rank_site_kw ON rank_checks(site_id, keyword, checked_at);
ALTER TABLE sites ADD COLUMN links TEXT NOT NULL DEFAULT '{}';
ALTER TABLE keywords ADD COLUMN cpc REAL;
ALTER TABLE keywords ADD COLUMN data_updated_at TEXT;
"#,
r#"
CREATE TABLE content_docs (id INTEGER PRIMARY KEY, site_id INTEGER REFERENCES sites(id) ON DELETE CASCADE, kind TEXT NOT NULL, title TEXT NOT NULL, keyword TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL, meta TEXT NOT NULL DEFAULT '{}', status TEXT NOT NULL DEFAULT 'draft', created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE content_versions (id INTEGER PRIMARY KEY, doc_id INTEGER NOT NULL REFERENCES content_docs(id) ON DELETE CASCADE, body TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL);
CREATE TABLE backlink_snapshots (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, target TEXT NOT NULL, summary TEXT NOT NULL DEFAULT '{}',
  items TEXT NOT NULL DEFAULT '[]', fetched_at TEXT NOT NULL);
CREATE TABLE link_monitor (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, source_url TEXT NOT NULL, expected_target TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'unchecked', rel TEXT, anchor TEXT, found_url TEXT, http_status INTEGER, last_checked TEXT, last_ok_at TEXT, note TEXT NOT NULL DEFAULT '', UNIQUE(site_id, source_url));
CREATE TABLE cms_connections (site_id INTEGER PRIMARY KEY REFERENCES sites(id) ON DELETE CASCADE, kind TEXT NOT NULL, base_url TEXT NOT NULL, data_sealed TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE cms_changes (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, kind TEXT NOT NULL, item_type TEXT NOT NULL, item_id TEXT NOT NULL,
  item_title TEXT NOT NULL DEFAULT '', item_url TEXT, field TEXT NOT NULL, before_value TEXT, after_value TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', proposed_by TEXT NOT NULL DEFAULT 'user',
  status TEXT NOT NULL DEFAULT 'proposed', error TEXT, created_at TEXT NOT NULL, published_at TEXT, rolled_back_at TEXT);
"#,
r#"
CREATE TABLE clients (id INTEGER PRIMARY KEY, name TEXT NOT NULL, contact TEXT NOT NULL DEFAULT '', site_id INTEGER REFERENCES sites(id) ON DELETE SET NULL,
  hourly_rate REAL NOT NULL DEFAULT 50, currency TEXT NOT NULL DEFAULT 'USD', status TEXT NOT NULL DEFAULT 'active', notes TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL);
CREATE TABLE client_targets (id INTEGER PRIMARY KEY, client_id INTEGER NOT NULL REFERENCES clients(id) ON DELETE CASCADE, keyword TEXT NOT NULL, target_position INTEGER NOT NULL DEFAULT 3,
  engines TEXT NOT NULL DEFAULT '["google"]', baseline_position INTEGER, baseline_at TEXT, created_at TEXT NOT NULL, UNIQUE(client_id, keyword));
CREATE TABLE change_requests (id INTEGER PRIMARY KEY, client_id INTEGER NOT NULL REFERENCES clients(id) ON DELETE CASCADE, title TEXT NOT NULL, description TEXT NOT NULL DEFAULT '',
  priority TEXT NOT NULL DEFAULT 'medium', status TEXT NOT NULL DEFAULT 'open', estimate_hours REAL, actual_hours REAL, source TEXT NOT NULL DEFAULT 'manual',
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL, done_at TEXT);
CREATE TABLE client_log (id INTEGER PRIMARY KEY, client_id INTEGER NOT NULL REFERENCES clients(id) ON DELETE CASCADE, kind TEXT NOT NULL, text TEXT NOT NULL, data TEXT NOT NULL DEFAULT '{}', at TEXT NOT NULL);
CREATE TABLE alerts (id INTEGER PRIMARY KEY, site_id INTEGER REFERENCES sites(id) ON DELETE CASCADE, kind TEXT NOT NULL, severity TEXT NOT NULL, message TEXT NOT NULL,
  data TEXT NOT NULL DEFAULT '{}', created_at TEXT NOT NULL, read_at TEXT);
CREATE INDEX alerts_site ON alerts(site_id, created_at);
CREATE TABLE plugins (id TEXT PRIMARY KEY, manifest TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 0, installed_at TEXT NOT NULL, source TEXT NOT NULL DEFAULT '');
CREATE TABLE plugin_runs (id INTEGER PRIMARY KEY, plugin_id TEXT NOT NULL, workflow TEXT NOT NULL, status TEXT NOT NULL, log TEXT NOT NULL DEFAULT '[]', result TEXT, started_at TEXT NOT NULL, finished_at TEXT);
"#,
r#"
ALTER TABLE crawls ADD COLUMN heartbeat_at TEXT;
CREATE TABLE crawl_frontier (crawl_id INTEGER NOT NULL REFERENCES crawls(id) ON DELETE CASCADE, url TEXT NOT NULL, depth INTEGER NOT NULL);
CREATE INDEX crawl_frontier_crawl ON crawl_frontier(crawl_id);
CREATE TABLE deliveries (id INTEGER PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, target TEXT NOT NULL, data_sealed TEXT NOT NULL DEFAULT '', events TEXT NOT NULL DEFAULT '["alerts","reports"]',
  enabled INTEGER NOT NULL DEFAULT 1, last_status TEXT, last_at TEXT, created_at TEXT NOT NULL);
CREATE TABLE brand_mentions (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, query TEXT NOT NULL, url TEXT NOT NULL, domain TEXT NOT NULL,
  title TEXT NOT NULL DEFAULT '', snippet TEXT NOT NULL DEFAULT '', links_to_site INTEGER, link_checked_at TEXT, provider TEXT NOT NULL, first_seen TEXT NOT NULL, last_seen TEXT NOT NULL,
  UNIQUE(site_id, url));
"#,
r#"
CREATE TABLE locations (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL REFERENCES sites(id) ON DELETE CASCADE, name TEXT NOT NULL, business_type TEXT NOT NULL DEFAULT 'LocalBusiness',
  street TEXT NOT NULL DEFAULT '', city TEXT NOT NULL DEFAULT '', region TEXT NOT NULL DEFAULT '', postal_code TEXT NOT NULL DEFAULT '', country TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '',
  page_url TEXT NOT NULL DEFAULT '', lat REAL, lng REAL, hours TEXT NOT NULL DEFAULT '[]', price_range TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE INDEX locations_site ON locations(site_id);
CREATE TABLE users (id INTEGER PRIMARY KEY, email TEXT NOT NULL UNIQUE COLLATE NOCASE, name TEXT NOT NULL DEFAULT '', role TEXT NOT NULL, pass_hash TEXT NOT NULL,
  created_at TEXT NOT NULL, last_login TEXT, disabled INTEGER NOT NULL DEFAULT 0);
CREATE TABLE user_tokens (token_hash TEXT PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, created_at TEXT NOT NULL, expires_at TEXT NOT NULL);
CREATE TABLE activity (id INTEGER PRIMARY KEY, at TEXT NOT NULL, actor TEXT NOT NULL, method TEXT NOT NULL, path TEXT NOT NULL, status INTEGER NOT NULL, ip TEXT NOT NULL DEFAULT '');
CREATE INDEX activity_at ON activity(at);
"#,
];

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL; PRAGMA busy_timeout=5000;")?;
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, m) in MIGRATIONS.iter().enumerate().skip(v as usize) {
            conn.execute_batch(&format!("BEGIN; {m}; PRAGMA user_version={}; COMMIT;", i + 1))?;
        }
        // Crawls whose process stopped (no heartbeat for 2 minutes) are marked as interrupted. Another HEO
        // process (CLI next to the desktop app) may legitimately be running one, so live crawls are left alone.
        conn.execute("UPDATE crawls SET status='failed', error='HEO stopped while this crawl was running' WHERE status IN ('running','queued','pausing')
            AND COALESCE(heartbeat_at, started_at) < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-2 minutes')", [])?;
        conn.execute("UPDATE vis_runs SET status='failed' WHERE status='running' AND created_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-3 hours')", [])?;
        Ok(Db { conn: Arc::new(Mutex::new(conn)) })
    }

    pub fn memory() -> Result<Db> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        for m in MIGRATIONS { conn.execute_batch(m)?; }
        Ok(Db { conn: Arc::new(Mutex::new(conn)) })
    }

    pub fn exec(&self, sql: &str, p: impl rusqlite::Params) -> Result<usize> { Ok(self.conn.lock().execute(sql, p)?) }

    pub fn insert(&self, sql: &str, p: impl rusqlite::Params) -> Result<i64> {
        let c = self.conn.lock();
        c.execute(sql, p)?;
        Ok(c.last_insert_rowid())
    }

    pub fn count(&self, sql: &str, p: impl rusqlite::Params) -> Result<i64> {
        Ok(self.conn.lock().query_row(sql, p, |r| r.get(0))?)
    }

    pub fn opt_i64(&self, sql: &str, p: impl rusqlite::Params) -> Result<Option<i64>> {
        Ok(self.conn.lock().query_row(sql, p, |r| r.get::<_, Option<i64>>(0)).optional()?.flatten())
    }

    /// Run a query and turn each row into JSON with column names as keys.
    pub fn rows(&self, sql: &str, p: impl rusqlite::Params) -> Result<Vec<serde_json::Map<String, serde_json::Value>>> {
        let c = self.conn.lock();
        let mut st = c.prepare(sql)?;
        let names: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
        let mut out = Vec::new();
        let mut rows = st.query(p)?;
        while let Some(r) = rows.next()? {
            let mut m = serde_json::Map::new();
            for (i, n) in names.iter().enumerate() {
                use rusqlite::types::ValueRef;
                let v = match r.get_ref(i)? {
                    ValueRef::Null => serde_json::Value::Null,
                    ValueRef::Integer(x) => serde_json::json!(x),
                    ValueRef::Real(x) => serde_json::json!(x),
                    ValueRef::Text(t) => serde_json::Value::String(String::from_utf8_lossy(t).to_string()),
                    ValueRef::Blob(_) => serde_json::Value::Null,
                };
                m.insert(n.clone(), v);
            }
            out.push(m);
        }
        Ok(out)
    }

    pub fn row(&self, sql: &str, p: impl rusqlite::Params) -> Result<Option<serde_json::Map<String, serde_json::Value>>> {
        Ok(self.rows(sql, p)?.into_iter().next())
    }
}

/// Parse JSON text columns in place (e.g. competitors '[...]' -> array).
pub fn parse_json_cols(m: &mut serde_json::Map<String, serde_json::Value>, cols: &[&str]) {
    for c in cols {
        if let Some(serde_json::Value::String(s)) = m.get(*c) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(s) { m.insert((*c).to_string(), v); }
        }
    }
}

pub fn bool_cols(m: &mut serde_json::Map<String, serde_json::Value>, cols: &[&str]) {
    for c in cols {
        if let Some(v) = m.get(*c).and_then(|v| v.as_i64()) { m.insert((*c).to_string(), serde_json::Value::Bool(v != 0)); }
    }
}

pub fn _unused() { let _ = params![]; }
