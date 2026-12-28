//! `heo` — the HEO command line. Everything in the app is scriptable from here.
use anyhow::{bail, Context, Result};
use clap::{CommandFactory, Parser, Subcommand};
use heo_engine::{app::App, crawl, mcp};
use serde_json::{json, Value};
use std::io::Write;

#[derive(Parser)]
#[command(name = "heo", version, about = "HEO — HackerEngineOptimization: SEO, AEO and GEO in one Rust platform", long_about = None)]
struct Cli {
    /// Print JSON instead of human-readable output
    #[arg(long, global = true)]
    json: bool,
    /// Only print results (no progress)
    #[arg(short, long, global = true)]
    quiet: bool,
    /// Data folder (default: your OS data folder /HEO, or $HEO_DATA_DIR)
    #[arg(long, global = true, env = "HEO_DATA_DIR")]
    data_dir: Option<std::path::PathBuf>,
    /// Allow private/loopback targets for this command (local dev sites); not saved
    #[arg(long = "local", global = true)]
    local: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create the data folder, database and API token
    Init,
    /// Check the installation
    Doctor,
    /// Show the API/MCP bearer token
    Token,
    /// Run the REST API, web UI and MCP HTTP endpoint
    Serve { #[arg(long, default_value = "127.0.0.1")] bind: String, #[arg(long)] port: Option<u16>, #[arg(long)] open: bool },
    /// Open HEO in its own desktop window
    App,
    /// Manage sites
    #[command(subcommand)] Site(SiteCmd),
    /// Crawl a site and run the technical SEO audit
    Crawl {
        url: String,
        #[arg(long, default_value_t = 500)] max_pages: usize,
        #[arg(long, default_value_t = 10)] depth: usize,
        #[arg(long, default_value_t = 8)] concurrency: usize,
        #[arg(long, default_value_t = 0)] delay_ms: u64,
        /// Ignore robots.txt (only for sites you own)
        #[arg(long)] no_robots: bool,
        /// Allow private/loopback addresses (local dev sites)
        #[arg(long)] allow_private: bool,
        /// Render pages with the installed Edge/Chrome (JavaScript sites; slower)
        #[arg(long)] render_js: bool,
        /// Exit with code 3 if any finding is at or above this severity (CI gate)
        #[arg(long, value_parser = ["critical", "high", "medium", "low"])] fail_on: Option<String>,
    },
    /// List a crawl's findings
    Findings { crawl_id: i64, #[arg(long)] severity: Option<String>, #[arg(long)] code: Option<String> },
    /// Export a crawl report
    Report { crawl_id: i64, #[arg(long, default_value = "html", value_parser = ["html", "md", "json", "csv", "xlsx", "pdf"])] format: String, #[arg(short, long)] output: Option<std::path::PathBuf> },
    /// Audit one page (SEO + AEO + GEO) without a crawl
    Audit { url: String, #[arg(long)] allow_private: bool },
    /// Answer Engine Optimization
    #[command(subcommand)] Aeo(AeoCmd),
    /// Generative Engine Optimization and AI visibility
    #[command(subcommand)] Geo(GeoCmd),
    /// llms.txt tools
    #[command(subcommand)] Llms(LlmsCmd),
    /// Structured data (JSON-LD)
    #[command(subcommand)] Schema(SchemaCmd),
    /// Keywords
    #[command(subcommand)] Keyword(KwCmd),
    /// AI providers (OpenAI, Anthropic, Gemini, Perplexity, OpenRouter, Ollama, any OpenAI-compatible)
    #[command(subcommand)] Provider(ProvCmd),
    /// MCP server and client
    #[command(subcommand)] Mcp(McpCmd),
    /// Scheduled automations
    #[command(subcommand)] Automation(AutoCmd),
    /// Data provider connections (PageSpeed, DataForSEO, SerpApi, Google, Bing)
    #[command(subcommand)] Integration(IntCmd),
    /// Google sign-in for Search Console and GA4
    #[command(subcommand)] Google(GoogleCmd),
    /// Search Console performance for a site
    Gsc { site: i64, #[arg(long, default_value = "query", value_parser = ["query", "page", "date", "country", "device"])] dimension: String, #[arg(long, default_value_t = 28)] days: i64, #[arg(long, default_value_t = 50)] limit: i64 },
    /// GA4 traffic by source with AI assistant referrals
    Ga4 { site: i64, #[arg(long, default_value_t = 28)] days: i64 },
    /// Bing Webmaster queries
    Bing { site: i64 },
    /// Core Web Vitals (PageSpeed Insights or local Lighthouse)
    Cwv { url: String, #[arg(long, default_value = "mobile", value_parser = ["mobile", "desktop"])] strategy: String, #[arg(long, default_value = "auto", value_parser = ["auto", "pagespeed", "lighthouse"])] source: String },
    /// Rank tracking (DataForSEO or SerpApi)
    #[command(subcommand)] Rank(RankCmd),
    /// Compare two crawls of the same site
    Compare { before: i64, after: i64 },
    /// Content studio: analyse and write with AI
    #[command(subcommand)] Content(ContentCmd),
    /// Backlinks (DataForSEO) and the free link monitor
    #[command(subcommand)] Backlinks(BlCmd),
    /// WordPress / Shopify publishing: propose, review, publish, roll back
    #[command(subcommand)] Cms(CmsCmd),
    /// Agent layer: playbooks, setup for OpenCode/Claude, site snapshot, optimization plan
    #[command(subcommand)] Agent(AgentCmd),
    /// Client projects: targets, estimates, change requests, progress
    #[command(subcommand)] Client(ClientCmd),
    /// Alerts from rankings, health score, backlinks and AI visibility
    #[command(subcommand)] Alerts(AlertCmd),
    /// Plugins: install, enable, run workflows
    #[command(subcommand)] Plugin(PluginCmd),
    /// Pause a running crawl (works across HEO processes)
    CrawlPause { id: i64 },
    /// Resume a paused crawl and wait for it to finish
    CrawlResume { id: i64 },
    /// Brand mentions on the web (DataForSEO or SerpApi)
    #[command(subcommand)] Mentions(MentionCmd),
    /// Where alerts and reports are delivered (email, webhooks)
    #[command(subcommand)] Deliver(DeliverCmd),
    /// Local SEO: business locations, LocalBusiness schema, NAP and location-page audit
    #[command(subcommand)] Local(LocalCmd),
    /// Team server: user accounts, roles and the activity log
    #[command(subcommand)] Team(TeamCmd),
    /// Shell completions (bash, zsh, fish, powershell, elvish)
    Completions { shell: clap_complete::Shell },
}

#[derive(Subcommand)]
enum MentionCmd { Scan { #[arg(long)] site: i64, #[arg(long = "query")] queries: Vec<String> }, List { #[arg(long)] site: i64, #[arg(long)] unlinked: bool } }
#[derive(Subcommand)]
enum LocalCmd {
    /// List a site's locations
    List { #[arg(long)] site: i64 },
    /// Add a location: heo local add --site 1 --name "Nimbus Notes HQ" --type Organization --street "1 Example St" --city Springfield --postal 00000 --country US --phone "+1 555 010 0000" --page https://example.com/contact --hours "Mo-Fr 09:00-17:00"
    Add { #[arg(long)] site: i64, #[arg(long)] name: String, #[arg(long = "type")] business_type: Option<String>, #[arg(long)] street: Option<String>, #[arg(long)] city: Option<String>, #[arg(long)] region: Option<String>,
          #[arg(long)] postal: Option<String>, #[arg(long)] country: Option<String>, #[arg(long)] phone: Option<String>, #[arg(long)] page: Option<String>, #[arg(long = "hours")] hours: Vec<String> },
    Remove { id: i64 },
    /// Print LocalBusiness JSON-LD for a location
    Schema { id: i64 },
    /// Check location pages and NAP consistency
    Audit { #[arg(long)] site: i64, #[arg(long, default_value_t = 30)] max_pages: usize },
}
#[derive(Subcommand)]
enum TeamCmd {
    Users,
    /// Add a user; the password is read from --password-env so it never lands in shell history
    AddUser { #[arg(long)] email: String, #[arg(long, default_value = "viewer", value_parser = ["admin", "editor", "viewer"])] role: String, #[arg(long)] name: Option<String>, #[arg(long)] password_env: String },
    SetRole { id: i64, #[arg(value_parser = ["admin", "editor", "viewer"])] role: String },
    Disable { id: i64 },
    Enable { id: i64 },
    RemoveUser { id: i64 },
    /// Recent changes made through the server (who, what, when)
    Activity { #[arg(long, default_value_t = 50)] limit: i64 },
}
#[derive(Subcommand)]
enum DeliverCmd {
    List,
    /// Webhook (Slack, Discord, Teams or generic JSON): heo deliver add-webhook --name Team --url-env SLACK_WEBHOOK --format slack
    AddWebhook { #[arg(long)] name: String, #[arg(long)] url_env: String, #[arg(long, default_value = "generic", value_parser = ["generic", "slack", "discord", "teams"])] format: String },
    /// Email through your own SMTP server; the password is read from --password-env
    AddEmail { #[arg(long)] name: String, #[arg(long)] to: String, #[arg(long)] smtp_host: String, #[arg(long, default_value_t = 587)] smtp_port: u16, #[arg(long)] username: Option<String>, #[arg(long)] password_env: Option<String>, #[arg(long)] from: Option<String>, #[arg(long, default_value = "starttls", value_parser = ["starttls", "tls", "none"])] tls: String },
    Test { id: i64 },
    Remove { id: i64 },
    /// Send the site report to every destination subscribed to reports
    Send { #[arg(long)] site: i64 },
}

#[derive(Subcommand)]
enum AgentCmd {
    Playbooks,
    /// Print a playbook (system, full_site_optimization, ai_search, client_delivery, content_and_pr, publishing_safety)
    Playbook { #[arg(default_value = "system")] name: String },
    /// Print (or write with --dir) AGENTS.md and MCP config for OpenCode / Claude
    Setup { #[arg(long)] dir: Option<std::path::PathBuf> },
    Snapshot { #[arg(long)] site: i64 },
    Plan { #[arg(long)] site: i64 },
}
#[derive(Subcommand)]
enum ClientCmd {
    Add { name: String, #[arg(long)] url: Option<String>, #[arg(long)] site: Option<i64>, #[arg(long)] rate: Option<f64>, #[arg(long)] currency: Option<String>, #[arg(long)] contact: Option<String> },
    List,
    Show { id: i64 },
    /// Add target keywords
    Targets { id: i64, keywords: Vec<String>, #[arg(long, default_value_t = 3)] position: i64 },
    Estimate { id: i64, #[arg(long)] rate: Option<f64>, #[arg(long)] months: Option<i64>, #[arg(long)] monthly_hours: Option<f64> },
    Opportunities { id: i64 },
    Progress { id: i64 },
    /// Save the HTML progress report
    Report { id: i64, #[arg(short, long)] output: std::path::PathBuf },
    /// Add a change request
    Request { id: i64, title: String, #[arg(long, default_value = "")] description: String, #[arg(long, default_value = "medium")] priority: String, #[arg(long)] hours: Option<f64> },
    /// Set a change request's status (open, in_progress, done, cancelled)
    RequestStatus { request_id: i64, status: String, #[arg(long)] hours: Option<f64> },
    /// Create change requests from the optimization plan
    FromPlan { id: i64, #[arg(long, default_value_t = 10)] max: usize },
}
#[derive(Subcommand)]
enum AlertCmd { Check { #[arg(long)] site: i64 }, List { #[arg(long)] site: Option<i64>, #[arg(long)] unread: bool } }
#[derive(Subcommand)]
enum PluginCmd {
    /// Install from plugin.json or a .zip (installs disabled)
    Install { file: std::path::PathBuf },
    List,
    Enable { id: String },
    Disable { id: String },
    Remove { id: String },
    /// Run a workflow: heo plugin run local-seo audit-location --input url=https://...
    Run { id: String, workflow: String, #[arg(long = "input")] inputs: Vec<String> },
}

#[derive(Subcommand)]
enum ContentCmd {
    /// Analyse a URL or a Markdown/text file (use --file) for a keyword
    Analyze { target: String, #[arg(long)] keyword: Option<String>, #[arg(long)] site: Option<i64>, #[arg(long)] file: bool },
    /// Write with AI: brief, outline, draft, rewrite, metadata, faq (saved as a draft document)
    Write { kind: String, #[arg(long)] provider: i64, #[arg(long)] site: Option<i64>, #[arg(long)] keyword: Option<String>,
            /// File with the brief/outline or text to rewrite
            #[arg(long)] source: Option<std::path::PathBuf>, #[arg(long)] instruction: Option<String>, #[arg(long)] url: Option<String>, #[arg(short, long)] output: Option<std::path::PathBuf> },
    List { #[arg(long)] site: Option<i64> },
    Show { id: i64 },
    /// Convert a Markdown file to HTML
    Html { file: std::path::PathBuf },
}
#[derive(Subcommand)]
enum BlCmd {
    /// Fetch backlinks from DataForSEO (paid) and record new/lost
    Refresh { #[arg(long)] site: i64 },
    Show { #[arg(long)] site: i64, #[arg(long, default_value_t = 30)] limit: usize },
    Gap { #[arg(long)] site: i64, #[arg(long = "competitor")] competitors: Vec<String> },
    /// Add pages that link to you (URLs or a CSV with --csv)
    MonitorAdd { #[arg(long)] site: i64, urls: Vec<String>, #[arg(long)] csv: Option<std::path::PathBuf> },
    /// Check monitored links now
    MonitorCheck { #[arg(long)] site: i64 },
}
#[derive(Subcommand)]
enum CmsCmd {
    /// heo cms connect --site 1 --kind wordpress --url https://blog.example --user me --secret-env WP_APP_PASSWORD
    Connect { #[arg(long)] site: i64, #[arg(long, value_parser = ["wordpress", "shopify", "ghost", "webflow"])] kind: String, #[arg(long)] url: String, #[arg(long)] user: Option<String>,
              /// Environment variable holding the application password / access token
              #[arg(long)] secret_env: String },
    Test { #[arg(long)] site: i64 },
    Items { #[arg(long)] site: i64, #[arg(long = "type", default_value = "post")] ty: String, #[arg(long)] search: Option<String> },
    /// Propose a field change (nothing is published). Value from --value or --file.
    Propose { #[arg(long)] site: i64, #[arg(long = "type", default_value = "post")] ty: String, #[arg(long)] item: Option<String>, #[arg(long)] field: String,
              #[arg(long)] value: Option<String>, #[arg(long)] file: Option<std::path::PathBuf>, #[arg(long)] title: Option<String>, #[arg(long)] note: Option<String> },
    Changes { #[arg(long)] site: i64, #[arg(long)] status: Option<String> },
    /// Show the before/after diff of a change
    Diff { id: i64 },
    /// Publish a change to the live site (needs --yes)
    Publish { id: i64, #[arg(long)] yes: bool, #[arg(long)] force: bool },
    Reject { id: i64 },
    /// Put the previous value back (needs --yes)
    Rollback { id: i64, #[arg(long)] yes: bool },
}

#[derive(Subcommand)]
enum IntCmd {
    List,
    /// e.g. heo integration set dataforseo --field login=me@x.test --field password=...  (or --field-env password=DFS_PASS)
    Set { name: String, #[arg(long = "field")] fields: Vec<String>, #[arg(long = "field-env")] field_env: Vec<String> },
    Test { name: String },
    Remove { name: String },
}
#[derive(Subcommand)]
enum GoogleCmd {
    /// Open Google sign-in in your browser and save the connection
    Connect,
    /// Search Console properties you can read
    Sites,
    /// GA4 properties you can read
    Properties,
}
#[derive(Subcommand)]
enum RankCmd {
    Check { #[arg(long)] site: i64, #[arg(long = "keyword")] keywords: Vec<String>, #[arg(long, default_value = "United States")] location: String, #[arg(long, default_value = "en")] language: String,
            #[arg(long, default_value = "desktop", value_parser = ["desktop", "mobile"])] device: String, #[arg(long, value_parser = ["dataforseo", "serpapi"])] provider: Option<String> },
    Show { #[arg(long)] site: i64 },
    Competitors { #[arg(long)] site: i64 },
}
#[derive(Subcommand)]
enum SiteCmd {
    Add { url: String, #[arg(long)] name: Option<String>, #[arg(long)] brand: Option<String>, #[arg(long, value_delimiter = ',')] competitors: Vec<String>, #[arg(long, value_delimiter = ',')] aliases: Vec<String> },
    List,
    Remove { id: i64, #[arg(long)] yes: bool },
    /// Link a site to its Search Console property, GA4 property and Bing site
    Link { id: i64, #[arg(long)] gsc: Option<String>, #[arg(long)] ga4: Option<String>, #[arg(long)] bing: Option<String> },
}
#[derive(Subcommand)]
enum AeoCmd { /// AEO audit of a page
    Audit { url: String } }
#[derive(Subcommand)]
enum GeoCmd {
    /// GEO readiness of a page
    Audit { url: String },
    /// Which AI crawlers robots.txt allows, plus llms.txt presence
    Access { url: String },
    /// Prompt research
    #[command(subcommand)] Prompts(PromptCmd),
    /// AI visibility runs
    #[command(subcommand)] Visibility(VisCmd),
}
#[derive(Subcommand)]
enum PromptCmd {
    Generate { #[arg(long)] site: i64, #[arg(long)] category: String, #[arg(long, value_delimiter = ',')] topics: Vec<String>, #[arg(long)] location: Option<String> },
    Add { #[arg(long)] site: i64, #[arg(long, default_value = "general")] category: String, texts: Vec<String> },
    List { #[arg(long)] site: i64 },
}
#[derive(Subcommand)]
enum VisCmd {
    Run { #[arg(long)] site: i64, #[arg(long = "provider", required = true)] providers: Vec<i64>, #[arg(long, default_value_t = 1)] samples: i64 },
    Show { run_id: i64, #[arg(long)] answers: bool },
}
#[derive(Subcommand)]
enum LlmsCmd {
    Generate { #[arg(long)] site: Option<i64>, #[arg(long)] url: Option<String>, #[arg(long)] full: bool, #[arg(short, long)] output: Option<std::path::PathBuf> },
    Validate { target: String },
}
#[derive(Subcommand)]
enum SchemaCmd {
    Types,
    /// e.g. heo schema generate --type Organization --field name=Acme --field url=https://acme.test --field sameAs=https://x.com/acme
    Generate { #[arg(long = "type")] ty: String, #[arg(long = "field")] fields: Vec<String> },
    Validate { target: String },
}
#[derive(Subcommand)]
enum KwCmd {
    Add { #[arg(long)] site: i64, #[arg(long, default_value = "")] group: String, keywords: Vec<String> },
    Import { #[arg(long)] site: i64, file: std::path::PathBuf },
    List { #[arg(long)] site: i64 },
    Cluster { #[arg(long)] site: i64 },
    Cannibalization { #[arg(long)] site: i64 },
    /// Fill search volume, CPC and difficulty from DataForSEO
    Data { #[arg(long)] site: i64, #[arg(long, default_value = "United States")] location: String, #[arg(long, default_value = "en")] language: String },
}
#[derive(Subcommand)]
enum ProvCmd {
    Presets,
    Add { #[arg(long)] kind: String, #[arg(long)] name: Option<String>, #[arg(long)] model: Option<String>, #[arg(long)] base_url: Option<String>,
          /// Name of an environment variable holding the key (safer than --key)
          #[arg(long)] key_env: Option<String>, #[arg(long)] key: Option<String>, #[arg(long)] web_search: bool },
    List,
    Test { id: i64 },
    Remove { id: i64 },
}
#[derive(Subcommand)]
enum McpCmd {
    /// Serve HEO over MCP (stdio by default; http starts the full server)
    Serve { #[arg(long, default_value = "stdio", value_parser = ["stdio", "http"])] transport: String, #[arg(long)] port: Option<u16> },
    /// HEO's own tool catalog
    Tools,
    /// Register an external MCP server: --command for stdio, --url for HTTP
    Add { name: String, #[arg(long)] command: Option<String>, #[arg(long, allow_hyphen_values = true, num_args = 0..)] args: Vec<String>, #[arg(long)] url: Option<String>, #[arg(long = "header")] headers: Vec<String>, #[arg(long)] expose: bool },
    List,
    /// Connect to an external server and list its tools
    Connect { name: String },
    /// Call a tool on an external server
    Call { name: String, tool: String, #[arg(long, default_value = "{}")] args: String },
    Remove { name: String },
    /// Show copy-paste config for Claude Desktop / OpenCode
    Config,
}
#[derive(Subcommand)]
enum AutoCmd {
    Add { #[arg(long)] site: i64, #[arg(long)] name: Option<String>, #[arg(long, value_delimiter = ',', required = true)] steps: Vec<String>, #[arg(long, default_value_t = 24)] every_hours: i64, #[arg(long = "provider")] providers: Vec<i64> },
    List,
    Run { id: i64, /// Wait for it to finish
        #[arg(long)] wait: bool },
    Runs { id: i64 },
    Remove { id: i64 },
}

fn out(cli: &Cli, v: &Value, human: impl FnOnce(&Value)) {
    if cli.json { println!("{}", serde_json::to_string_pretty(v).unwrap_or_default()); } else { human(v); }
}

fn sev_icon(s: &str) -> &'static str { match s { "critical" => "‼", "high" => "▲", "medium" => "●", "low" => "○", _ => "·" } }

fn print_findings(v: &Value) {
    let s = &v["summary"];
    println!("critical {}  high {}  medium {}  low {}  info {}", s["critical"], s["high"], s["medium"], s["low"], s["info"]);
    for f in v["items"].as_array().cloned().unwrap_or_default() {
        println!("{} [{}] {} — {}\n    {}", sev_icon(f["severity"].as_str().unwrap_or("")), f["severity"].as_str().unwrap_or(""), f["title"].as_str().unwrap_or(""), f["url"].as_str().unwrap_or(""), f["evidence"].as_str().unwrap_or(""));
    }
}

fn read_target(t: &str) -> Result<(Option<String>, Option<String>)> {
    if t.starts_with("http://") || t.starts_with("https://") { return Ok((Some(t.to_string()), None)); }
    let p = std::path::Path::new(t);
    if p.exists() { return Ok((None, Some(std::fs::read_to_string(p)?))); }
    Ok((Some(t.to_string()), None))
}

#[tokio::main]
async fn main() {
    #[cfg(unix)]
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL); }
    let cli = Cli::parse();
    if let Cmd::Completions { shell } = &cli.cmd { clap_complete::generate(*shell, &mut Cli::command(), "heo", &mut std::io::stdout()); return; }
    let code = match run(&cli).await { Ok(c) => c, Err(e) => { if cli.json { println!("{}", json!({"error": e.to_string()})); } else { eprintln!("error: {e:#}"); } 1 } };
    std::process::exit(code);
}

async fn run(cli: &Cli) -> Result<i32> {
    let dir = cli.data_dir.clone().unwrap_or_else(heo_engine::config::default_data_dir);
    let app = App::open(dir.clone()).with_context(|| format!("opening data folder {}", dir.display()))?;
    if cli.local { app.config.write().allow_private_default = true; }
    match &cli.cmd {
        Cmd::Completions { .. } => {}
        Cmd::Init => out(cli, &json!({"data_dir": dir.display().to_string(), "db": dir.join("heo.db").display().to_string(), "ok": true}), |v| println!("HEO is ready.\nData folder: {}\nDatabase:    {}\nNext: heo site add https://your-site.test  or  heo app", v["data_dir"].as_str().unwrap_or(""), v["db"].as_str().unwrap_or(""))),
        Cmd::Token => { let t = app.config.read().api_token.clone(); out(cli, &json!({"token": t}), |v| println!("{}", v["token"].as_str().unwrap_or(""))); }
        Cmd::Doctor => {
            let mut checks = vec![json!({"check":"data folder writable","ok": std::fs::write(dir.join(".probe"), b"ok").is_ok()})];
            let _ = std::fs::remove_file(dir.join(".probe"));
            checks.push(json!({"check":"database","ok": app.db.count("SELECT COUNT(*) FROM sites", []).is_ok()}));
            let net_ok = heo_engine::net::api_client(10).get("https://www.example.com/").send().await.is_ok();
            checks.push(json!({"check":"internet (https)","ok": net_ok}));
            checks.push(json!({"check":"AI providers configured","ok": app.db.count("SELECT COUNT(*) FROM providers", []).unwrap_or(0) > 0, "note":"optional: needed only for AI visibility runs"}));
            out(cli, &json!(checks), |v| for c in v.as_array().unwrap() { println!("{} {}{}", if c["ok"] == true { "✔" } else { "✘" }, c["check"].as_str().unwrap_or(""), c["note"].as_str().map(|n| format!("  ({n})")).unwrap_or_default()); });
        }
        Cmd::Serve { bind, port, open } => {
            let port = port.unwrap_or(app.config.read().api_port);
            let addr: std::net::SocketAddr = format!("{bind}:{port}").parse().context("bad --bind/--port")?;
            if !addr.ip().is_loopback() { eprintln!("warning: listening on {addr}. Anyone who can reach this address and has the token can use HEO; put TLS (a reverse proxy) in front for remote use."); }
            eprintln!("HEO API + UI on http://{addr}/  ·  MCP endpoint http://{addr}/mcp  ·  token: heo token");
            if *open { let _ = open::that(format!("http://{addr}/")); }
            heo::server::serve(app, addr).await?;
        }
        Cmd::App => heo::desktop::run(app).await?,
        Cmd::Site(c) => match c {
            SiteCmd::Add { url, name, brand, competitors, aliases } => { let v = app.create_site(&json!({"url": url, "name": name, "brand": brand, "competitors": competitors, "aliases": aliases}))?; out(cli, &v, |v| println!("Added site #{} {}", v["id"], v["url"].as_str().unwrap_or(""))); }
            SiteCmd::List => { let v = json!(app.list_sites()?); out(cli, &v, |v| for s in v.as_array().unwrap() { println!("#{:<4} {:<40} brand: {:<20} last score: {}", s["id"], s["url"].as_str().unwrap_or(""), s["brand"].as_str().unwrap_or(""), s["last_score"]); }); }
            SiteCmd::Link { id, gsc, ga4, bing } => out(cli, &app.set_site_links(*id, &json!({"gsc_property": gsc, "ga4_property": ga4, "bing_site": bing}))?, |v| println!("Site #{id} links: {v}")),
            SiteCmd::Remove { id, yes } => { if !yes { bail!("this deletes the site and all its data; add --yes to confirm"); } out(cli, &app.delete_site(*id)?, |_| println!("Removed site #{id}")); }
        },
        Cmd::Crawl { url, max_pages, depth, concurrency, delay_ms, no_robots, allow_private, render_js, fail_on } => {
            let id = app.create_crawl(&json!({"url": url, "max_pages": max_pages, "max_depth": depth, "concurrency": concurrency, "delay_ms": delay_ms, "respect_robots": !no_robots, "allow_private": *allow_private || cli.local, "render_js": render_js}))?;
            let mut rx = app.events.subscribe();
            let quiet = cli.quiet || cli.json;
            let h = tokio::spawn(crawl::run(app.clone(), id));
            if !quiet {
                loop {
                    tokio::select! {
                        ev = rx.recv() => if let Ok(ev) = ev { if ev["kind"] == "crawl_progress" { eprint!("\r  crawling… {} pages done, {} queued, {} errors   ", ev["pages_done"], ev["queued"], ev["errors"]); let _ = std::io::stderr().flush(); } },
                        _ = tokio::time::sleep(std::time::Duration::from_millis(300)) => if h.is_finished() { break },
                    }
                }
                eprintln!();
            }
            h.await??;
            let c = app.get_crawl(id)?;
            let f = app.findings(id, None, None)?;
            let v = json!({"crawl": c, "findings": f});
            out(cli, &v, |v| {
                println!("Crawl #{} of {} — {} · {} pages · HEO health score {}/100 (not a Google metric)", v["crawl"]["id"], v["crawl"]["start_url"].as_str().unwrap_or(""), v["crawl"]["status"].as_str().unwrap_or(""), v["crawl"]["pages_done"], v["crawl"]["score"]);
                print_findings(&v["findings"]);
                println!("\nReport: heo report {} --format html -o report.html", v["crawl"]["id"]);
            });
            if let Some(t) = fail_on {
                let rank = heo_engine::findings::severity_rank(t);
                if f["items"].as_array().map(|a| a.iter().any(|x| heo_engine::findings::severity_rank(x["severity"].as_str().unwrap_or("info")) <= rank)).unwrap_or(false) { return Ok(3); }
            }
        }
        Cmd::Findings { crawl_id, severity, code } => out(cli, &app.findings(*crawl_id, severity.as_deref(), code.as_deref())?, print_findings),
        Cmd::Report { crawl_id, format, output } => {
            let (_, name, body) = app.report_any(*crawl_id, format).await?;
            match output { Some(p) => { std::fs::write(p, &body)?; if !cli.quiet { eprintln!("Saved {}", p.display()); } } None if matches!(format.as_str(), "html" | "xlsx" | "pdf") => { std::fs::write(&name, &body)?; eprintln!("Saved {name}"); } None => { std::io::stdout().write_all(&body)?; } }
        }
        Cmd::Audit { url, allow_private } => {
            let v = app.analyze_page(url, Some(*allow_private || cli.local)).await?;
            out(cli, &v, |v| {
                println!("{} — HTTP {} in {} ms", v["url"].as_str().unwrap_or(""), v["status"], v["load_ms"]);
                println!("SEO {}/100 · AEO {}/100 · GEO {}/100 (HEO scores)", v["seo"]["score"], v["aeo"]["score"], v["geo"]["score"]);
                let mut all: Vec<Value> = v["seo"]["findings"].as_array().cloned().unwrap_or_default();
                all.extend(v["aeo"]["findings"].as_array().cloned().unwrap_or_default());
                all.extend(v["geo"]["findings"].as_array().cloned().unwrap_or_default());
                for f in all { println!("{} [{}] {}: {}", sev_icon(f["severity"].as_str().unwrap_or("")), f["category"].as_str().unwrap_or(""), f["title"].as_str().unwrap_or(""), f["evidence"].as_str().unwrap_or("")); }
            });
        }
        Cmd::Aeo(AeoCmd::Audit { url }) => out(cli, &app.aeo_audit(url).await?, |v| {
            println!("AEO score {}/100 · {} question headings · FAQ schema: {} · readability {} ({})", v["score"], v["questions"].as_array().map(|a| a.len()).unwrap_or(0), v["has_faq_schema"], v["readability"]["flesch"], v["readability"]["grade_label"].as_str().unwrap_or(""));
            for q in v["questions"].as_array().cloned().unwrap_or_default() { println!("  ? {}  ({} words)", q["question"].as_str().unwrap_or(""), q["answer_words"]); }
            for f in v["findings"].as_array().cloned().unwrap_or_default() { println!("{} {}: {}", sev_icon(f["severity"].as_str().unwrap_or("")), f["title"].as_str().unwrap_or(""), f["evidence"].as_str().unwrap_or("")); }
            if !v["faq_jsonld"].is_null() { println!("\nFAQPage JSON-LD built from the page:\n{}", serde_json::to_string_pretty(&v["faq_jsonld"]).unwrap_or_default()); }
        }),
        Cmd::Geo(g) => match g {
            GeoCmd::Audit { url } => out(cli, &app.geo_readiness(url).await?, |v| {
                println!("GEO readiness {}/100 (HEO score)", v["score"]);
                for s in v["signals"].as_array().cloned().unwrap_or_default() { println!("  {} {:<46} {}", if s["ok"] == true { "✔" } else { "✘" }, s["name"].as_str().unwrap_or(""), s["detail"].as_str().unwrap_or("")); }
            }),
            GeoCmd::Access { url } => out(cli, &app.ai_access(url).await?, |v| {
                println!("robots.txt: {} · llms.txt: {} · llms-full.txt: {}", v["robots_found"], v["llms_txt_found"], v["llms_full_found"]);
                for b in v["bots"].as_array().cloned().unwrap_or_default() { println!("  {} {:<22} {:<12} {:<9} {}", if b["allowed"] == true { "✔" } else { "✘" }, b["bot"].as_str().unwrap_or(""), b["owner"].as_str().unwrap_or(""), b["purpose"].as_str().unwrap_or(""), b["rule"].as_str().unwrap_or("")); }
            }),
            GeoCmd::Prompts(p) => match p {
                PromptCmd::Generate { site, category, topics, location } => out(cli, &app.generate_prompts(&json!({"site_id": site, "category": category, "topics": topics, "location": location}))?, |v| for s in v["suggestions"].as_array().unwrap() { println!("{}", s.as_str().unwrap_or("")); }),
                PromptCmd::Add { site, category, texts } => { let v = json!(app.create_prompts(&json!({"site_id": site, "category": category, "texts": texts}))?); out(cli, &v, |v| println!("{} prompts saved for site #{site}", v.as_array().map(|a| a.len()).unwrap_or(0))); }
                PromptCmd::List { site } => { let v = json!(app.list_prompts(*site)?); out(cli, &v, |v| for p in v.as_array().unwrap() { println!("#{:<4} [{}] {}", p["id"], p["category"].as_str().unwrap_or(""), p["text"].as_str().unwrap_or("")); }); }
            },
            GeoCmd::Visibility(vc) => match vc {
                VisCmd::Run { site, providers, samples } => {
                    let r = app.start_visibility(&json!({"site_id": site, "provider_ids": providers, "samples": samples}))?;
                    let id = r["id"].as_i64().unwrap_or(0);
                    loop {
                        let cur = app.get_run(id, false)?;
                        if !cli.quiet && !cli.json { eprint!("\r  asking AI providers… {}/{}   ", cur["done"], cur["total"]); }
                        if cur["status"] != "running" { break; }
                        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                    }
                    if !cli.quiet && !cli.json { eprintln!(); }
                    print_run(cli, &app.get_run(id, true)?, false);
                }
                VisCmd::Show { run_id, answers } => print_run(cli, &app.get_run(*run_id, true)?, *answers),
            },
        },
        Cmd::Llms(l) => match l {
            LlmsCmd::Generate { site, url, full, output } => {
                let v = app.llms_generate(&json!({"site_id": site, "url": url, "full": full})).await?;
                let txt = v["llms_txt"].as_str().unwrap_or("").to_string();
                match output {
                    Some(p) => { std::fs::write(p, &txt)?; if let Some(f) = v["llms_full_txt"].as_str() { std::fs::write(p.with_file_name("llms-full.txt"), f)?; } eprintln!("Saved {} ({} pages)", p.display(), v["pages_used"]); }
                    None => if cli.json { println!("{}", serde_json::to_string_pretty(&v)?) } else { print!("{txt}") },
                }
            }
            LlmsCmd::Validate { target } => {
                let (u, t) = read_target(target)?;
                out(cli, &app.llms_validate(&json!({"url": u, "text": t})).await?, |v| {
                    println!("{}", if v["valid"] == true { "✔ valid llms.txt" } else { "✘ not valid" });
                    for e in v["errors"].as_array().cloned().unwrap_or_default() { println!("  error: {}", e.as_str().unwrap_or("")); }
                    for w in v["warnings"].as_array().cloned().unwrap_or_default() { println!("  warning: {}", w.as_str().unwrap_or("")); }
                    for s in v["sections"].as_array().cloned().unwrap_or_default() { println!("  ## {} ({} links)", s["name"].as_str().unwrap_or(""), s["links"]); }
                });
            }
        },
        Cmd::Schema(s) => match s {
            SchemaCmd::Types => out(cli, &app.schema_types(), |v| for t in v.as_array().unwrap() { println!("{:<20} required: {}", t["type"].as_str().unwrap_or(""), t["required"]); }),
            SchemaCmd::Generate { ty, fields } => {
                let mut m = serde_json::Map::new();
                for f in fields { let (k, v) = f.split_once('=').ok_or_else(|| anyhow::anyhow!("--field must be key=value"))?; m.insert(k.to_string(), serde_json::from_str(v).unwrap_or(json!(v))); }
                out(cli, &app.schema_generate(&json!({"type": ty, "fields": m}))?, |v| { println!("{}", v["script_tag"].as_str().unwrap_or("")); for w in v["warnings"].as_array().cloned().unwrap_or_default() { eprintln!("note: {}", w.as_str().unwrap_or("")); } });
            }
            SchemaCmd::Validate { target } => {
                let (u, t) = read_target(target)?;
                out(cli, &app.schema_validate(&json!({"url": u, "jsonld": t})).await?, |v| {
                    let items = v["items"].as_array().cloned().unwrap_or_default();
                    if items.is_empty() { println!("No structured data found."); }
                    for i in items { println!("{} {}", if i["errors"].as_array().map(|e| e.is_empty()).unwrap_or(true) { "✔" } else { "✘" }, i["type"]); for e in i["errors"].as_array().cloned().unwrap_or_default() { println!("   error: {}", e.as_str().unwrap_or("")); } for w in i["warnings"].as_array().cloned().unwrap_or_default() { println!("   note: {}", w.as_str().unwrap_or("")); } }
                });
            }
        },
        Cmd::Keyword(k) => match k {
            KwCmd::Add { site, group, keywords } => { let v = json!(app.create_keywords(&json!({"site_id": site, "keywords": keywords, "group": group}))?); out(cli, &v, |v| println!("{} keywords on site #{site}", v.as_array().map(|a| a.len()).unwrap_or(0))); }
            KwCmd::Import { site, file } => out(cli, &app.import_keywords(&json!({"site_id": site, "csv": std::fs::read_to_string(file)?}))?, |v| println!("Imported {} keywords", v["imported"])),
            KwCmd::List { site } => { let v = json!(app.list_keywords(*site)?); out(cli, &v, |v| for k in v.as_array().unwrap() { println!("{:<45} {:<14} {}{}", k["keyword"].as_str().unwrap_or(""), k["intent"].as_str().unwrap_or(""), if k["is_question"] == true { "question " } else { "" }, k["volume"].as_i64().map(|x| format!("vol {x}")).unwrap_or_else(|| "vol — (no data provider)".into())); }); }
            KwCmd::Cluster { site } => out(cli, &app.cluster_keywords(*site)?, |v| for c in v["clusters"].as_array().unwrap() { println!("■ {} ({})", c["label"].as_str().unwrap_or(""), c["keywords"].as_array().map(|a| a.len()).unwrap_or(0)); for k in c["keywords"].as_array().unwrap() { println!("    {}", k.as_str().unwrap_or("")); } }),
            KwCmd::Data { site, location, language } => out(cli, &app.keyword_data(&json!({"site_id": site, "location": location, "language": language})).await?, |v| println!("Updated {} keywords from {}", v["updated"], v["source"].as_str().unwrap_or(""))),
            KwCmd::Cannibalization { site } => out(cli, &app.cannibalization(*site)?, |v| { let a = v.as_array().cloned().unwrap_or_default(); if a.is_empty() { println!("No cannibalization found in the latest crawl."); } for c in a { println!("{}\n    {}", c["keyword"].as_str().unwrap_or(""), c["pages"].as_array().unwrap().iter().filter_map(|p| p.as_str()).collect::<Vec<_>>().join("\n    ")); } }),
        },
        Cmd::Provider(p) => match p {
            ProvCmd::Presets => out(cli, &app.presets(), |v| for p in v.as_array().unwrap() { println!("{:<18} kind={:<18} model={:<26} {}", p["name"].as_str().unwrap_or(""), p["kind"].as_str().unwrap_or(""), p["default_model"].as_str().unwrap_or(""), p["base_url"].as_str().unwrap_or("")); }),
            ProvCmd::Add { kind, name, model, base_url, key_env, key, web_search } => {
                let k = match (key_env, key) { (Some(e), _) => Some(std::env::var(e).with_context(|| format!("environment variable {e} is not set"))?), (None, Some(k)) => Some(k.clone()), _ => None };
                let v = app.create_provider(&json!({"kind": kind, "name": name, "model": model, "base_url": base_url, "api_key": k, "web_search": web_search}))?;
                out(cli, &v, |v| println!("Added provider #{} {} ({}), key stored encrypted: {}", v["id"], v["name"].as_str().unwrap_or(""), v["model"].as_str().unwrap_or(""), v["has_key"]));
            }
            ProvCmd::List => { let v = json!(app.list_providers()?); out(cli, &v, |v| for p in v.as_array().unwrap() { println!("#{:<3} {:<20} {:<18} {:<26} key: {} web search: {}", p["id"], p["name"].as_str().unwrap_or(""), p["kind"].as_str().unwrap_or(""), p["model"].as_str().unwrap_or(""), p["has_key"], p["web_search"]); }); }
            ProvCmd::Test { id } => out(cli, &app.test_provider(*id).await?, |v| if v["ok"] == true { println!("✔ {} ms: {}", v["latency_ms"], v["sample"].as_str().unwrap_or("")) } else { println!("✘ {}", v["error"].as_str().unwrap_or("")) }),
            ProvCmd::Remove { id } => out(cli, &app.delete_provider(*id)?, |_| println!("Removed provider #{id}")),
        },
        Cmd::Mcp(m) => match m {
            McpCmd::Serve { transport, port } => {
                if transport == "stdio" { mcp::server::serve_stdio(app).await?; }
                else { let port = port.unwrap_or(app.config.read().api_port); let addr: std::net::SocketAddr = format!("127.0.0.1:{port}").parse()?; eprintln!("MCP Streamable HTTP on http://{addr}/mcp (Authorization: Bearer <heo token>)"); heo::server::serve(app, addr).await?; }
            }
            McpCmd::Tools => out(cli, &mcp::tools::catalog(), |v| for t in v.as_array().unwrap() { println!("{:<30} {}{}", t["name"].as_str().unwrap_or(""), if t["read_only"] == true { "" } else { "[writes] " }, t["description"].as_str().unwrap_or("")); }),
            McpCmd::Add { name, command, args, url, headers, expose } => {
                let mut h = serde_json::Map::new();
                for x in headers { if let Some((k, v)) = x.split_once(':') { h.insert(k.trim().into(), json!(v.trim())); } }
                let tr = if url.is_some() { "http" } else { "stdio" };
                out(cli, &app.create_mcp_server(&json!({"name": name, "transport": tr, "command": command, "args": args, "url": url, "headers": h, "expose": expose}))?, |v| println!("Registered MCP server #{} {} ({})", v["id"], v["name"].as_str().unwrap_or(""), v["transport"].as_str().unwrap_or("")));
            }
            McpCmd::List => { let v = json!(app.list_mcp_servers()?); out(cli, &v, |v| for s in v.as_array().unwrap() { println!("#{:<3} {:<20} {:<6} tools: {:<5} exposed: {:<5} {}", s["id"], s["name"].as_str().unwrap_or(""), s["transport"].as_str().unwrap_or(""), s["tool_count"], s["expose"], s["last_status"].as_str().unwrap_or("")); }); }
            McpCmd::Connect { name } => { let id = mcp_id(&app, name)?; out(cli, &app.connect_mcp_server(id).await?, |v| { if v["ok"] != true { println!("✘ {}", v["error"].as_str().unwrap_or("")); return; } println!("✔ connected to {} (protocol {})", v["server_info"]["name"].as_str().unwrap_or(""), v["protocol_version"].as_str().unwrap_or("")); for t in v["tools"].as_array().unwrap() { println!("  {:<30} {}", t["name"].as_str().unwrap_or(""), t["description"].as_str().unwrap_or("").chars().take(90).collect::<String>()); } }); }
            McpCmd::Call { name, tool, args } => { let id = mcp_id(&app, name)?; let a: Value = serde_json::from_str(args).context("--args must be JSON")?; let v = app.call_mcp_tool(id, tool, &a).await?; println!("{}", serde_json::to_string_pretty(&v)?); if v["ok"] != true { return Ok(1); } }
            McpCmd::Remove { name } => { let id = mcp_id(&app, name)?; out(cli, &app.delete_mcp_server(id).await?, |_| println!("Removed {name}")); }
            McpCmd::Config => {
                let exe = std::env::current_exe()?.display().to_string();
                let v = json!({"claude_desktop": {"mcpServers": {"heo": {"command": exe, "args": ["mcp", "serve"]}}}, "opencode": {"mcp": {"heo": {"type": "local", "command": [exe, "mcp", "serve"], "enabled": true}}}, "http": {"url": format!("http://127.0.0.1:{}/mcp", app.config.read().api_port), "header": "Authorization: Bearer <heo token>"}});
                println!("{}", serde_json::to_string_pretty(&v)?);
            }
        },
        Cmd::Integration(i) => match i {
            IntCmd::List => { let v = json!(app.list_integrations()?); out(cli, &v, |v| for i in v.as_array().unwrap() { println!("{} {:<16} {:<36} {}", if i["connected"] == true { "✔" } else { "·" }, i["name"].as_str().unwrap_or(""), i["title"].as_str().unwrap_or(""), i["gives"].as_str().unwrap_or("")); }); }
            IntCmd::Set { name, fields, field_env } => {
                let mut m = serde_json::Map::new();
                for f in fields { let (k, v) = f.split_once('=').ok_or_else(|| anyhow::anyhow!("--field must be key=value"))?; m.insert(k.into(), json!(v)); }
                for f in field_env { let (k, e) = f.split_once('=').ok_or_else(|| anyhow::anyhow!("--field-env must be key=ENV_VAR"))?; m.insert(k.into(), json!(std::env::var(e).with_context(|| format!("environment variable {e} is not set"))?)); }
                out(cli, &app.set_integration(name, &Value::Object(m))?, |v| println!("Saved {} (stored encrypted). Configured: {}", v["title"].as_str().unwrap_or(""), v["configured"]));
            }
            IntCmd::Test { name } => { let v = app.test_integration(name).await?; out(cli, &v, |v| println!("{} {}", if v["ok"] == true { "✔" } else { "✘" }, v["message"].as_str().unwrap_or(""))); if v["ok"] != true { return Ok(1); } }
            IntCmd::Remove { name } => out(cli, &app.delete_integration(name)?, |_| println!("Removed {name}")),
        },
        Cmd::Google(g) => match g {
            GoogleCmd::Connect => {
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
                let port = listener.local_addr()?.port();
                let auth = app.google_auth_url(&format!("http://127.0.0.1:{port}/oauth/google/callback"))?;
                let u = auth["auth_url"].as_str().unwrap_or("").to_string();
                eprintln!("Opening Google sign-in in your browser. If it does not open, visit:\n{u}");
                let _ = open::that(&u);
                let (mut sock, _) = tokio::time::timeout(std::time::Duration::from_secs(300), listener.accept()).await.context("timed out waiting for Google sign-in")??;
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = vec![0u8; 8192]; let n = sock.read(&mut buf).await?;
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("");
                let q: std::collections::HashMap<String, String> = url::Url::parse(&format!("http://x{path}"))?.query_pairs().into_owned().collect();
                let res = match q.get("error") { Some(e) => Err(anyhow::anyhow!("Google sign-in was cancelled: {e}")), None => app.google_finish(q.get("code").map(|s| s.as_str()).unwrap_or(""), q.get("state").map(|s| s.as_str()).unwrap_or("")).await };
                let msg = if res.is_ok() { "Google is connected. You can close this tab and go back to HEO." } else { "Google sign-in failed. Go back to the terminal for details." };
                let _ = sock.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html><body style=\"font:16px system-ui;text-align:center;padding-top:20vh\"><h2>{msg}</h2></body>").as_bytes()).await;
                res?;
                println!("✔ Google connected. Next: heo google sites  →  heo site link <id> --gsc <property>");
            }
            GoogleCmd::Sites => out(cli, &heo_engine::google::gsc_sites(&app).await?, |v| for s in v.as_array().unwrap() { println!("{:<50} {}", s["property"].as_str().unwrap_or(""), s["permission"].as_str().unwrap_or("")); }),
            GoogleCmd::Properties => out(cli, &app.ga4_properties().await?, |v| for p in v.as_array().unwrap() { println!("{:<22} {:<40} {}", p["property"].as_str().unwrap_or(""), p["name"].as_str().unwrap_or(""), p["account"].as_str().unwrap_or("")); }),
        },
        Cmd::Gsc { site, dimension, days, limit } => out(cli, &app.gsc_performance(&json!({"site_id": site, "dimension": dimension, "days": days, "limit": limit})).await?, |v| {
            let t = &v["totals"]; let p = &v["previous_totals"];
            println!("{} · {} to {} (vs {} to {})", v["property"].as_str().unwrap_or(""), v["start"].as_str().unwrap_or(""), v["end"].as_str().unwrap_or(""), v["previous"]["start"].as_str().unwrap_or(""), v["previous"]["end"].as_str().unwrap_or(""));
            println!("Clicks {} (was {}) · Impressions {} (was {}) · CTR {:.2}% · Avg position {:.1}", t["clicks"], p["clicks"], t["impressions"], p["impressions"], t["ctr"].as_f64().unwrap_or(0.0) * 100.0, t["position"].as_f64().unwrap_or(0.0));
            for r in v["rows"].as_array().cloned().unwrap_or_default() { println!("  {:<60} {:>7} clicks {:>9} impr  pos {:>5.1}", r["key"].as_str().unwrap_or("").chars().take(60).collect::<String>(), r["clicks"], r["impressions"], r["position"].as_f64().unwrap_or(0.0)); }
        }),
        Cmd::Ga4 { site, days } => out(cli, &app.ga4_traffic(&json!({"site_id": site, "days": days})).await?, |v| {
            println!("{} sessions in {} days · from AI assistants: {} ({:.1}%)", v["sessions"], v["days"], v["ai_sessions"], v["ai_share"].as_f64().unwrap_or(0.0) * 100.0);
            for a in v["ai_by_assistant"].as_array().cloned().unwrap_or_default() { println!("  {:<14} {}", a["assistant"].as_str().unwrap_or(""), a["sessions"]); }
            println!("Top sources:"); for s in v["sources"].as_array().cloned().unwrap_or_default().into_iter().take(15) { println!("  {:<36} {:<10} {:>8}", s["source"].as_str().unwrap_or(""), s["medium"].as_str().unwrap_or(""), s["sessions"]); }
        }),
        Cmd::Bing { site } => out(cli, &app.bing_queries(&json!({"site_id": site})).await?, |v| for r in v["rows"].as_array().cloned().unwrap_or_default().into_iter().take(50) { println!("  {:<60} {:>6} clicks {:>8} impr  pos {}", r["key"].as_str().unwrap_or(""), r["clicks"], r["impressions"], r["position"]); }),
        Cmd::Cwv { url, strategy, source } => out(cli, &app.core_web_vitals(&json!({"url": url, "strategy": strategy, "source": source})).await?, |v| {
            println!("{} · {} · source: {}", v["url"].as_str().unwrap_or(""), v["strategy"].as_str().unwrap_or(""), v["source"].as_str().unwrap_or(""));
            println!("{}", v["field_note"].as_str().unwrap_or(""));
            if let Some(m) = v["field"]["metrics"].as_object() { for (k, x) in m { println!("  {:<5} p75 {:>8} {:<3} {}", k, x["p75"], x["unit"].as_str().unwrap_or(""), x["rating"].as_str().unwrap_or("")); } }
            let l = &v["lab"]; println!("Lab: performance {} · SEO {} · accessibility {} · best practices {} · LCP {} ms · CLS {} · TBT {} ms", l["performance"], l["seo"], l["accessibility"], l["best_practices"], l["lcp_ms"].as_f64().map(|x| x.round()).unwrap_or(0.0), l["cls"], l["tbt_ms"].as_f64().map(|x| x.round()).unwrap_or(0.0));
            for o in v["opportunities"].as_array().cloned().unwrap_or_default() { println!("  → {} (save ~{} ms)", o["title"].as_str().unwrap_or(""), o["savings_ms"].as_f64().map(|x| x.round()).unwrap_or(0.0)); }
        }),
        Cmd::Rank(r) => match r {
            RankCmd::Check { site, keywords, location, language, device, provider } => out(cli, &app.check_ranks(&json!({"site_id": site, "keywords": keywords, "location": location, "language": language, "device": device, "provider": provider})).await?, |v| {
                println!("{} · {} · {}", v["provider"].as_str().unwrap_or(""), v["location"].as_str().unwrap_or(""), v["device"].as_str().unwrap_or(""));
                for r in v["results"].as_array().cloned().unwrap_or_default() {
                    let pos = r["position"].as_i64().map(|p| p.to_string()).unwrap_or_else(|| "—".into());
                    let ch = r["change"].as_i64().map(|c| if c > 0 { format!("▲{c}") } else if c < 0 { format!("▼{}", -c) } else { "=".into() }).unwrap_or_default();
                    println!("  {:<45} {:>4} {:<5} {}{}", r["keyword"].as_str().unwrap_or(""), pos, ch, r["url"].as_str().unwrap_or(""), r["error"].as_str().map(|e| format!(" error: {e}")).unwrap_or_default());
                }
            }),
            RankCmd::Show { site } => out(cli, &app.rank_overview(*site)?, |v| {
                println!("{} keywords · {} ranked · top 3: {} · top 10: {} · avg position {}", v["keywords"], v["ranked"], v["top3"], v["top10"], v["avg_position"]);
                for i in v["items"].as_array().cloned().unwrap_or_default() { println!("  {:<45} {:<8} {:>4} {}", i["keyword"].as_str().unwrap_or(""), i["device"].as_str().unwrap_or(""), i["position"].as_i64().map(|p| p.to_string()).unwrap_or_else(|| "—".into()), i["checked_at"].as_str().unwrap_or("")); }
            }),
            RankCmd::Competitors { site } => out(cli, &app.serp_competitors(*site)?, |v| for c in v["competitors"].as_array().cloned().unwrap_or_default() { println!("  {:<36} shares {:>3} keywords · avg position {}", c["domain"].as_str().unwrap_or(""), c["shared_keywords"], c["avg_position"]); }),
        },
        Cmd::Compare { before, after } => out(cli, &app.compare_crawls(*before, *after)?, |v| {
            println!("Crawl #{} → #{}: score {} → {} ({:+})", v["before"]["id"], v["after"]["id"], v["before"]["score"], v["after"]["score"], v["score_change"].as_i64().unwrap_or(0));
            println!("Fixed: {} · New: {} · Pages added: {} · removed: {} · status changed: {}", v["fixed"].as_array().map(|a| a.len()).unwrap_or(0), v["new"].as_array().map(|a| a.len()).unwrap_or(0), v["pages_added"].as_array().map(|a| a.len()).unwrap_or(0), v["pages_removed"].as_array().map(|a| a.len()).unwrap_or(0), v["status_changed"].as_array().map(|a| a.len()).unwrap_or(0));
            for f in v["new"].as_array().cloned().unwrap_or_default().into_iter().take(30) { println!("  + [{}] {} — {}", f["severity"].as_str().unwrap_or(""), f["title"].as_str().unwrap_or(""), f["url"].as_str().unwrap_or("")); }
            for f in v["fixed"].as_array().cloned().unwrap_or_default().into_iter().take(30) { println!("  ✓ [{}] {} — {}", f["severity"].as_str().unwrap_or(""), f["title"].as_str().unwrap_or(""), f["url"].as_str().unwrap_or("")); }
        }),
        Cmd::Content(c) => match c {
            ContentCmd::Analyze { target, keyword, site, file } => {
                let b = if *file { json!({"text": std::fs::read_to_string(target)?, "keyword": keyword, "site_id": site}) } else { json!({"url": target, "keyword": keyword, "site_id": site}) };
                out(cli, &app.content_analyze(&b).await?, |v| {
                    println!("Content score {} / 100 ({}) · {} words · Flesch {}", v["score"], v["score_note"].as_str().unwrap_or(""), v["word_count"], v["readability"]["flesch"]);
                    if !v["keyword"].is_null() { let k = &v["keyword"]; println!("Keyword \"{}\": {} times ({}%), title {} · H1 {} · first 100 words {}", k["keyword"].as_str().unwrap_or(""), k["occurrences"], k["density_pct"], k["in_title"], k["in_h1"], k["in_first_100_words"]); }
                    for f in v["findings"].as_array().cloned().unwrap_or_default() { println!("  {} {}", sev_icon(f["severity"].as_str().unwrap_or("")), f["text"].as_str().unwrap_or("")); }
                    let miss: Vec<String> = v["related_keywords"].as_array().cloned().unwrap_or_default().iter().filter(|r| r["covered"] == false).filter_map(|r| r["keyword"].as_str().map(String::from)).collect();
                    if !miss.is_empty() { println!("Related keywords not covered: {}", miss.join(", ")); }
                    for l in v["internal_link_suggestions"].as_array().cloned().unwrap_or_default() { println!("  link → {} (anchor: {})", l["url"].as_str().unwrap_or(""), l["suggested_anchor"].as_str().unwrap_or("")); }
                })
            }
            ContentCmd::Write { kind, provider, site, keyword, source, instruction, url, output } => {
                let src = match source { Some(p) => Some(std::fs::read_to_string(p)?), None => None };
                let v = app.content_generate(&json!({"kind": kind, "provider_id": provider, "site_id": site, "keyword": keyword, "source_text": src, "instruction": instruction, "url": url})).await?;
                if let Some(o) = output { std::fs::write(o, v["body"].as_str().unwrap_or(""))?; }
                out(cli, &v, |v| { println!("{}\n\n— saved as document #{} · {} · {}", v["body"].as_str().unwrap_or(""), v["id"], v["meta"]["provider"].as_str().unwrap_or(""), v["review_note"].as_str().unwrap_or("")); })
            }
            ContentCmd::List { site } => { let v = json!(app.list_docs(*site)?); out(cli, &v, |v| for d in v.as_array().unwrap() { println!("#{:<4} {:<9} {:<50} {} chars · {}", d["id"], d["kind"].as_str().unwrap_or(""), d["title"].as_str().unwrap_or(""), d["chars"], d["updated_at"].as_str().unwrap_or("")); }); }
            ContentCmd::Show { id } => out(cli, &app.get_doc(*id)?, |v| println!("{}", v["body"].as_str().unwrap_or(""))),
            ContentCmd::Html { file } => { let h = heo_engine::content::markdown_to_html(&std::fs::read_to_string(file)?); out(cli, &json!({"html": h}), |v| print!("{}", v["html"].as_str().unwrap_or(""))); }
        },
        Cmd::Backlinks(b) => match b {
            BlCmd::Refresh { site } => out(cli, &app.backlinks_refresh(&json!({"site_id": site})).await?, |v| {
                let s = &v["summary"]; println!("{} · backlinks {} · referring domains {} · broken {} · source: {}", v["target"].as_str().unwrap_or(""), s["backlinks"], s["referring_domains"], s["broken_backlinks"], v["source"].as_str().unwrap_or(""));
                if !v["new_since_last"].is_null() { println!("New since last refresh: {} · lost: {}", v["new_since_last"], v["lost_since_last"]); }
            }),
            BlCmd::Show { site, limit } => out(cli, &app.backlinks_overview(*site)?, |v| {
                if v["has_data"] != true { println!("No backlink data yet. Run `heo backlinks refresh --site {site}` (needs DataForSEO)."); return; }
                println!("Fetched {} · {}", v["fetched_at"].as_str().unwrap_or(""), v["source"].as_str().unwrap_or(""));
                for l in v["backlinks"].as_array().cloned().unwrap_or_default().into_iter().take(*limit) { println!("  {} → {} [{}] {}", l["url_from"].as_str().unwrap_or(""), l["url_to"].as_str().unwrap_or(""), l["anchor"].as_str().unwrap_or(""), if l["dofollow"] == true { "" } else { "nofollow" }); }
                let r = v["reclaim"].as_array().map(|a| a.len()).unwrap_or(0); if r > 0 { println!("{r} backlinks point at broken pages (reclaim with redirects)."); }
            }),
            BlCmd::Gap { site, competitors } => out(cli, &app.backlink_gap(&json!({"site_id": site, "competitors": competitors})).await?, |v| for o in v["opportunities"].as_array().cloned().unwrap_or_default() { println!("  {:<40} rank {:<5} links to {}", o["domain"].as_str().unwrap_or(""), o["rank"], o["links_to"]); }),
            BlCmd::MonitorAdd { site, urls, csv } => { let c = match csv { Some(p) => Some(std::fs::read_to_string(p)?), None => None }; out(cli, &app.link_monitor_add(&json!({"site_id": site, "urls": if c.is_some() { Value::Null } else { json!(urls) }, "csv": c}))?, |v| println!("Added {} pages to the link monitor", v["added"])); }
            BlCmd::MonitorCheck { site } => out(cli, &app.link_monitor_check(*site).await?, |v| {
                println!("live {} · missing {} · errors {}", v["live"], v["missing"], v["errors"]);
                for i in v["items"].as_array().cloned().unwrap_or_default() { println!("  {:<8} {} {}", i["status"].as_str().unwrap_or(""), i["source_url"].as_str().unwrap_or(""), i["rel"].as_str().unwrap_or("")); }
            }),
        },
        Cmd::Cms(c) => match c {
            CmsCmd::Connect { site, kind, url, user, secret_env } => {
                let secret = std::env::var(secret_env).map_err(|_| anyhow::anyhow!("environment variable {secret_env} is not set"))?;
                out(cli, &app.cms_connect(&json!({"site_id": site, "kind": kind, "base_url": url, "username": user, "app_password": secret, "access_token": secret}))?, |v| println!("Connected {} at {}", v["kind"].as_str().unwrap_or(""), v["base_url"].as_str().unwrap_or("")))
            }
            CmsCmd::Test { site } => out(cli, &app.cms_test(*site).await?, |v| println!("{}", v["message"].as_str().unwrap_or(""))),
            CmsCmd::Items { site, ty, search } => out(cli, &app.cms_items(*site, ty, search.as_deref()).await?, |v| for i in v["items"].as_array().cloned().unwrap_or_default() { println!("  {:<12} {:<9} {:<50} {}", i["id"].as_str().unwrap_or(""), i["status"].as_str().unwrap_or(""), i["title"].as_str().unwrap_or(""), i["url"].as_str().unwrap_or("")); }),
            CmsCmd::Propose { site, ty, item, field, value, file, title, note } => {
                let val = match (value, file) { (Some(v), _) => v.clone(), (None, Some(f)) => std::fs::read_to_string(f)?, _ => anyhow::bail!("give --value or --file") };
                out(cli, &app.cms_propose(&json!({"site_id": site, "item_type": ty, "item_id": item, "field": field, "value": val, "title": title, "note": note, "proposed_by": "cli"})).await?, |v| println!("Change #{} proposed (not published). Review: heo cms diff {}  ·  publish: heo cms publish {} --yes", v["id"], v["id"], v["id"]))
            }
            CmsCmd::Changes { site, status } => { let v = json!(app.cms_changes(*site, status.as_deref())?); out(cli, &v, |v| for c in v.as_array().unwrap() { println!("#{:<4} {:<11} {:<8} {:<16} {} {}", c["id"], c["status"].as_str().unwrap_or(""), c["item_type"].as_str().unwrap_or(""), c["field"].as_str().unwrap_or(""), c["item_title"].as_str().unwrap_or(""), c["error"].as_str().map(|e| format!("({e})")).unwrap_or_default()); }); }
            CmsCmd::Diff { id } => out(cli, &app.cms_change(*id)?, |v| { println!("#{} {} · {} · {}", v["id"], v["item_title"].as_str().unwrap_or(""), v["field"].as_str().unwrap_or(""), v["status"].as_str().unwrap_or("")); for l in v["diff"].as_array().cloned().unwrap_or_default() { println!("{} {}", l["tag"].as_str().unwrap_or(" "), l["text"].as_str().unwrap_or("")); } }),
            CmsCmd::Publish { id, yes, force } => { if !*yes { anyhow::bail!("publishing changes your live website; review `heo cms diff {id}` and run again with --yes"); } out(cli, &app.cms_publish(*id, *force).await?, |v| println!("Published change #{} at {}", v["id"], v["published_at"].as_str().unwrap_or(""))) }
            CmsCmd::Reject { id } => out(cli, &app.cms_reject(*id)?, |_| println!("Rejected change #{id}")),
            CmsCmd::Rollback { id, yes } => { if !*yes { anyhow::bail!("rollback writes the old value to your live website; run again with --yes"); } out(cli, &app.cms_rollback(*id).await?, |_| println!("Rolled back change #{id}")) }
        },
        Cmd::Agent(a) => match a {
            AgentCmd::Playbooks => { let v = json!(app.playbooks()); out(cli, &v, |v| for p in v.as_array().unwrap() { println!("{:<28} {}", p["name"].as_str().unwrap_or(""), p["description"].as_str().unwrap_or("")); }); }
            AgentCmd::Playbook { name } => { let t = app.playbook(name)?; out(cli, &json!({"name": name, "text": t}), |v| println!("{}", v["text"].as_str().unwrap_or(""))); }
            AgentCmd::Setup { dir } => {
                let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "heo".into());
                let v = app.agent_setup(&exe)?;
                if let Some(d) = dir {
                    std::fs::create_dir_all(d)?;
                    std::fs::write(d.join("AGENTS.md"), v["agents_md"].as_str().unwrap_or(""))?;
                    let oc = d.join("opencode.json");
                    if oc.exists() { eprintln!("{} exists; not overwritten. Add this to its \"mcp\" section:\n{}", oc.display(), serde_json::to_string_pretty(&v["opencode"]["mcp"]).unwrap_or_default()); }
                    else { std::fs::write(&oc, serde_json::to_string_pretty(&v["opencode"]).unwrap_or_default())?; }
                    out(cli, &json!({"written": d}), |_| println!("Wrote AGENTS.md and opencode.json to {}. Claude Code: {}", d.display(), v["claude_code"].as_str().unwrap_or("")));
                } else { out(cli, &v, |v| { println!("# OpenCode (opencode.json)\n{}\n\n# Claude Desktop\n{}\n\n# Claude Code\n{}\n\nUse --dir to write AGENTS.md too.", serde_json::to_string_pretty(&v["opencode"]).unwrap_or_default(), serde_json::to_string_pretty(&v["claude_desktop"]).unwrap_or_default(), v["claude_code"].as_str().unwrap_or("")); }); }
            }
            AgentCmd::Snapshot { site } => out(cli, &app.site_snapshot(*site)?, |v| { println!("{}", serde_json::to_string_pretty(v).unwrap_or_default()); }),
            AgentCmd::Plan { site } => out(cli, &app.optimization_plan(*site)?, |v| {
                println!("Optimization plan · total effort ≈ {} h (estimate)", v["total_effort_hours_estimate"]);
                for (i, a) in v["actions"].as_array().cloned().unwrap_or_default().iter().enumerate() { println!("{:>2}. [{:>3}] {:<12} {} (~{} h)", i + 1, a["priority"], a["area"].as_str().unwrap_or(""), a["title"].as_str().unwrap_or(""), a["effort_hours_estimate"]); }
                println!("{}", v["note"].as_str().unwrap_or(""));
            }),
        },
        Cmd::Client(c) => match c {
            ClientCmd::Add { name, url, site, rate, currency, contact } => out(cli, &app.create_client(&json!({"name": name, "url": url, "site_id": site, "hourly_rate": rate, "currency": currency, "contact": contact}))?, |v| println!("Client #{} {} (site #{})", v["id"], v["name"].as_str().unwrap_or(""), v["site_id"])),
            ClientCmd::List => { let v = json!(app.list_clients()?); out(cli, &v, |v| for c in v.as_array().unwrap() { println!("#{:<4} {:<30} {:<40} targets {} · open requests {}", c["id"], c["name"].as_str().unwrap_or(""), c["site_url"].as_str().unwrap_or(""), c["targets"], c["open_requests"]); }); }
            ClientCmd::Show { id } => out(cli, &app.client(*id)?, |v| {
                println!("{} · {} · {} {}/h", v["name"].as_str().unwrap_or(""), v["site_url"].as_str().unwrap_or(""), v["currency"].as_str().unwrap_or(""), v["hourly_rate"]);
                for t in v["targets"].as_array().cloned().unwrap_or_default() { println!("  {:<40} start {:<4} now {:<4} target {}", t["keyword"].as_str().unwrap_or(""), t["baseline_position"], t["current_position"], t["target_position"]); }
                for r in v["change_requests"].as_array().cloned().unwrap_or_default() { println!("  #{:<4} {:<11} {:<7} {}", r["id"], r["status"].as_str().unwrap_or(""), r["priority"].as_str().unwrap_or(""), r["title"].as_str().unwrap_or("")); }
            }),
            ClientCmd::Targets { id, keywords, position } => out(cli, &app.client_add_targets(&json!({"client_id": id, "keywords": keywords, "target_position": position}))?, |v| println!("Added {} targets", v["added"])),
            ClientCmd::Estimate { id, rate, months, monthly_hours } => out(cli, &app.client_estimate(&json!({"client_id": id, "hourly_rate": rate, "months": months, "monthly_hours": monthly_hours}))?, |v| {
                for l in v["lines"].as_array().cloned().unwrap_or_default() { println!("  {:<50} {:>6} h", l["item"].as_str().unwrap_or(""), l["hours"]); }
                let c = v["currency"].as_str().unwrap_or("");
                println!("One-off: {} h · {c} {} – {}", v["one_off"]["hours"], v["one_off"]["price_low"], v["one_off"]["price_high"]);
                println!("Retainer: {} h/month · {c} {}/month for {} months", v["retainer"]["hours_per_month"], v["retainer"]["price_per_month"], v["retainer"]["months"]);
                println!("{}", v["label"].as_str().unwrap_or(""));
            }),
            ClientCmd::Opportunities { id } => out(cli, &app.client_opportunities(*id)?, |v| { for i in v["items"].as_array().cloned().unwrap_or_default() { println!("  {:>3}  {:<40} now {:<4} target {}", i["opportunity_score"], i["keyword"].as_str().unwrap_or(""), i["current_position"], i["target_position"]); } println!("{}", v["label"].as_str().unwrap_or("")); }),
            ClientCmd::Progress { id } => out(cli, &app.client_progress(*id)?, |v| println!("{}: {}/{} keywords improved, {}/{} at target, {} changes done", v["client"].as_str().unwrap_or(""), v["targets_improved"], v["targets_total"], v["targets_reached"], v["targets_total"], v["change_requests"]["done"])),
            ClientCmd::Report { id, output } => { std::fs::write(output, app.client_report_html(*id)?)?; out(cli, &json!({"written": output}), |_| println!("Saved {}", output.display())); }
            ClientCmd::Request { id, title, description, priority, hours } => out(cli, &app.add_change_request(&json!({"client_id": id, "title": title, "description": description, "priority": priority, "estimate_hours": hours}))?, |v| println!("Change request #{} added", v["id"])),
            ClientCmd::RequestStatus { request_id, status, hours } => out(cli, &app.update_change_request(*request_id, &json!({"status": status, "actual_hours": hours}))?, |v| println!("#{} is now {}", v["id"], v["status"].as_str().unwrap_or(""))),
            ClientCmd::FromPlan { id, max } => out(cli, &app.change_requests_from_plan(*id, *max)?, |v| println!("Created {} change requests from the plan", v["created"])),
        },
        Cmd::Alerts(a) => match a {
            AlertCmd::Check { site } => out(cli, &app.check_alerts(*site)?, |v| { let n = v["new_alerts"].as_array().cloned().unwrap_or_default(); println!("{} new alerts", n.len()); for a in n { println!("  [{}] {}", a["severity"].as_str().unwrap_or(""), a["message"].as_str().unwrap_or("")); } }),
            AlertCmd::List { site, unread } => { let v = json!(app.list_alerts(*site, *unread)?); out(cli, &v, |v| for a in v.as_array().unwrap() { println!("{} [{}] {} — {}", a["created_at"].as_str().unwrap_or(""), a["severity"].as_str().unwrap_or(""), a["site_name"].as_str().unwrap_or(""), a["message"].as_str().unwrap_or("")); }); }
        },
        Cmd::Plugin(p) => match p {
            PluginCmd::Install { file } => {
                let bytes = std::fs::read(file)?;
                let b = if file.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false) { use base64::Engine; json!({"zip_base64": base64::engine::general_purpose::STANDARD.encode(&bytes), "source": "cli"}) } else { json!({"manifest": String::from_utf8_lossy(&bytes), "source": "cli"}) };
                out(cli, &app.install_plugin(&b)?, |v| { println!("Installed {} {} (disabled). Enable with: heo plugin enable {}", v["name"].as_str().unwrap_or(""), v["version"].as_str().unwrap_or(""), v["id"].as_str().unwrap_or("")); for w in v["warnings"].as_array().cloned().unwrap_or_default() { println!("  ! {}", w.as_str().unwrap_or("")); } })
            }
            PluginCmd::List => { let v = json!(app.list_plugins()?); out(cli, &v, |v| for p in v.as_array().unwrap() { println!("{:<24} {:<8} {:<9} {}", p["id"].as_str().unwrap_or(""), p["version"].as_str().unwrap_or(""), if p["enabled"] == true { "enabled" } else { "disabled" }, p["description"].as_str().unwrap_or("")); }); }
            PluginCmd::Enable { id } => out(cli, &app.set_plugin_enabled(id, true).await?, |_| println!("Enabled {id}")),
            PluginCmd::Disable { id } => out(cli, &app.set_plugin_enabled(id, false).await?, |_| println!("Disabled {id}")),
            PluginCmd::Remove { id } => out(cli, &app.uninstall_plugin(id).await?, |_| println!("Removed {id}")),
            PluginCmd::Run { id, workflow, inputs } => {
                let mut m = serde_json::Map::new();
                for kv in inputs { let (k, v) = kv.split_once('=').ok_or_else(|| anyhow::anyhow!("--input must be key=value"))?; m.insert(k.into(), serde_json::from_str(v).unwrap_or(json!(v))); }
                out(cli, &app.run_workflow(id, workflow, &Value::Object(m)).await?, |v| println!("{}", serde_json::to_string_pretty(&v["result"]).unwrap_or_default()))
            }
        },
        Cmd::CrawlPause { id } => out(cli, &app.pause_crawl(*id)?, |_| println!("Pausing crawl #{id}; the unfetched URLs are saved. Resume with: heo crawl-resume {id}")),
        Cmd::CrawlResume { id } => {
            app.resume_crawl(*id)?;
            loop { tokio::time::sleep(std::time::Duration::from_millis(600)).await; let c = app.get_crawl(*id)?; let st = c["status"].as_str().unwrap_or("").to_string(); if !cli.quiet && !cli.json { eprint!("\r{} pages · {} queued   ", c["pages_done"], c["queued"]); } if st != "running" && st != "pausing" { out(cli, &c, |c| println!("\nCrawl #{} {} · {} pages · score {}", c["id"], c["status"].as_str().unwrap_or(""), c["pages_done"], c["score"])); break; } }
        }
        Cmd::Mentions(m) => match m {
            MentionCmd::Scan { site, queries } => out(cli, &app.scan_mentions(&json!({"site_id": site, "queries": queries})).await?, |v| println!("{} results · {} new mentions · {} pages checked for a link ({})", v["results_seen"], v["new_mentions"], v["links_checked"], v["source"].as_str().unwrap_or(""))),
            MentionCmd::List { site, unlinked } => out(cli, &app.list_mentions(*site, *unlinked)?, |v| { println!("{} mentions · {} link to you · {} do not", v["total"], v["linked"], v["unlinked"]); for i in v["items"].as_array().cloned().unwrap_or_default().iter().take(50) { println!("  {:<8} {}", match i["links_to_site"].as_bool() { Some(true) => "linked", Some(false) => "UNLINKED", None => "?" }, i["url"].as_str().unwrap_or("")); } }),
        },
        Cmd::Local(l) => match l {
            LocalCmd::List { site } => out(cli, &app.list_locations(*site)?, |v| for l in v.as_array().cloned().unwrap_or_default() { println!("#{:<3} {:<28} {:<16} {:<18} {}", l["id"], l["name"].as_str().unwrap_or(""), l["city"].as_str().unwrap_or(""), l["phone"].as_str().unwrap_or(""), l["page_url"].as_str().unwrap_or("")); }),
            LocalCmd::Add { site, name, business_type, street, city, region, postal, country, phone, page, hours } => {
                let mut hs = vec![];
                for h in hours { let (days, t) = h.split_once(' ').ok_or_else(|| anyhow::anyhow!("--hours looks like \"Mo-Fr 09:00-17:00\""))?; let (o, c) = t.split_once('-').ok_or_else(|| anyhow::anyhow!("--hours looks like \"Mo-Fr 09:00-17:00\""))?; hs.push(json!({"days": days, "opens": o, "closes": c})); }
                out(cli, &app.add_location(&json!({"site_id": site, "name": name, "business_type": business_type, "street": street, "city": city, "region": region, "postal_code": postal, "country": country, "phone": phone, "page_url": page, "hours": hs}))?, |v| println!("Added location #{} {}", v["id"], v["name"].as_str().unwrap_or("")))
            }
            LocalCmd::Remove { id } => out(cli, &app.delete_location(*id)?, |_| println!("Removed")),
            LocalCmd::Schema { id } => out(cli, &app.location_schema(*id)?, |v| { println!("{}", v["html"].as_str().unwrap_or("")); if let Some(m) = v["missing_recommended"].as_array().filter(|m| !m.is_empty()) { eprintln!("Missing recommended: {}", m.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")); } }),
            LocalCmd::Audit { site, max_pages } => out(cli, &app.local_audit(*site, *max_pages).await?, |v| {
                println!("Local SEO score {} ({} of {} checks) · {} pages scanned", v["score"], v["checks_passed"], v["checks_total"], v["pages_scanned"]);
                for l in v["locations"].as_array().cloned().unwrap_or_default() {
                    println!("\n{}", l["location"]["name"].as_str().unwrap_or(""));
                    for c in l["checks"].as_array().cloned().unwrap_or_default() { println!("  {} {:<36} {}", match c["ok"].as_bool() { Some(true) => "✔", Some(false) => "✘", None => "·" }, c["label"].as_str().unwrap_or(""), c["detail"].as_str().unwrap_or("")); }
                }
                let n = &v["nap"];
                println!("\nNAP consistency: {}", if n["consistent"] == true { "consistent" } else { "problems found" });
                for p in n["unknown_phones"].as_array().cloned().unwrap_or_default() { println!("  phone {} on {} page(s) matches no location", p["phone_digits"].as_str().unwrap_or(""), p["page_count"]); }
                for p in n["schema_conflicts"].as_array().cloned().unwrap_or_default() { println!("  schema phone {} on {}", p["telephone"].as_str().unwrap_or(""), p["url"].as_str().unwrap_or("")); }
                println!("\n{}", v["score_note"].as_str().unwrap_or(""));
            }),
        },
        Cmd::Team(t) => match t {
            TeamCmd::Users => out(cli, &app.list_users()?, |v| for u in v.as_array().cloned().unwrap_or_default() { println!("#{:<3} {:<32} {:<7} {}{}", u["id"], u["email"].as_str().unwrap_or(""), u["role"].as_str().unwrap_or(""), u["last_login"].as_str().map(|s| format!("last sign-in {s}")).unwrap_or_else(|| "never signed in".into()), if u["disabled"] == 1 { " · DISABLED" } else { "" }); }),
            TeamCmd::AddUser { email, role, name, password_env } => { let pw = std::env::var(password_env).map_err(|_| anyhow::anyhow!("environment variable {password_env} is not set"))?; out(cli, &app.add_user(&json!({"email": email, "role": role, "name": name, "password": pw}))?, |v| println!("Added user #{} {} ({})", v["id"], v["email"].as_str().unwrap_or(""), v["role"].as_str().unwrap_or(""))) }
            TeamCmd::SetRole { id, role } => out(cli, &app.update_user(*id, &json!({"role": role}))?, |v| println!("#{} is now {}", v["id"], v["role"].as_str().unwrap_or(""))),
            TeamCmd::Disable { id } => out(cli, &app.update_user(*id, &json!({"disabled": true}))?, |_| println!("Disabled and signed out")),
            TeamCmd::Enable { id } => out(cli, &app.update_user(*id, &json!({"disabled": false}))?, |_| println!("Enabled")),
            TeamCmd::RemoveUser { id } => out(cli, &app.delete_user(*id)?, |_| println!("Removed")),
            TeamCmd::Activity { limit } => out(cli, &app.list_activity(*limit, None)?, |v| for a in v.as_array().cloned().unwrap_or_default() { println!("{}  {:<28} {:<6} {:<44} {}", a["at"].as_str().unwrap_or(""), a["actor"].as_str().unwrap_or(""), a["method"].as_str().unwrap_or(""), a["path"].as_str().unwrap_or(""), a["status"]); }),
        },
        Cmd::Deliver(d) => match d {
            DeliverCmd::List => { let v = json!(app.list_deliveries()?); out(cli, &v, |v| for d in v.as_array().unwrap() { println!("#{:<3} {:<20} {:<8} {:<36} {} last: {}", d["id"], d["name"].as_str().unwrap_or(""), d["kind"].as_str().unwrap_or(""), d["target"].as_str().unwrap_or(""), d["events"], d["last_status"].as_str().unwrap_or("—")); }); }
            DeliverCmd::AddWebhook { name, url_env, format } => { let u = std::env::var(url_env).map_err(|_| anyhow::anyhow!("environment variable {url_env} is not set"))?; out(cli, &app.create_delivery(&json!({"kind": "webhook", "name": name, "url": u, "format": format}))?, |v| println!("Added webhook #{}", v["id"])) }
            DeliverCmd::AddEmail { name, to, smtp_host, smtp_port, username, password_env, from, tls } => {
                let pw = match password_env { Some(e) => Some(std::env::var(e).map_err(|_| anyhow::anyhow!("environment variable {e} is not set"))?), None => None };
                out(cli, &app.create_delivery(&json!({"kind": "email", "name": name, "to": to, "smtp_host": smtp_host, "smtp_port": smtp_port, "username": username, "password": pw, "from": from, "tls": tls}))?, |v| println!("Added email destination #{}", v["id"]))
            }
            DeliverCmd::Test { id } => out(cli, &app.test_delivery(*id).await?, |v| println!("{}", v["message"].as_str().unwrap_or(""))),
            DeliverCmd::Remove { id } => out(cli, &app.delete_delivery(*id)?, |_| println!("Removed #{id}")),
            DeliverCmd::Send { site } => { let (s, t, h) = app.site_digest(*site)?; out(cli, &app.deliver("reports", &s, &t, Some(&h), &json!({"site_id": site})).await?, |v| println!("Sent to {} destination(s); failed: {}", v["sent"], v["failed"])) }
        },
        Cmd::Automation(a) => match a {
            AutoCmd::Add { site, name, steps, every_hours, providers } => out(cli, &app.create_automation(&json!({"site_id": site, "name": name, "steps": steps, "every_hours": every_hours, "provider_ids": providers}))?, |v| println!("Automation #{} created; next run {} (runs while `heo serve` or `heo app` is open)", v["id"], v["next_run_at"].as_str().unwrap_or(""))),
            AutoCmd::List => { let v = json!(app.list_automations()?); out(cli, &v, |v| for x in v.as_array().unwrap() { println!("#{:<3} {:<24} site #{} every {}h steps {} enabled {} last {}", x["id"], x["name"].as_str().unwrap_or(""), x["site_id"], x["every_hours"], x["steps"], x["enabled"], x["last_status"]); }); }
            AutoCmd::Run { id, wait } => {
                let r = app.run_automation_now(*id)?;
                let rid = r["run_id"].as_i64().unwrap_or(0);
                if *wait || !matches!(cli.cmd, Cmd::Serve { .. }) {
                    // the CLI process must stay alive for the run to finish
                    loop { tokio::time::sleep(std::time::Duration::from_millis(700)).await; let runs = app.automation_runs(*id)?; if let Some(x) = runs.iter().find(|x| x["id"] == rid) { if x["status"] != "running" { out(cli, x, |x| { for l in x["log"].as_array().cloned().unwrap_or_default() { println!("{}", l.as_str().unwrap_or("")); } println!("Status: {}", x["status"].as_str().unwrap_or("")); }); break; } } }
                }
            }
            AutoCmd::Runs { id } => { let v = json!(app.automation_runs(*id)?); out(cli, &v, |v| for r in v.as_array().unwrap() { println!("run #{} {} {} → {}", r["id"], r["status"].as_str().unwrap_or(""), r["started_at"].as_str().unwrap_or(""), r["finished_at"].as_str().unwrap_or("")); }); }
            AutoCmd::Remove { id } => out(cli, &app.delete_automation(*id)?, |_| println!("Removed automation #{id}")),
        },
    }
    Ok(0)
}

fn mcp_id(app: &App, name: &str) -> Result<i64> {
    if let Ok(i) = name.parse::<i64>() { return Ok(i); }
    app.db.opt_i64("SELECT id FROM mcp_servers WHERE name=?1", [name])?.ok_or_else(|| anyhow::anyhow!("no MCP server named {name} (heo mcp list)"))
}

fn print_run(cli: &Cli, v: &Value, answers: bool) {
    out(cli, v, |v| {
        let m = &v["metrics"];
        println!("Run #{} — {} · {} answers ({} errors)", v["id"], v["status"].as_str().unwrap_or(""), m["responses"], m["errors"]);
        println!("Brand mentioned in {:.0}% of answers · your domain cited in {:.0}%", m["brand_mention_rate"].as_f64().unwrap_or(0.0) * 100.0, m["brand_citation_rate"].as_f64().unwrap_or(0.0) * 100.0);
        println!("Share of voice:");
        for s in m["share_of_voice"].as_array().cloned().unwrap_or_default() { println!("  {:<24} {:>4} mentions  {:.0}%", s["name"].as_str().unwrap_or(""), s["mentions"], s["share"].as_f64().unwrap_or(0.0) * 100.0); }
        println!("Most cited domains (native citations):");
        for d in m["top_cited_domains"].as_array().cloned().unwrap_or_default() { println!("  {:<32} {}", d["domain"].as_str().unwrap_or(""), d["count"]); }
        if answers { for r in v["responses"].as_array().cloned().unwrap_or_default() { println!("\n— {} · {} · sample {}\nQ: {}\n{}", r["provider"].as_str().unwrap_or(""), r["model"].as_str().unwrap_or(""), r["sample"], r["prompt"].as_str().unwrap_or(""), r["error"].as_str().map(|e| format!("ERROR: {e}")).unwrap_or_else(|| r["text"].as_str().unwrap_or("").to_string())); } }
    });
}
