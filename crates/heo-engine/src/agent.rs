//! Agent layer: system instructions and playbooks for external AI agents (OpenCode, Claude Code, Cursor, Codex…)
//! that drive HEO over MCP, plus a data-backed whole-site optimization plan built only from stored measurements.
use crate::app::{bad, App};
use anyhow::Result;
use serde_json::{json, Value};

pub struct Playbook { pub name: &'static str, pub title: &'static str, pub description: &'static str, pub body: &'static str }

pub const RULES: &str = r#"## Ground rules (always)
- Report only what HEO's tools return. Never invent rankings, search volumes, traffic, backlinks, citations or AI answers. If data is missing, say which tool or integration would provide it.
- Nobody can guarantee position 1 on Google or in any AI assistant. Talk about measured progress and likelihood, and label every estimate as an estimate.
- Respect robots.txt and site owners. No spam, link schemes, fake reviews, doorway pages, cloaking or mass outreach. Outreach, PR and social posts are drafts for the human to approve and send.
- HEO never changes a website on its own. Use cms_propose_change; a human reviews the diff and publishes. Only call cms_publish_change when the user has approved that exact change in this conversation.
- Keep secrets out of answers. HEO never returns API keys; do not ask the user to paste them into chat — they add them in HEO's Integrations / AI Providers screens.
- Prefer few, high-impact actions with clear verification steps over long generic checklists."#;

pub static PLAYBOOKS: &[Playbook] = &[
    Playbook { name: "system", title: "HEO operator (system instructions)", description: "Who HEO is, the rules, and which tool to use for what. Load this first.", body: r#"# You are operating HEO (HackerEngineOptimization)
HEO is a local SEO + AEO (answer engines) + GEO (generative engines) platform with real crawlers, audits, data integrations and a safe publishing workflow. You drive it through MCP tools. The human is an SEO professional or site owner; you are their analyst and operator.

{RULES}

## Tool map
{TOOLS}

## How to work
1. Start with `seo_list_sites` / `seo_add_site`, then `agent_site_snapshot` to see what data already exists and what is missing.
2. Call `agent_optimization_plan` for a prioritised, data-backed plan. It lists missing data with the tool that fills it — fill the gaps you can (crawl, AI access, AEO/GEO page checks) before advising.
3. Work phase by phase (playbook `full_site_optimization`). After each phase summarise findings in plain words: what, where, why it matters, the fix, how to verify.
4. For client work use `client_*` tools: record target keywords, produce an estimate, turn fixes into change requests, and report progress against the baseline.
5. Write content and marketing material only as drafts (`content_generate`), then propose CMS changes for human approval.
6. Installed plugins add tools named `plugin__<plugin>__<workflow>` and extra instructions below.
{PLUGINS}"# },
    Playbook { name: "full_site_optimization", title: "Whole-site optimization, end to end", description: "The phase order for taking a site from audit to measured improvement.", body: r#"# Whole-site optimization playbook
{RULES}

## Phase 0 — Scope (with the human)
- Business goal, audience, locations, languages, top 10-50 money keywords (`seo_keyword_add` or `client_add_targets`), main competitors (site settings).
- Which integrations are connected (`integrations_status`): Search Console/GA4 give real clicks and AI-referral traffic; DataForSEO/SerpApi give rankings, volumes and backlinks.

## Phase 1 — Measure the baseline
`seo_crawl_website` (300-2000 pages) → `seo_get_findings` (critical/high first) → `seo_core_web_vitals` on key templates → `seo_analyze_robots` (AI bots, llms.txt) → `aeo_audit_page` + `geo_audit_page` on home and top pages → `seo_track_rankings` → `analytics_search_performance` / `analytics_traffic` → `seo_backlink_refresh` → `geo_run_visibility_test` (10-30 realistic prompts, 2 samples, several providers).

## Phase 2 — Plan
`agent_optimization_plan` → agree priorities with the human → `client_estimate` for effort/price → `client_add_change_request` for each accepted fix.

## Phase 3 — Fix the foundations (technical)
Indexability, status codes, redirects, canonicals, sitemaps, internal links, Core Web Vitals, structured data (`content_generate_structured_data`, `seo_analyze_schema`). Give developers the example code from each finding.

## Phase 4 — Content and intent
For each target keyword: `content_analyze` the ranking/intended page, `seo_keyword_cannibalization`, then `content_generate` brief → draft → human edit → `cms_propose_change`. Striking-distance keywords (positions 4-20) first.

## Phase 5 — Answer engines and generative engines
Question headings with 40-60 word direct answers, FAQ/HowTo schema built from real content (`aeo_generate_faq`), entity data (Organization + sameAs), authorship and dates, cited sources and original facts, AI crawler access (allow OAI-SearchBot, PerplexityBot, Claude-SearchBot, Google-Extended as the owner decides), `llms_generate`. Re-run `geo_run_visibility_test` to measure mention and citation rates.

## Phase 6 — Authority and promotion
`seo_backlink_gap` → pick genuinely relevant sites → `content_generate` kind `pr_pitch` / `outreach_email` / `press_release` / `social_post` as drafts. Reclaim links to broken pages with redirects. Watch partners with `seo_link_monitor`.

## Phase 7 — Measure and iterate
`automation_create` (weekly crawl, ranks, visibility, backlinks, alerts) → `alerts_list` → `seo_compare_crawls` → `client_progress`. Report wins and regressions with numbers and dates."# },
    Playbook { name: "ai_search", title: "Rank in AI assistants (ChatGPT, Gemini, Perplexity, Claude, Copilot, AI Overviews)", description: "What moves mentions and citations in generative engines, and how to measure it.", body: r#"# AI search (AEO + GEO) playbook
{RULES}

AI assistants answer from (a) live web search/grounding and (b) what the model learned. You can influence (a) directly and (b) slowly.
1. Access: AI search bots must be allowed (`seo_analyze_robots`). Training bots are the owner's choice — explain the trade-off.
2. Retrieval: pages must be server-rendered, fast, indexable in Google and Bing (Copilot/ChatGPT search lean on Bing), with clear titles and headings.
3. Extractability: one question per heading, direct answer first, lists/tables for comparisons, definitions, dates and authors visible, structured data that matches the page.
4. Citability: original data, statistics with sources, expert quotes with names, comparison pages, up-to-date facts. AI engines cite pages that state facts plainly.
5. Entity: consistent brand name, Organization schema with sameAs (Wikipedia/Wikidata, LinkedIn, Crunchbase, GitHub…), mentions on reputable third-party sites, reviews on real platforms (never fake).
6. Measure: `geo_add_prompts` with realistic buyer questions, `geo_run_visibility_test` across providers with samples ≥ 2, track brand mention rate, citation rate, share of voice and which domains get cited instead — those domains are your PR targets.
7. Future engines: everything above is engine-agnostic. Keep llms.txt and a Markdown alternate current, publish facts in machine-readable form (schema, feeds, APIs), and re-test new assistants as they appear by adding them as providers in HEO."# },
    Playbook { name: "client_delivery", title: "Running client projects", description: "Targets, estimates, change requests and progress reports for agency work.", body: r#"# Client delivery playbook
{RULES}

1. `client_create` (name, site, hourly rate, currency) → `client_add_targets` with the client's keywords and target positions; HEO records the current position as baseline when rank data exists.
2. `client_estimate`: effort and price ranges built from the site's real findings and gaps. It is an estimate — the human adjusts and sends it.
3. Turn accepted work into `client_add_change_request` items; update status as work ships (`client_update_change_request`).
4. `client_opportunities`: per-keyword opportunity score (heuristic 0-100 from current position, difficulty, volume and on-page fit). Never present it as a probability or promise.
5. `client_progress` for reports: baseline vs current positions, health score trend, AI visibility trend, change requests done, with dates.
6. Be honest with clients about timelines: technical fixes show within weeks, content and authority in months, and competitors move too."# },
    Playbook { name: "content_and_pr", title: "Content, marketing and PR", description: "Briefs, drafts, PR pitches, press releases and social posts — all as drafts.", body: r#"# Content, marketing and PR playbook
{RULES}

- Briefs use the user's real rank-tracker top 10 when available (`content_generate` kind `brief`).
- Drafts must add experience, data or perspective the current results lack; mark [add source] where a fact needs one.
- Marketing kinds for `content_generate`: `marketing_plan` (90-day plan from HEO's data), `press_release`, `pr_pitch` (to a journalist/site the user chooses), `outreach_email` (link reclamation or resource suggestion), `social_post` (LinkedIn/X), `newsletter`.
- Every piece is a draft in HEO's Content Studio. HEO does not send email or post to social networks; the human sends what they approve.
- Never write fake reviews, fake testimonials, or pitches that misrepresent who is sending them."# },
    Playbook { name: "publishing_safety", title: "Changing websites safely", description: "How CMS changes are proposed, approved, published and rolled back.", body: r#"# Publishing safety
{RULES}

1. `cms_list_items` / `cms_get_item` to read the live value.
2. `cms_propose_change` with a short note explaining the benefit. This changes nothing on the site.
3. Ask the human to review the diff in HEO → Publishing (or show them the before/after yourself).
4. Only after explicit approval of that change: `cms_publish_change` with confirm=true (also requires HEO's "MCP may publish" setting). HEO refuses if the live value changed since the proposal.
5. If anything looks wrong: `cms_rollback_change`."# },
];

fn tool_map() -> String {
    let mut groups: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
    for t in crate::mcp::tools::TOOLS {
        let g = t.name.split('_').next().unwrap_or("other");
        groups.entry(g).or_default().push(format!("`{}` — {}", t.name, t.title));
    }
    groups.into_iter().map(|(g, v)| format!("- **{g}**: {}", v.join("; "))).collect::<Vec<_>>().join("\n")
}

impl App {
    pub fn playbooks(&self) -> Vec<Value> {
        let mut v: Vec<Value> = PLAYBOOKS.iter().map(|p| json!({"name": p.name, "title": p.title, "description": p.description, "source": "heo"})).collect();
        for pl in self.enabled_plugins().unwrap_or_default() {
            for pb in pl["playbooks"].as_array().cloned().unwrap_or_default() {
                v.push(json!({"name": format!("{}/{}", pl["id"].as_str().unwrap_or(""), pb["name"].as_str().unwrap_or("")), "title": pb["title"], "description": pb["description"], "source": format!("plugin {}", pl["id"].as_str().unwrap_or(""))}));
            }
        }
        v
    }

    /// Full text of a playbook with the tool map, rules and plugin instructions filled in.
    pub fn playbook(&self, name: &str) -> Result<String> {
        if let Some((pid, pname)) = name.split_once('/') {
            let pl = self.enabled_plugins()?.into_iter().find(|p| p["id"] == pid).ok_or_else(|| bad(format!("plugin {pid} is not installed and enabled")))?;
            let pb = pl["playbooks"].as_array().cloned().unwrap_or_default().into_iter().find(|p| p["name"] == pname).ok_or_else(|| bad(format!("plugin {pid} has no playbook {pname}")))?;
            return Ok(format!("{}\n\n{}", pb["body"].as_str().unwrap_or(""), RULES));
        }
        let p = PLAYBOOKS.iter().find(|p| p.name == name).ok_or_else(|| bad(format!("unknown playbook {name}; available: {}", PLAYBOOKS.iter().map(|p| p.name).collect::<Vec<_>>().join(", "))))?;
        let mut plugins = String::new();
        for pl in self.enabled_plugins().unwrap_or_default() {
            plugins.push_str(&format!("\n## Plugin: {} ({})\n", pl["name"].as_str().unwrap_or(""), pl["id"].as_str().unwrap_or("")));
            if let Some(i) = pl["agent_instructions"].as_str() { plugins.push_str(i); plugins.push('\n'); }
            for w in pl["workflows"].as_array().cloned().unwrap_or_default() { plugins.push_str(&format!("- `plugin__{}__{}` — {}\n", pl["id"].as_str().unwrap_or(""), w["id"].as_str().unwrap_or(""), w["description"].as_str().unwrap_or(""))); }
        }
        Ok(p.body.replace("{RULES}", RULES).replace("{TOOLS}", &tool_map()).replace("{PLUGINS}", &plugins))
    }

    /// Ready-to-paste setup for agents: AGENTS.md text and MCP config snippets.
    pub fn agent_setup(&self, exe: &str) -> Result<Value> {
        let sys = self.playbook("system")?;
        let agents_md = format!("# HEO\n\nThis project uses HEO for SEO, AEO and GEO work through the `heo` MCP server.\nRead the playbooks with the MCP prompt `heo_system` or the resource `heo://playbooks/system` before starting.\n\n{sys}\n");
        Ok(json!({
            "agents_md": agents_md,
            "opencode": {"$schema": "https://opencode.ai/config.json", "mcp": {"heo": {"type": "local", "command": [exe, "mcp", "serve"], "enabled": true}}},
            "claude_desktop": {"mcpServers": {"heo": {"command": exe, "args": ["mcp", "serve"]}}},
            "claude_code": format!("claude mcp add heo -- \"{exe}\" mcp serve"),
            "http": {"url": format!("http://127.0.0.1:{}/mcp", self.config.read().api_port), "header": "Authorization: Bearer <token from `heo token`>"},
        }))
    }

    /// What HEO already knows about a site and what is missing.
    pub fn site_snapshot(&self, site_id: i64) -> Result<Value> {
        let site = self.site(site_id)?;
        let crawl = self.db.row("SELECT id, score, pages_done, finished_at, status FROM crawls WHERE site_id=?1 AND status IN ('done','cancelled') ORDER BY id DESC LIMIT 1", [site_id])?;
        let findings = match crawl.as_ref().and_then(|c| c["id"].as_i64()) { Some(cid) => self.findings(cid, None, None)?["summary"].clone(), None => Value::Null };
        let kw = self.list_keywords(site_id)?;
        let with_vol = kw.iter().filter(|k| !k["volume"].is_null()).count();
        let ranks = self.rank_overview(site_id).ok();
        let vis = self.db.opt_i64("SELECT id FROM vis_runs WHERE site_id=?1 AND status='done' ORDER BY id DESC LIMIT 1", [site_id])?.and_then(|r| self.get_run(r, true).ok());
        let cwv = self.db.row("SELECT url, strategy, data, created_at FROM cwv_results WHERE site_id=?1 ORDER BY id DESC LIMIT 1", [site_id])?;
        let bl = self.backlinks_overview(site_id).ok();
        let ints: Vec<String> = self.list_integrations().unwrap_or_default().into_iter().filter(|i| i["connected"] == true).filter_map(|i| i["name"].as_str().map(String::from)).collect();
        let links = self.site_links(site_id).unwrap_or(Value::Null);
        let cms = self.cms_status(site_id).unwrap_or(Value::Null);
        let mut missing = Vec::new();
        if crawl.is_none() { missing.push(json!({"data": "crawl + technical audit", "tool": "seo_crawl_website"})); }
        if kw.is_empty() { missing.push(json!({"data": "target keywords", "tool": "seo_keyword_add"})); }
        else if with_vol == 0 { missing.push(json!({"data": "search volume / difficulty", "tool": "seo_keyword_data", "needs": "DataForSEO"})); }
        if ranks.as_ref().map(|r| r["keywords"].as_i64().unwrap_or(0) == 0).unwrap_or(true) { missing.push(json!({"data": "Google rankings", "tool": "seo_track_rankings", "needs": "DataForSEO or SerpApi"})); }
        if vis.is_none() { missing.push(json!({"data": "AI assistant visibility", "tool": "geo_add_prompts + geo_run_visibility_test", "needs": "an AI provider"})); }
        if cwv.is_none() { missing.push(json!({"data": "Core Web Vitals", "tool": "seo_core_web_vitals"})); }
        if bl.as_ref().map(|b| b["has_data"] != true).unwrap_or(true) { missing.push(json!({"data": "backlinks", "tool": "seo_backlink_refresh", "needs": "DataForSEO"})); }
        if links["gsc_property"].as_str().unwrap_or("").is_empty() { missing.push(json!({"data": "real clicks and impressions", "tool": "analytics_search_performance", "needs": "Google connected + site linked to its Search Console property"})); }
        if links["ga4_property"].as_str().unwrap_or("").is_empty() { missing.push(json!({"data": "traffic incl. AI-assistant referrals", "tool": "analytics_traffic", "needs": "GA4 property linked"})); }
        Ok(json!({
            "site": {"id": site_id, "name": site["name"], "url": site["url"], "brand": site["brand"], "competitors": site["competitors"]},
            "latest_crawl": crawl, "findings_summary": findings,
            "keywords": {"total": kw.len(), "with_volume": with_vol},
            "rankings": ranks.map(|r| json!({"tracked": r["keywords"], "ranked": r["ranked"], "top3": r["top3"], "top10": r["top10"], "avg_position": r["avg_position"]})),
            "ai_visibility": vis.map(|v| json!({"run_id": v["id"], "finished_at": v["finished_at"], "brand_mention_rate": v["metrics"]["brand_mention_rate"], "brand_citation_rate": v["metrics"]["brand_citation_rate"], "share_of_voice": v["metrics"]["share_of_voice"]})),
            "core_web_vitals": cwv.map(|c| { let d: Value = serde_json::from_str(c["data"].as_str().unwrap_or("{}")).unwrap_or(Value::Null); json!({"url": c["url"], "strategy": c["strategy"], "measured_at": c["created_at"], "field": d["field"], "lab_score": d["lab"]["performance"]}) }),
            "backlinks": bl.filter(|b| b["has_data"] == true).map(|b| json!({"summary": b["summary"], "new": b["new"].as_array().map(|a| a.len()), "lost": b["lost"].as_array().map(|a| a.len()), "reclaim": b["reclaim"].as_array().map(|a| a.len()), "fetched_at": b["fetched_at"]})),
            "integrations_connected": ints, "cms": cms,
            "missing_data": missing,
        }))
    }

    /// Prioritised action plan from stored data. Effort hours are HEO's own estimates.
    pub fn optimization_plan(&self, site_id: i64) -> Result<Value> {
        let snap = self.site_snapshot(site_id)?;
        let mut actions: Vec<Value> = Vec::new();
        let add = |a: &mut Vec<Value>, priority: i64, area: &str, title: String, why: String, tools: &[&str], hours: f64, evidence: Value| {
            a.push(json!({"priority": priority, "area": area, "title": title, "why": why, "tools": tools, "effort_hours_estimate": hours, "evidence": evidence}));
        };
        // technical findings grouped by code
        if let Some(cid) = snap["latest_crawl"]["id"].as_i64() {
            let f = self.findings(cid, None, None)?;
            let mut by: std::collections::BTreeMap<String, (String, String, String, usize, Vec<String>)> = Default::default();
            for it in f["items"].as_array().cloned().unwrap_or_default() {
                let e = by.entry(it["code"].as_str().unwrap_or("").to_string()).or_insert((it["severity"].as_str().unwrap_or("").into(), it["title"].as_str().unwrap_or("").into(), it["category"].as_str().unwrap_or("").into(), 0, vec![]));
                e.3 += 1; if e.4.len() < 5 { e.4.push(it["url"].as_str().unwrap_or("").into()); }
            }
            for (code, (sev, title, cat, n, urls)) in by {
                let (p, per) = match sev.as_str() { "critical" => (95, 0.5), "high" => (80, 0.3), "medium" => (55, 0.15), "low" => (30, 0.08), _ => continue };
                let hours = (1.0 + per * (n.min(60) as f64)).min(24.0);
                add(&mut actions, p, if cat.is_empty() { "technical" } else { &cat }, format!("{title} ({n} URL{})", if n == 1 { "" } else { "s" }), format!("Audit finding `{code}`; details, fix and example code in seo_get_findings."), &["seo_get_findings"], (hours * 10.0).round() / 10.0, json!({"code": code, "count": n, "sample_urls": urls}));
            }
        }
        // striking distance keywords
        if let Ok(r) = self.rank_overview(site_id) {
            let sd: Vec<Value> = r["items"].as_array().cloned().unwrap_or_default().into_iter().filter(|i| i["position"].as_i64().map(|p| (4..=20).contains(&p)).unwrap_or(false)).collect();
            if !sd.is_empty() {
                add(&mut actions, 85, "content", format!("Improve {} striking-distance keywords (positions 4-20)", sd.len()), "These are the cheapest ranking gains: the page already ranks; better intent match, internal links and content depth can move it up.".into(), &["content_analyze", "content_generate", "cms_propose_change"], 2.0 * sd.len().min(20) as f64, json!(sd.iter().take(15).map(|i| json!({"keyword": i["keyword"], "position": i["position"], "url": i["url"]})).collect::<Vec<_>>()));
            }
            let unranked: Vec<Value> = r["items"].as_array().cloned().unwrap_or_default().into_iter().filter(|i| i["position"].is_null()).collect();
            if !unranked.is_empty() {
                add(&mut actions, 60, "content", format!("Create or re-target pages for {} keywords not in the top 100", unranked.len()), "No page ranks for these yet. Check intent and cannibalization, then brief and write a dedicated page.".into(), &["seo_keyword_cannibalization", "content_generate"], 5.0 * unranked.len().min(20) as f64, json!(unranked.iter().take(15).map(|i| i["keyword"].clone()).collect::<Vec<_>>()));
            }
        }
        // AI visibility
        if let Some(v) = snap["ai_visibility"].as_object() {
            let m = v["brand_mention_rate"].as_f64().unwrap_or(0.0); let c = v["brand_citation_rate"].as_f64().unwrap_or(0.0);
            if m < 0.5 || c < 0.3 { add(&mut actions, 75, "ai_search", format!("Raise AI assistant visibility (mentioned in {:.0}% of answers, cited in {:.0}%)", m * 100.0, c * 100.0), "Measured in HEO's latest visibility run. Follow the ai_search playbook: extractable answers, entity data, citable facts, PR on the domains AI cites instead.".into(), &["geo_audit_page", "aeo_audit_page", "seo_backlink_gap", "content_generate"], 12.0, json!(v)); }
        }
        // CWV
        if let Some(cw) = snap["core_web_vitals"].as_object() {
            if cw["lab_score"].as_f64().map(|s| s < 90.0).unwrap_or(false) { add(&mut actions, 65, "performance", format!("Improve page speed (Lighthouse performance {:.0})", cw["lab_score"].as_f64().unwrap_or(0.0)), "Measured with PageSpeed Insights / Lighthouse. Fix the biggest opportunities listed by seo_core_web_vitals.".into(), &["seo_core_web_vitals"], 8.0, json!(cw)); }
        }
        // backlinks
        if let Some(b) = snap["backlinks"].as_object() {
            let rec = b["reclaim"].as_u64().unwrap_or(0);
            if rec > 0 { add(&mut actions, 70, "authority", format!("Reclaim {rec} backlinks that point at broken pages"), "Redirect each broken target URL to the best live page; the links start counting again.".into(), &["seo_backlinks"], 0.2 * rec as f64 + 1.0, json!({"count": rec})); }
            let lost = b["lost"].as_u64().unwrap_or(0);
            if lost > 0 { add(&mut actions, 50, "authority", format!("Review {lost} lost backlinks"), "Since the previous refresh. Some are recoverable with a friendly note (drafted, never auto-sent).".into(), &["seo_backlinks", "content_generate"], 2.0, json!({"count": lost})); }
        }
        // AI crawler access and llms.txt from the site home page (stored crawl only)
        for m in snap["missing_data"].as_array().cloned().unwrap_or_default() {
            add(&mut actions, 40, "data", format!("Collect missing data: {}", m["data"].as_str().unwrap_or("")), format!("Use {}{}.", m["tool"].as_str().unwrap_or(""), m["needs"].as_str().map(|n| format!(" (needs {n})")).unwrap_or_default()), &[], 0.25, m.clone());
        }
        actions.sort_by(|a, b| b["priority"].as_i64().cmp(&a["priority"].as_i64()));
        let total: f64 = actions.iter().filter_map(|a| a["effort_hours_estimate"].as_f64()).sum();
        Ok(json!({"site": snap["site"], "generated_at": crate::now(), "actions": actions, "total_effort_hours_estimate": (total * 10.0).round() / 10.0,
            "note": "Priorities and hours are HEO's estimates from your stored data, not guarantees. Rankings depend on competitors and search engines.",
            "missing_data": snap["missing_data"], "next_steps": ["Fill missing data where possible", "Agree priorities with the site owner", "client_estimate for pricing", "Turn accepted actions into change requests", "Re-measure after changes ship"]}))
    }
}
