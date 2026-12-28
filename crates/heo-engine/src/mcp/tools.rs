//! HEO's MCP tool catalog. Every tool calls the same operations as the UI and CLI.
use crate::app::App;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

pub struct Tool { pub name: &'static str, pub title: &'static str, pub description: &'static str, pub read_only: bool, pub destructive: bool, pub schema: fn() -> Value }

fn obj(props: Value, req: &[&str]) -> Value { json!({"type":"object","properties": props, "required": req, "additionalProperties": false}) }
fn url_only() -> Value { obj(json!({"url":{"type":"string","description":"Page or site URL"}}), &["url"]) }
fn site_only() -> Value { obj(json!({"site_id":{"type":"integer"}}), &["site_id"]) }
fn crawl_only() -> Value { obj(json!({"crawl_id":{"type":"integer"}}), &["crawl_id"]) }
fn none() -> Value { obj(json!({}), &[]) }

pub static TOOLS: &[Tool] = &[
    Tool { name: "seo_list_sites", title: "List sites", description: "List the websites tracked in HEO with their latest health score.", read_only: true, destructive: false, schema: none },
    Tool { name: "seo_add_site", title: "Add site", description: "Add a website to HEO. Brand, competitors and aliases are used for AI visibility tracking.", read_only: false, destructive: false,
        schema: || obj(json!({"url":{"type":"string"},"name":{"type":"string"},"brand":{"type":"string"},"competitors":{"type":"array","items":{"type":"string"}},"aliases":{"type":"array","items":{"type":"string"}}}), &["url"]) },
    Tool { name: "seo_delete_site", title: "Delete site", description: "Delete a site and all its crawls, keywords, prompts and runs. Destructive: requires confirm=true.", read_only: false, destructive: true,
        schema: || obj(json!({"site_id":{"type":"integer"},"confirm":{"type":"boolean","description":"Must be true"}}), &["site_id","confirm"]) },
    Tool { name: "seo_crawl_website", title: "Crawl website", description: "Crawl a website (respects robots.txt), run the technical SEO audit and return the summary. Waits until the crawl ends; sends progress notifications when a progressToken is given.", read_only: false, destructive: false,
        schema: || obj(json!({"url":{"type":"string"},"site_id":{"type":"integer"},"max_pages":{"type":"integer","default":200},"max_depth":{"type":"integer","default":10},"concurrency":{"type":"integer","default":8}}), &[]) },
    Tool { name: "seo_get_findings", title: "Get audit findings", description: "Findings of a crawl (severity, URL, evidence, fix, example, how to verify). Filter by severity or code.", read_only: true, destructive: false,
        schema: || obj(json!({"crawl_id":{"type":"integer"},"severity":{"type":"string","enum":["critical","high","medium","low","info"]},"code":{"type":"string"},"limit":{"type":"integer","default":100}}), &["crawl_id"]) },
    Tool { name: "seo_check_broken_links", title: "Broken links", description: "Broken internal links and links to redirects found in a crawl.", read_only: true, destructive: false, schema: crawl_only },
    Tool { name: "seo_audit_page", title: "Audit one page", description: "Fetch one URL and run the SEO, AEO and GEO checks on it, without a full crawl.", read_only: true, destructive: false, schema: url_only },
    Tool { name: "seo_analyze_metadata", title: "Page metadata", description: "Title, description, headings, canonical, robots, hreflang, Open Graph and structured data types of a URL.", read_only: true, destructive: false, schema: url_only },
    Tool { name: "seo_analyze_schema", title: "Validate structured data", description: "Extract and validate JSON-LD on a URL (required and recommended properties).", read_only: true, destructive: false, schema: url_only },
    Tool { name: "seo_analyze_robots", title: "Robots and AI bots", description: "Read robots.txt and report which AI crawlers (GPTBot, OAI-SearchBot, ClaudeBot, PerplexityBot, Google-Extended...) are allowed, plus llms.txt presence.", read_only: true, destructive: false, schema: url_only },
    Tool { name: "seo_generate_sitemap", title: "Generate XML sitemap", description: "Build an XML sitemap from the indexable pages of a finished crawl.", read_only: true, destructive: false, schema: crawl_only },
    Tool { name: "seo_keyword_add", title: "Add keywords", description: "Add keywords to a site; HEO labels intent and question keywords. No search volumes are invented.", read_only: false, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"keywords":{"type":"array","items":{"type":"string"}},"group":{"type":"string"}}), &["site_id","keywords"]) },
    Tool { name: "seo_keyword_cluster", title: "Cluster keywords", description: "Group a site's keywords into topic clusters.", read_only: true, destructive: false, schema: site_only },
    Tool { name: "seo_keyword_cannibalization", title: "Keyword cannibalization", description: "Keywords targeted by more than one page (title/H1) in the latest crawl.", read_only: true, destructive: false, schema: site_only },
    Tool { name: "aeo_audit_page", title: "AEO audit", description: "Answer Engine Optimization audit: question headings, direct answer length, FAQ/HowTo schema, readability.", read_only: true, destructive: false, schema: url_only },
    Tool { name: "aeo_generate_faq", title: "FAQ schema from page", description: "Build FAQPage JSON-LD from the question headings and answers already on the page (nothing invented).", read_only: true, destructive: false, schema: url_only },
    Tool { name: "geo_audit_page", title: "GEO readiness", description: "Generative Engine Optimization readiness: entity data, dates, authorship, facts, sources, AI bot access, llms.txt.", read_only: true, destructive: false, schema: url_only },
    Tool { name: "geo_generate_prompts", title: "Suggest AI prompts", description: "Suggest prompts people may ask AI assistants in a category (template based, not saved).", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"category":{"type":"string"},"topics":{"type":"array","items":{"type":"string"}},"location":{"type":"string"}}), &["site_id","category"]) },
    Tool { name: "geo_add_prompts", title: "Save prompts", description: "Save prompts to a site for AI visibility tests.", read_only: false, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"texts":{"type":"array","items":{"type":"string"}},"category":{"type":"string"}}), &["site_id","texts"]) },
    Tool { name: "geo_run_visibility_test", title: "Run AI visibility test", description: "Ask the configured AI providers the site's prompts and record brand mentions and real citations. Calls paid APIs with the user's keys. Waits up to wait_seconds (default 120) then returns metrics so far.", read_only: false, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"provider_ids":{"type":"array","items":{"type":"integer"}},"prompt_ids":{"type":"array","items":{"type":"integer"}},"samples":{"type":"integer","default":1},"wait_seconds":{"type":"integer","default":120}}), &["site_id","provider_ids"]) },
    Tool { name: "geo_get_visibility", title: "AI visibility results", description: "Metrics (mention rate, citation rate, share of voice, cited domains) and answers of a visibility run.", read_only: true, destructive: false,
        schema: || obj(json!({"run_id":{"type":"integer"},"include_answers":{"type":"boolean","default":false}}), &["run_id"]) },
    Tool { name: "geo_list_providers", title: "List AI providers", description: "AI providers configured in HEO (keys are never returned).", read_only: true, destructive: false, schema: none },
    Tool { name: "llms_generate", title: "Generate llms.txt", description: "Generate llms.txt (and optionally llms-full.txt) from crawled pages. Returns text; publishes nothing.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"crawl_id":{"type":"integer"},"full":{"type":"boolean","default":false}}), &[]) },
    Tool { name: "llms_validate", title: "Validate llms.txt", description: "Validate an llms.txt file by URL or text against the llmstxt.org format.", read_only: true, destructive: false,
        schema: || obj(json!({"url":{"type":"string"},"text":{"type":"string"}}), &[]) },
    Tool { name: "content_generate_structured_data", title: "Generate JSON-LD", description: "Generate JSON-LD for Organization, LocalBusiness, WebSite, Article, BlogPosting, Product, FAQPage, HowTo, BreadcrumbList, Person, Event or SoftwareApplication.", read_only: true, destructive: false,
        schema: || obj(json!({"type":{"type":"string"},"fields":{"type":"object"}}), &["type","fields"]) },
    Tool { name: "report_generate", title: "Crawl report", description: "Report for a crawl in md, json or csv (html, xlsx and pdf are available from the REST API and CLI).", read_only: true, destructive: false,
        schema: || obj(json!({"crawl_id":{"type":"integer"},"format":{"type":"string","enum":["md","json","csv"],"default":"md"}}), &["crawl_id"]) },
    Tool { name: "automation_list", title: "List automations", description: "Scheduled automations and their last status.", read_only: true, destructive: false, schema: none },
    Tool { name: "automation_create", title: "Create automation", description: "Schedule steps (crawl, audit_report, llms, ai_access, visibility) for a site every N hours.", read_only: false, destructive: false,
        schema: || obj(json!({"name":{"type":"string"},"site_id":{"type":"integer"},"steps":{"type":"array","items":{"type":"string","enum":["crawl","audit_report","llms","ai_access","visibility","rank_check","cwv","keyword_data"]}},"every_hours":{"type":"integer"},"provider_ids":{"type":"array","items":{"type":"integer"}}}), &["site_id","steps","every_hours"]) },
    Tool { name: "automation_run", title: "Run automation now", description: "Start an automation immediately.", read_only: false, destructive: false, schema: || obj(json!({"automation_id":{"type":"integer"}}), &["automation_id"]) },
    Tool { name: "seo_core_web_vitals", title: "Core Web Vitals", description: "Real-user Core Web Vitals (CrUX: LCP, INP, CLS, FCP, TTFB) and Lighthouse lab scores with improvement opportunities, via PageSpeed Insights or the local Lighthouse CLI.", read_only: false, destructive: false,
        schema: || obj(json!({"url":{"type":"string"},"strategy":{"type":"string","enum":["mobile","desktop"],"default":"mobile"},"source":{"type":"string","enum":["auto","pagespeed","lighthouse"],"default":"auto"}}), &["url"]) },
    Tool { name: "seo_track_rankings", title: "Check rankings", description: "Check Google positions for a site's keywords through the connected SERP provider (DataForSEO or SerpApi; uses the user's paid quota). Stores history and SERP features.", read_only: false, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"keywords":{"type":"array","items":{"type":"string"}},"location":{"type":"string","default":"United States"},"language":{"type":"string","default":"en"},"device":{"type":"string","enum":["desktop","mobile"]},"provider":{"type":"string","enum":["dataforseo","serpapi"]},"limit":{"type":"integer","default":100}}), &["site_id"]) },
    Tool { name: "seo_rank_overview", title: "Ranking overview", description: "Latest stored position, change and history per keyword, plus top-3/top-10 counts.", read_only: true, destructive: false, schema: site_only },
    Tool { name: "seo_serp_competitors", title: "SERP competitors", description: "Domains that appear most often alongside the site in its tracked keywords' top 20.", read_only: true, destructive: false, schema: site_only },
    Tool { name: "seo_keyword_data", title: "Keyword volume and difficulty", description: "Fill search volume, CPC and difficulty for a site's keywords from DataForSEO (paid).", read_only: false, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"location":{"type":"string"},"language":{"type":"string"}}), &["site_id"]) },
    Tool { name: "seo_compare_crawls", title: "Compare crawls", description: "Fixed and new findings, score change, pages added/removed and status changes between two crawls of a site.", read_only: true, destructive: false,
        schema: || obj(json!({"before_crawl_id":{"type":"integer"},"after_crawl_id":{"type":"integer"}}), &["before_crawl_id","after_crawl_id"]) },
    Tool { name: "analytics_search_performance", title: "Search Console performance", description: "Google Search Console clicks, impressions, CTR and position by query, page, date, country or device, compared with the previous period.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"dimension":{"type":"string","enum":["query","page","date","country","device"],"default":"query"},"days":{"type":"integer","default":28},"limit":{"type":"integer","default":100}}), &["site_id"]) },
    Tool { name: "analytics_traffic", title: "GA4 traffic and AI referrals", description: "GA4 sessions by source with AI assistant referrals (ChatGPT, Perplexity, Gemini, Copilot, Claude...), daily AI trend and AI landing pages.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"days":{"type":"integer","default":28}}), &["site_id"]) },
    Tool { name: "analytics_bing_queries", title: "Bing queries", description: "Bing Webmaster Tools queries with clicks, impressions and average position.", read_only: true, destructive: false, schema: site_only },
    Tool { name: "integrations_status", title: "Integrations", description: "Which data providers are connected (no secrets are returned).", read_only: true, destructive: false, schema: none },
    Tool { name: "content_analyze", title: "Analyse content", description: "Analyse a URL, HTML or Markdown text for a target keyword: placement, density, readability, headings, related keyword and question coverage from the site's keyword list, entities, internal link suggestions from the latest crawl, near-duplicates. Offline; no AI.", read_only: true, destructive: false,
        schema: || obj(json!({"url":{"type":"string"},"html":{"type":"string"},"text":{"type":"string","description":"Markdown or plain text"},"keyword":{"type":"string"},"site_id":{"type":"integer"}}), &[]) },
    Tool { name: "content_generate", title: "Write with AI", description: "Use one of the user's AI providers to write a brief, outline, draft, rewrite, metadata (3 titles + 3 descriptions), FAQ, or marketing material: marketing_plan (90 days, from HEO's data; needs site_id), press_release, pr_pitch, outreach_email, social_post, newsletter. Saved as a draft in HEO; never sent or published. Uses the user's AI quota.", read_only: false, destructive: false,
        schema: || obj(json!({"kind":{"type":"string","enum":["brief","outline","draft","rewrite","metadata","faq","marketing_plan","press_release","pr_pitch","outreach_email","social_post","newsletter","review_reply"]},"provider_id":{"type":"integer"},"site_id":{"type":"integer"},"keyword":{"type":"string"},"source_text":{"type":"string","description":"Brief/outline for draft, or the text to rewrite/summarise"},"instruction":{"type":"string"},"url":{"type":"string","description":"For metadata: page to write titles for"},"title":{"type":"string"}}), &["kind","provider_id"]) },
    Tool { name: "content_list_documents", title: "Content documents", description: "Drafts, briefs and other documents saved in the content studio.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"}}), &[]) },
    Tool { name: "content_get_document", title: "Read document", description: "Full text and version history of one content document.", read_only: true, destructive: false,
        schema: || obj(json!({"doc_id":{"type":"integer"}}), &["doc_id"]) },
    Tool { name: "content_find_internal_links", title: "Internal link ideas", description: "Pages from the site's latest crawl that a URL or text should link to, with suggested anchors.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"url":{"type":"string"},"text":{"type":"string"},"keyword":{"type":"string"}}), &["site_id"]) },
    Tool { name: "seo_backlink_refresh", title: "Refresh backlinks", description: "Fetch backlink summary and the top backlinks from DataForSEO (paid; third-party index) and record new/lost links since the last refresh.", read_only: false, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"limit":{"type":"integer","default":1000}}), &["site_id"]) },
    Tool { name: "seo_backlinks", title: "Backlink overview", description: "Stored backlink data: summary, backlinks, new and lost, anchors, top referring domains, links to broken pages (reclamation) and high spam-score links.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"limit":{"type":"integer","default":100}}), &["site_id"]) },
    Tool { name: "seo_backlink_gap", title: "Backlink gap", description: "Domains linking to competitors but not to the site (DataForSEO, paid).", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"competitors":{"type":"array","items":{"type":"string"}},"limit":{"type":"integer","default":100}}), &["site_id"]) },
    Tool { name: "seo_link_monitor", title: "Link monitor", description: "Check that known linking pages still link to the site (free; fetches each page and records rel and anchor).", read_only: false, destructive: false, schema: site_only },
    Tool { name: "cms_list_items", title: "CMS items", description: "List posts/pages (WordPress) or products/pages (Shopify) of the site's connected CMS.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"item_type":{"type":"string","enum":["post","page","product"],"default":"post"},"search":{"type":"string"}}), &["site_id"]) },
    Tool { name: "cms_get_item", title: "CMS item", description: "Current editable fields of one CMS item.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"item_type":{"type":"string","enum":["post","page","product"]},"item_id":{"type":"string"}}), &["site_id","item_type","item_id"]) },
    Tool { name: "cms_propose_change", title: "Propose CMS change", description: "Propose a change to one field of a CMS item (or a new WordPress draft with field=new_draft). Stores before/after and a diff for the user to review. Does NOT publish.", read_only: false, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"item_type":{"type":"string","enum":["post","page","product"]},"item_id":{"type":"string"},"field":{"type":"string","description":"title, content, excerpt, slug (WordPress); title, body_html, seo_title, seo_description (Shopify); or new_draft"},"value":{"type":"string"},"title":{"type":"string","description":"For new_draft"},"note":{"type":"string","description":"Why this change helps"}}), &["site_id","field","value"]) },
    Tool { name: "cms_list_changes", title: "CMS changes", description: "Proposed, published, rejected and rolled-back changes for a site.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"status":{"type":"string","enum":["proposed","published","failed","rejected","rolled_back"]}}), &["site_id"]) },
    Tool { name: "cms_publish_change", title: "Publish CMS change", description: "Publish one proposed change to the LIVE website. Only after the user has reviewed the diff and approved this exact change: requires confirm=true, and HEO's 'MCP may publish' setting (off by default).", read_only: false, destructive: true,
        schema: || obj(json!({"change_id":{"type":"integer"},"confirm":{"type":"boolean"}}), &["change_id","confirm"]) },
    Tool { name: "cms_rollback_change", title: "Roll back CMS change", description: "Write the previous value back to the live website for a published change. Requires confirm=true and the 'MCP may publish' setting.", read_only: false, destructive: true,
        schema: || obj(json!({"change_id":{"type":"integer"},"confirm":{"type":"boolean"}}), &["change_id","confirm"]) },
    Tool { name: "agent_playbooks", title: "List playbooks", description: "Playbooks (system instructions) for agents driving HEO: system, full_site_optimization, ai_search, client_delivery, content_and_pr, publishing_safety, plus plugin playbooks.", read_only: true, destructive: false, schema: none },
    Tool { name: "agent_playbook", title: "Read playbook", description: "Full text of one playbook, with HEO's tool map and rules. Read 'system' first.", read_only: true, destructive: false,
        schema: || obj(json!({"name":{"type":"string","default":"system"}}), &["name"]) },
    Tool { name: "agent_site_snapshot", title: "Site snapshot", description: "Everything HEO already knows about a site (crawl, findings, keywords, rankings, AI visibility, Core Web Vitals, backlinks, integrations) and which data is missing, with the tool that collects it.", read_only: true, destructive: false, schema: site_only },
    Tool { name: "agent_optimization_plan", title: "Optimization plan", description: "Prioritised whole-site action plan (technical, content, AI search, performance, authority) built from stored data, with effort-hour estimates (labelled) and the tools to use for each action.", read_only: true, destructive: false, schema: site_only },
    Tool { name: "client_list", title: "Clients", description: "Client projects with their site, target count and open change requests.", read_only: true, destructive: false, schema: none },
    Tool { name: "client_get", title: "Client", description: "One client: targets with baseline and current positions, change requests and activity log.", read_only: true, destructive: false,
        schema: || obj(json!({"client_id":{"type":"integer"}}), &["client_id"]) },
    Tool { name: "client_create", title: "Create client", description: "Create a client project; pass site_id or url (a site is added for the url).", read_only: false, destructive: false,
        schema: || obj(json!({"name":{"type":"string"},"url":{"type":"string"},"site_id":{"type":"integer"},"contact":{"type":"string"},"hourly_rate":{"type":"number"},"currency":{"type":"string"},"notes":{"type":"string"}}), &["name"]) },
    Tool { name: "client_add_targets", title: "Add client target keywords", description: "Record the client's target keywords and target position; the current position (if tracked) becomes the baseline.", read_only: false, destructive: false,
        schema: || obj(json!({"client_id":{"type":"integer"},"keywords":{"type":"array","items":{"type":"string"}},"target_position":{"type":"integer","default":3},"engines":{"type":"array","items":{"type":"string"},"description":"e.g. google, bing, chatgpt, gemini, perplexity"}}), &["client_id","keywords"]) },
    Tool { name: "client_estimate", title: "Effort and price estimate", description: "Effort hours and price range for the client's site from its real findings and gaps, plus a monthly retainer. Clearly an estimate for the human to adjust.", read_only: true, destructive: false,
        schema: || obj(json!({"client_id":{"type":"integer"},"site_id":{"type":"integer"},"hourly_rate":{"type":"number"},"months":{"type":"integer"},"monthly_hours":{"type":"number"}}), &[]) },
    Tool { name: "client_opportunities", title: "Keyword opportunity scores", description: "Per target keyword: current vs target position, volume, difficulty and HEO's heuristic opportunity score (0-100, not a probability).", read_only: true, destructive: false,
        schema: || obj(json!({"client_id":{"type":"integer"}}), &["client_id"]) },
    Tool { name: "client_progress", title: "Client progress", description: "Baseline vs current positions, targets reached, health-score and AI-visibility history, work done.", read_only: true, destructive: false,
        schema: || obj(json!({"client_id":{"type":"integer"}}), &["client_id"]) },
    Tool { name: "client_add_change_request", title: "Add change request", description: "Record a piece of work for a client (title, description, priority, estimate).", read_only: false, destructive: false,
        schema: || obj(json!({"client_id":{"type":"integer"},"title":{"type":"string"},"description":{"type":"string"},"priority":{"type":"string","enum":["high","medium","low"]},"estimate_hours":{"type":"number"}}), &["client_id","title"]) },
    Tool { name: "client_update_change_request", title: "Update change request", description: "Change status (open, in_progress, done, cancelled), hours or details of a change request.", read_only: false, destructive: false,
        schema: || obj(json!({"request_id":{"type":"integer"},"status":{"type":"string","enum":["open","in_progress","done","cancelled"]},"actual_hours":{"type":"number"},"estimate_hours":{"type":"number"},"title":{"type":"string"},"description":{"type":"string"}}), &["request_id"]) },
    Tool { name: "client_requests_from_plan", title: "Change requests from plan", description: "Turn the top actions of the site's optimization plan into change requests for the client.", read_only: false, destructive: false,
        schema: || obj(json!({"client_id":{"type":"integer"},"max":{"type":"integer","default":10}}), &["client_id"]) },
    Tool { name: "alerts_check", title: "Check alerts", description: "Compare the latest measurements (rankings, health score, new critical issues, backlinks, monitored links, AI visibility) and record alerts.", read_only: false, destructive: false, schema: site_only },
    Tool { name: "alerts_list", title: "Alerts", description: "Recorded alerts, newest first.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"unread":{"type":"boolean"}}), &[]) },
    Tool { name: "plugins_list", title: "Plugins", description: "Installed plugins with their workflows, permissions and whether they are enabled.", read_only: true, destructive: false, schema: none },
    Tool { name: "seo_crawl_pause", title: "Pause crawl", description: "Pause a running crawl; unfetched URLs are saved so it can resume later, even after HEO restarts.", read_only: false, destructive: false, schema: crawl_only },
    Tool { name: "seo_crawl_resume", title: "Resume crawl", description: "Resume a paused crawl in the background (check progress with seo_get_findings or the crawl list).", read_only: false, destructive: false, schema: crawl_only },
    Tool { name: "brand_mentions_scan", title: "Scan brand mentions", description: "Search Google (via DataForSEO or SerpApi, paid) for pages naming the brand outside the site, store them and check which already link to the site.", read_only: false, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"queries":{"type":"array","items":{"type":"string"}},"location":{"type":"string"},"check_links":{"type":"boolean","default":true}}), &["site_id"]) },
    Tool { name: "brand_mentions_list", title: "Brand mentions", description: "Stored brand mentions with whether each page links to the site; unlinked mentions are outreach opportunities.", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"unlinked_only":{"type":"boolean"}}), &["site_id"]) },
    Tool { name: "local_locations", title: "Business locations", description: "The business locations (name, address, phone, page, hours) entered for a site, used by the local SEO checks.", read_only: true, destructive: false, schema: site_only },
    Tool { name: "local_location_add", title: "Add business location", description: "Add a business location to a site. Only enter real details the user gave you.", read_only: false, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"name":{"type":"string"},"business_type":{"type":"string","description":"schema.org type, e.g. Dentist, Plumber, Restaurant; default LocalBusiness"},"street":{"type":"string"},"city":{"type":"string"},"region":{"type":"string"},"postal_code":{"type":"string"},"country":{"type":"string"},"phone":{"type":"string"},"page_url":{"type":"string"},"lat":{"type":"number"},"lng":{"type":"number"},"hours":{"type":"array","items":{"type":"object","properties":{"days":{"type":"string"},"opens":{"type":"string"},"closes":{"type":"string"}}}},"price_range":{"type":"string"}}), &["site_id","name"]) },
    Tool { name: "local_location_schema", title: "LocalBusiness JSON-LD", description: "Generate LocalBusiness JSON-LD for one location from its stored details, ready to paste or to propose as a CMS change.", read_only: true, destructive: false,
        schema: || obj(json!({"location_id":{"type":"integer"}}), &["location_id"]) },
    Tool { name: "local_seo_audit", title: "Local SEO audit", description: "Fetch the location pages, home page and up to max_pages crawled pages; check name/address/phone, tap-to-call, LocalBusiness schema, map and hours per location, and find phone numbers or business schema that match no location (NAP inconsistency).", read_only: true, destructive: false,
        schema: || obj(json!({"site_id":{"type":"integer"},"max_pages":{"type":"integer","default":30}}), &["site_id"]) },
    Tool { name: "delivery_list", title: "Report destinations", description: "Email and webhook destinations the user set up for alerts and reports (no secrets).", read_only: true, destructive: false, schema: none },
    Tool { name: "delivery_send_report", title: "Send site report", description: "Send the site digest (health, rankings, AI visibility, new alerts, top actions) to the user's own configured report destinations.", read_only: false, destructive: false, schema: site_only },
    Tool { name: "mcp_list_external_tools", title: "External MCP tools", description: "Tools of external MCP servers that the user chose to expose through HEO.", read_only: true, destructive: false, schema: none },
];

pub fn catalog() -> Value {
    json!(TOOLS.iter().map(|t| json!({"name": t.name, "title": t.title, "description": t.description, "read_only": t.read_only, "destructive": t.destructive, "input_schema": (t.schema)()})).collect::<Vec<_>>())
}

pub fn mcp_list() -> Vec<Value> {
    TOOLS.iter().map(|t| json!({"name": t.name, "title": t.title, "description": t.description, "inputSchema": (t.schema)(),
        "annotations": {"title": t.title, "readOnlyHint": t.read_only, "destructiveHint": t.destructive, "openWorldHint": true}})).collect()
}

fn i(a: &Value, k: &str) -> Result<i64> { a.get(k).and_then(|v| v.as_i64()).ok_or_else(|| anyhow!("argument {k} (integer) is required")) }
fn st<'a>(a: &'a Value, k: &str) -> Result<&'a str> { a.get(k).and_then(|v| v.as_str()).ok_or_else(|| anyhow!("argument {k} (string) is required")) }

/// Validate arguments against the tool's schema (types of known properties, required keys, unknown keys).
pub fn validate(schema: &Value, args: &Value) -> Result<()> {
    let props = schema["properties"].as_object().cloned().unwrap_or_default();
    let o = args.as_object().ok_or_else(|| anyhow!("arguments must be an object"))?;
    for r in schema["required"].as_array().cloned().unwrap_or_default() { let r = r.as_str().unwrap_or(""); if !o.contains_key(r) { bail!("missing required argument {r}"); } }
    for (k, v) in o {
        let Some(p) = props.get(k) else { bail!("unknown argument {k}") };
        let ok = match p["type"].as_str().unwrap_or("") { "integer" => v.is_i64() || v.is_u64(), "string" => v.is_string(), "boolean" => v.is_boolean(), "array" => v.is_array(), "object" => v.is_object(), _ => true };
        if !ok { bail!("argument {k} must be of type {}", p["type"]); }
        if let (Some(en), Some(s)) = (p["enum"].as_array(), v.as_str()) { if !en.iter().any(|e| e == s) { bail!("argument {k} must be one of {}", p["enum"]); } }
    }
    Ok(())
}

pub async fn call(app: &App, name: &str, a: &Value, progress: Option<&(dyn Fn(f64, Option<f64>, String) + Send + Sync)>) -> Result<Value> {
    let tool = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| anyhow!("unknown tool {name}"))?;
    validate(&(tool.schema)(), a)?;
    if !tool.read_only && !app.config.read().mcp_allow_writes { bail!("HEO settings do not allow MCP clients to run tools that change data (enable 'MCP allow writes')"); }
    Ok(match name {
        "seo_list_sites" => json!(app.list_sites()?),
        "seo_add_site" => app.create_site(a)?,
        "seo_delete_site" => { if a["confirm"] != true { bail!("refused: set confirm=true after the user approves deleting this site"); } app.delete_site(i(a, "site_id")?)? }
        "seo_crawl_website" => {
            let id = app.create_crawl(a)?;
            let mut rx = app.events.subscribe();
            let h = tokio::spawn(crate::crawl::run(app.clone(), id));
            if let Some(p) = progress {
                let max = a["max_pages"].as_f64().unwrap_or(500.0);
                loop {
                    tokio::select! {
                        ev = rx.recv() => { if let Ok(ev) = ev { if ev["kind"] == "crawl_progress" && ev["crawl_id"] == id { p(ev["pages_done"].as_f64().unwrap_or(0.0), Some(max), format!("{} pages crawled", ev["pages_done"])); } } }
                        _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => { if h.is_finished() { break; } }
                    }
                }
            }
            let _ = h.await;
            let c = app.get_crawl(id)?;
            if c["status"] == "failed" { bail!("crawl failed: {}", c["error"].as_str().unwrap_or("unknown error")); }
            let f = app.findings(id, None, None)?;
            let top: Vec<Value> = f["items"].as_array().cloned().unwrap_or_default().into_iter().take(25).map(|x| json!({"severity": x["severity"], "code": x["code"], "title": x["title"], "url": x["url"], "evidence": x["evidence"], "fix": x["fix"]})).collect();
            json!({"crawl": c, "summary": f["summary"], "score_note": "HEO health score, not a Google metric", "top_findings": top, "next": "Use seo_get_findings with this crawl_id for all findings."})
        }
        "seo_get_findings" => {
            let mut f = app.findings(i(a, "crawl_id")?, a["severity"].as_str(), a["code"].as_str())?;
            let lim = a["limit"].as_u64().unwrap_or(100) as usize;
            if let Some(items) = f["items"].as_array_mut() { let n = items.len(); items.truncate(lim); f["truncated"] = json!(n > lim); }
            f
        }
        "seo_check_broken_links" => {
            let id = i(a, "crawl_id")?;
            json!({"broken": app.findings(id, None, Some("broken_internal_link"))?["items"], "redirecting_links": app.findings(id, None, Some("internal_redirect_link"))?["items"]})
        }
        "seo_audit_page" => app.analyze_page(st(a, "url")?, None).await?,
        "seo_analyze_metadata" => app.analyze_page(st(a, "url")?, None).await?["page"].clone(),
        "seo_analyze_schema" => app.schema_validate(&json!({"url": st(a, "url")?})).await?,
        "seo_analyze_robots" => app.ai_access(st(a, "url")?).await?,
        "seo_generate_sitemap" => {
            let pages = crate::crawl::load_pages(app, i(a, "crawl_id")?)?;
            let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
            for p in pages.iter().filter(|p| p.indexable) { x.push_str(&format!("  <url><loc>{}</loc></url>\n", p.final_url.replace('&', "&amp;"))); }
            x.push_str("</urlset>\n");
            json!({"sitemap_xml": x, "urls": pages.iter().filter(|p| p.indexable).count()})
        }
        "seo_keyword_add" => json!(app.create_keywords(a)?),
        "seo_keyword_cluster" => app.cluster_keywords(i(a, "site_id")?)?,
        "seo_keyword_cannibalization" => app.cannibalization(i(a, "site_id")?)?,
        "aeo_audit_page" => app.aeo_audit(st(a, "url")?).await?,
        "aeo_generate_faq" => { let r = app.aeo_audit(st(a, "url")?).await?; json!({"faq_jsonld": r["faq_jsonld"], "questions_found": r["questions"].as_array().map(|x| x.len()).unwrap_or(0), "note": "Built only from Q&A already on the page."}) }
        "geo_audit_page" => app.geo_readiness(st(a, "url")?).await?,
        "geo_generate_prompts" => app.generate_prompts(a)?,
        "geo_add_prompts" => json!(app.create_prompts(a)?),
        "geo_run_visibility_test" => {
            let r = app.start_visibility(a)?;
            let id = r["id"].as_i64().unwrap_or(0);
            let wait = a["wait_seconds"].as_u64().unwrap_or(120).min(600);
            let t0 = std::time::Instant::now();
            loop {
                let cur = app.get_run(id, false)?;
                if let Some(p) = progress { p(cur["done"].as_f64().unwrap_or(0.0), cur["total"].as_f64(), "answers collected".into()); }
                if cur["status"] != "running" || t0.elapsed().as_secs() >= wait { break; }
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            let d = app.get_run(id, true)?;
            json!({"run_id": id, "status": d["status"], "done": d["done"], "total": d["total"], "metrics": d["metrics"]})
        }
        "geo_get_visibility" => { let mut d = app.get_run(i(a, "run_id")?, true)?; if a["include_answers"] != true { d.as_object_mut().map(|o| o.remove("responses")); } d }
        "geo_list_providers" => json!(app.list_providers()?),
        "llms_generate" => app.llms_generate(a).await?,
        "llms_validate" => app.llms_validate(a).await?,
        "content_generate_structured_data" => app.schema_generate(a)?,
        "report_generate" => { let (ct, name, body) = app.report(i(a, "crawl_id")?, a["format"].as_str().unwrap_or("md"))?; json!({"content_type": ct, "filename": name, "content": String::from_utf8_lossy(&body)}) }
        "automation_list" => json!(app.list_automations()?),
        "automation_create" => app.create_automation(a)?,
        "automation_run" => app.run_automation_now(i(a, "automation_id")?)?,
        "mcp_list_external_tools" => json!(crate::mcp::client::exposed_tools(app)?),
        "seo_core_web_vitals" => app.core_web_vitals(a).await?,
        "seo_track_rankings" => app.check_ranks(a).await?,
        "seo_rank_overview" => app.rank_overview(i(a, "site_id")?)?,
        "seo_serp_competitors" => app.serp_competitors(i(a, "site_id")?)?,
        "seo_keyword_data" => app.keyword_data(a).await?,
        "seo_compare_crawls" => app.compare_crawls(i(a, "before_crawl_id")?, i(a, "after_crawl_id")?)?,
        "analytics_search_performance" => { let mut v = app.gsc_performance(a).await?; if let Some(r) = v["rows"].as_array_mut() { r.truncate(a["limit"].as_u64().unwrap_or(100) as usize); } v }
        "analytics_traffic" => app.ga4_traffic(a).await?,
        "analytics_bing_queries" => { let mut v = app.bing_queries(a).await?; if let Some(r) = v["rows"].as_array_mut() { r.truncate(200); } v }
        "integrations_status" => json!(app.list_integrations()?.into_iter().map(|i| json!({"name": i["name"], "title": i["title"], "connected": i["connected"], "gives": i["gives"]})).collect::<Vec<_>>()),
        "content_analyze" => app.content_analyze(a).await?,
        "content_generate" => app.content_generate(a).await?,
        "content_list_documents" => json!(app.list_docs(a["site_id"].as_i64())?),
        "content_get_document" => app.get_doc(i(a, "doc_id")?)?,
        "content_find_internal_links" => { let v = app.content_analyze(a).await?; json!({"suggestions": v["internal_link_suggestions"]}) }
        "seo_backlink_refresh" => app.backlinks_refresh(a).await?,
        "seo_backlinks" => { let mut v = app.backlinks_overview(i(a, "site_id")?)?; let n = a["limit"].as_u64().unwrap_or(100) as usize; for k in ["backlinks","new","lost","reclaim","high_spam_score"] { if let Some(r) = v[k].as_array_mut() { r.truncate(n); } } v }
        "seo_backlink_gap" => app.backlink_gap(a).await?,
        "seo_link_monitor" => app.link_monitor_check(i(a, "site_id")?).await?,
        "cms_list_items" => app.cms_items(i(a, "site_id")?, a["item_type"].as_str().unwrap_or("post"), a["search"].as_str()).await?,
        "cms_get_item" => app.cms_item(i(a, "site_id")?, st(a, "item_type")?, st(a, "item_id")?).await?,
        "cms_propose_change" => { let mut b = a.clone(); b["proposed_by"] = json!("mcp"); app.cms_propose(&b).await? }
        "cms_list_changes" => json!(app.cms_changes(i(a, "site_id")?, a["status"].as_str())?),
        "cms_publish_change" | "cms_rollback_change" => {
            if !app.config.read().mcp_allow_publish { bail!("refused: HEO settings do not let MCP clients publish to websites. The user can publish this change in HEO (Publishing) or turn on 'MCP may publish'."); }
            if a["confirm"] != true { bail!("refused: set confirm=true only after the user approved this exact change"); }
            if name == "cms_publish_change" { app.cms_publish(i(a, "change_id")?, false).await? } else { app.cms_rollback(i(a, "change_id")?).await? }
        }
        "agent_playbooks" => json!(app.playbooks()),
        "agent_playbook" => json!({"name": a["name"].as_str().unwrap_or("system"), "text": app.playbook(a["name"].as_str().unwrap_or("system"))?}),
        "agent_site_snapshot" => app.site_snapshot(i(a, "site_id")?)?,
        "agent_optimization_plan" => app.optimization_plan(i(a, "site_id")?)?,
        "client_list" => json!(app.list_clients()?),
        "client_get" => app.client(i(a, "client_id")?)?,
        "client_create" => app.create_client(a)?,
        "client_add_targets" => app.client_add_targets(a)?,
        "client_estimate" => app.client_estimate(a)?,
        "client_opportunities" => app.client_opportunities(i(a, "client_id")?)?,
        "client_progress" => app.client_progress(i(a, "client_id")?)?,
        "client_add_change_request" => { let mut b = a.clone(); b["source"] = json!("mcp"); app.add_change_request(&b)? }
        "client_update_change_request" => app.update_change_request(i(a, "request_id")?, a)?,
        "client_requests_from_plan" => app.change_requests_from_plan(i(a, "client_id")?, a["max"].as_u64().unwrap_or(10) as usize)?,
        "alerts_check" => app.check_alerts(i(a, "site_id")?)?,
        "alerts_list" => json!(app.list_alerts(a["site_id"].as_i64(), a["unread"] == true)?),
        "plugins_list" => json!(app.list_plugins()?.into_iter().map(|p| json!({"id": p["id"], "name": p["name"], "version": p["version"], "description": p["description"], "enabled": p["enabled"], "permissions": p["permissions"], "workflows": p["workflows"].as_array().map(|w| w.iter().map(|x| json!({"tool": format!("plugin__{}__{}", p["id"].as_str().unwrap_or(""), x["id"].as_str().unwrap_or("")), "description": x["description"]})).collect::<Vec<_>>())})).collect::<Vec<_>>()),
        "seo_crawl_pause" => app.pause_crawl(i(a, "crawl_id")?)?,
        "seo_crawl_resume" => app.resume_crawl(i(a, "crawl_id")?)?,
        "brand_mentions_scan" => app.scan_mentions(a).await?,
        "local_locations" => app.list_locations(i(a, "site_id")?)?,
        "local_location_add" => app.add_location(a)?,
        "local_location_schema" => app.location_schema(i(a, "location_id")?)?,
        "local_seo_audit" => app.local_audit(i(a, "site_id")?, a["max_pages"].as_u64().unwrap_or(30) as usize).await?,
        "brand_mentions_list" => { let mut v = app.list_mentions(i(a, "site_id")?, a["unlinked_only"] == true)?; if let Some(r) = v["items"].as_array_mut() { r.truncate(200); } v }
        "delivery_list" => json!(app.list_deliveries()?),
        "delivery_send_report" => { let (s, t, h) = app.site_digest(i(a, "site_id")?)?; app.deliver("reports", &s, &t, Some(&h), &json!({"site_id": a["site_id"]})).await? }
        _ => bail!("unknown tool {name}"),
    })
}
