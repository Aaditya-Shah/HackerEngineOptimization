# Repository audit

Audit date: 2026-12-28. Scope: the 39 repositories on the owner's list, plus extra projects found in the three directory lists.

## How this was gathered (read first)

- **The GitHub REST API (`gh api`) was refused for every repository in this session.** It answered "GitHub access to this repository is not enabled for this session". So nothing here comes from the API's JSON.
- What was used instead:
  - **Anonymous shallow git reads** of each public repo, with no blobs fetched until needed. These are served by the session's git proxy. They gave: whether the repo exists, the date of the newest commit on the default branch, the file tree, the README and the licence file text.
  - **GitHub's public repo pages, read through a web-fetch service.** These gave the star count, whether an "archived" banner shows, and the licence named in the sidebar. These are cached copies, dated between 2026-09-30 and 2026-12-22. Treat the star counts as approximate.
- **Licence**: the SPDX id was read from the licence file text, and from `Cargo.toml`, `package.json` or `pyproject.toml` where they have one. Where GitHub's sidebar disagrees, both are noted.
- **Last push**: the commit date of the newest commit on the default branch. This is a close stand-in for `pushed_at`, but not the same field.
- **Main language**: the file extension with the most source files in the tree. GitHub counts bytes, so its answer can differ.
- Some fields could not be read because the fetch service hit its rate limit: stars and archived status for gigerIT/serpbear and 7and1/geo-aeo-tracker, and stars for clap. These are marked "n/r" (not retrieved). Their git reads worked, so we know both repos exist and are active.
- **Every README and file was treated as untrusted data.** No source code from any repo has been copied into these docs.

**Result: 39 of 39 repos exist. 0 show an archived banner** (2 could not be checked). Two are stale: firecrawl/create-llmstxt-py (last commit June 2025) and Blimeo/llms-txt-generator (September 2025).

**HEO strategy key:** A = native Rust reimplementation · B = compatible library integration (link the crate or library) · C = adapter/API integration (call it as an external tool or service) · D = reference-only.

---

## 1. Directories

### serpapi/awesome-seo-tools
- URL: https://github.com/serpapi/awesome-seo-tools · exists: yes · archived: no
- Last push: 2026-11-02 · Language: Markdown only · Licence: **none** (no licence file; sidebar shows none) · Stars: ~1.2k
- What it does: a curated list of SEO tools, mostly commercial SaaS. Sections: all-in-one, keyword research, backlinks, content optimisation, rank tracking, GEO/AI visibility, technical, local, analytics, extensions, validators, OG/social.
- CLI/MCP/DB: n/a (it's a list). It does mention a few MCP servers.
- Limitations: mostly links to paid tools; only about 8 entries are open-source GitHub projects.
- **HEO strategy: D** (use for market and competitor research).

### deeflect/awesome-geo
- URL: https://github.com/deeflect/awesome-geo · exists: yes · archived: no
- Last push: 2026-12-24 · Language: Markdown + a little TypeScript (list tooling) · Licence: **CC0-1.0** · Stars: ~18
- What it does: a large GEO resource list with star counts. Sections: GEO research, the llms.txt ecosystem, AI crawler management, GEO monitoring/tracking tools, structured data, agent-readable content, agent skills and MCP servers, AI crawler user agents, and citation-worthy platforms.
- CLI/MCP/DB: n/a.
- Limitations: low stars and one maintainer; its star counts are snapshots.
- **HEO strategy: D.** It is the best single source for the "GEO monitoring" competitor landscape (see Extra projects below).

### i365dev/awesome-seo
- URL: https://github.com/i365dev/awesome-seo · exists: yes · archived: no
- Last push: 2026-12-12 · Language: Markdown · Licence: **MIT** · Stars: ~2.8k
- What it does: an educational SEO list covering basic concepts, the SEO improvement loop, tutorials, tools (Search Console, Lighthouse, advertools), and "AI Search, GEO and Agent Accessibility". That section splits verified guidance from experimental practice, and adds CDN/WAF notes and analytics cautions.
- CLI/MCP/DB: n/a.
- Limitations: few concrete tools.
- **HEO strategy: D** (useful for HEO's in-app help texts and for the "verified vs experimental" labelling idea).

## 2. Crawling / technical SEO

### janreges/siteone-crawler
- URL: https://github.com/janreges/siteone-crawler · exists: yes · archived: no
- Last push: 2026-09-27 · Language: **Rust** (it was rewritten from PHP+Swoole) · Licence: **MIT** · Stars: ~981
- What it does: a website analyser, cloner and converter shipped as one native binary. It crawls whole sites and their assets. It reports status codes, redirects, 404s, slowest and fastest URLs, SEO/OpenGraph, security headers, accessibility and performance. It can produce:
  - a self-contained HTML report with a 0–10 quality score
  - JSON and text output
  - an offline static clone
  - a website-to-Markdown export, as single or multiple files
  - sitemap.xml and sitemap.txt
  - email summaries
  - load testing and cache warming
  - a CI quality gate (non-zero exit when thresholds fail)
  - optional browser rendering and an optional AI assistant
- CLI: yes, plus an interactive wizard with 11 presets. MCP: not in README. DB: none (file outputs).
- Limitations: it is an audit tool, not a tracking platform. No history, no multi-site dashboard.
- **HEO strategy: A** (the closest architectural reference for a Rust crawler; MIT, so ideas and even code may be reused with notice, but we plan our own). **B** is possible if it ever ships a library crate.

### SafrowLabs/codoSEO
- URL: https://github.com/SafrowLabs/codoSEO · exists: yes · archived: no
- Last push: 2026-12-23 · Language: **Rust** · Licence: **AGPL-3.0-only** · Stars: ~16
- What it does: an SEO crawler and site auditor in Rust. It runs 120 SEO checks, grouped as:
  - response, indexability, on-page, content, links, technical, sitemap
  - social/schema, canonicals/hreflang/pagination, near-duplicates, site policy

  Alongside those it runs **9 AI/GEO checks** and **9 WCAG 2.2 accessibility checks**. The AI/GEO checks are:
  - robots.txt unavailable
  - wanted AI bots blocked / unwanted bots not blocked
  - markup that keeps pages out of AI answers
  - a synthetic fetch with a bot's user agent being blocked or challenged
  - an empty app shell in the served HTML
  - an adopted llms.txt that stopped serving
  - missing Content-Signal in robots.txt
  - no Markdown version via `Accept: text/markdown`

  It also has health, GEO and accessibility scores, audit diffing, CI fail-on rules, and a GitHub Action.
- CLI: yes (`crawl`, `check`, `diff`). **MCP: yes** (local stdio server and a hosted one). DB: the web app uses Postgres + Redis. It also has a REST API and alerting to email, Slack, Discord and webhooks.
- Limitations: AGPL. Its strongest features (AI-access judging, hosted MCP) are tied to its SaaS.
- **HEO strategy: D** (AGPL, so clean-room only). It is HEO's most direct Rust competitor; use its check catalogue as a feature checklist, not as code.

### SEOptimize-LLC/SEO-Audits
- URL: https://github.com/SEOptimize-LLC/SEO-Audits · exists: yes · archived: no · **a GitHub fork of StJudeWasHere/seonaut**
- Last push: 2025-09-16 · Language: Go (+ SQL migrations) · Licence: **MIT** (SEOnaut's) · Stars: 0
- What it does: SEOnaut, a self-hosted web SEO auditor. It crawls a site and rates issues as critical, high or low: broken links, redirects and loops, missing or duplicate meta tags, heading order, and so on. It draws charts with ECharts.
- CLI: no (web app). MCP: no. DB: **MySQL**.
- Limitations: a stale fork with no changes of note. Upstream StJudeWasHere/seonaut (~897 stars, last commit 2026-10-08) is the one to follow.
- **HEO strategy: D** (use upstream for the issue taxonomy and severity model).

### JustinBeckwith/linkinator
- URL: https://github.com/JustinBeckwith/linkinator · exists: yes · archived: no
- Last push: 2026-11-27 · Language: TypeScript · Licence: **MIT** · Stars: ~1.3k
- What it does: a broken-link checker for live sites, local HTML and Markdown. It checks every link-bearing element, not just `<a>`. It handles redirects, relative and absolute URLs, skip regexes, concurrency, recursion and a config file. Ships as a library, a CLI, standalone binaries and Docker.
- CLI: yes. **MCP: yes**, via a companion repo (linkinator-mcp). DB: none.
- Limitations: links only; no SEO checks.
- **HEO strategy: A** (link checking is a small, core crawler feature to build natively).

### GoogleChrome/lighthouse
- URL: https://github.com/GoogleChrome/lighthouse · exists: yes · archived: no
- Last push: 2026-12-24 · Language: JavaScript · Licence: **Apache-2.0** · Stars: ~31.2k
- What it does: audits pages for performance, accessibility, best practices and SEO. Its SEO audits cover canonical, crawlable anchors, hreflang, HTTP status, is-crawlable, link text, meta description, robots.txt and structured data.
- New: an **"agentic" category** with llms.txt, an agent accessibility tree, and ARD schema audits.
- CLI: yes; also a Node module and part of Chrome DevTools. MCP: no. DB: none.
- Limitations: needs headless Chrome; scores one page at a time.
- **HEO strategy: C.** Shell out to the `lighthouse` CLI, or read PageSpeed Insights API JSON, for Core Web Vitals. Mirror its SEO and agentic audit list natively (A) for the HTML-only checks.

### GoogleChrome/lighthouse-ci
- URL: https://github.com/GoogleChrome/lighthouse-ci · exists: yes · archived: no
- Last push: 2026-12-17 · Language: JavaScript · Licence: **Apache-2.0** · Stars: ~7.2k
- What it does: runs Lighthouse in CI, with assertions/budgets, upload, a historical comparison server and a diff UI.
- CLI: yes (`lhci`). MCP: no. DB: the LHCI server stores to SQLite, Postgres or MySQL.
- Limitations: Lighthouse only.
- **HEO strategy: D/C.** Its model (assertions plus a history server) is a reference for HEO's CI gate. HEO can also read LHCI JSON.

### scrapy/scrapy
- URL: https://github.com/scrapy/scrapy · exists: yes · archived: no
- Last push: 2026-12-26 · Language: Python · Licence: **BSD-3-Clause** · Stars: ~65.4k
- What it does: a general crawling and scraping framework. It has spiders, middlewares, pipelines, AutoThrottle, robots.txt handling, feed exports and request scheduling.
- CLI: yes (`scrapy`). MCP: no. DB: none built in.
- Limitations: Python; a framework, not an SEO tool.
- **HEO strategy: D** (use its design for politeness, autothrottle, middleware and pipelines, built in Rust on tokio/reqwest/tower).

### firecrawl/firecrawl
- URL: https://github.com/firecrawl/firecrawl · exists: yes · archived: no
- Last push: 2026-12-25 · Language: TypeScript (+ SDKs in Python, Java, PHP and more) · Licence: **AGPL-3.0** (SDKs may differ) · Stars: ~222k (as shown)
- What it does: a web data API for agents. It does scrape, crawl, map, search and act on pages, and outputs clean Markdown and structured extraction. Ships as a local binary with an MCP server, a cloud service, or self-hosted.
- CLI: yes. **MCP: yes**. DB: self-hosting uses Postgres + Redis.
- Limitations: AGPL core; the cloud features are paid.
- **HEO strategy: C** (an optional adapter to the Firecrawl API or a local binary for JS-heavy sites; no code reuse).

### eliasdabbas/advertools
- URL: https://github.com/eliasdabbas/advertools · exists: yes · archived: no
- Last push: 2026-06-30 · Language: Python · Licence: **MIT** · Stars: ~1.5k
- What it does: a toolkit of independent functions for marketers:
  - an SEO crawler (Scrapy-based) plus crawl analytics
  - robots.txt and sitemap parsers, a header and image spider
  - log-file parsing and reverse-DNS bot verification
  - URL analysis, SERP collection (Google CSE, YouTube, and a new Claude SERP module)
  - keyword generation, word frequency, emoji and regex extraction, a knowledge graph API
- CLI: yes. MCP: no. DB: none (pandas DataFrames).
- Limitations: Python, analyst-oriented, no UI.
- **HEO strategy: A** (an excellent checklist of small utilities to build natively: robots.txt testing, sitemap-to-table, log analysis with verified bots, URL dissection).

## 3. Keywords / rank tracking

### towfiqi/serpbear
- URL: https://github.com/towfiqi/serpbear · exists: yes · archived: no
- Last push: 2026-10-30 · Language: TypeScript (Next.js) · Licence: **MIT** · Stars: ~2.2k
- What it does: self-hosted Google rank tracking. It handles unlimited domains and keywords, and emails daily, weekly or monthly position changes. Other features:
  - its own REST API
  - keyword ideas and volume through a Google Ads test account
  - Google Search Console clicks and impressions per keyword
  - a PWA
  - scraping through pluggable SERP APIs (Serper, SerpApi, SearchApi, HasData and others) or your own proxies
- CLI: no. MCP: no. DB: **SQLite**.
- Limitations: Google only; the author's attention has partly moved to another project.
- **HEO strategy: A** (rank tracker with pluggable SERP providers, built natively) + **C** (adapters for SERP APIs and GSC).

### gigerIT/serpbear
- URL: https://github.com/gigerIT/serpbear · exists: yes · archived: n/r
- Last push: 2026-03-27 · Language: TypeScript · Licence: **MIT** (inherited) · Stars: n/r
- What it does: a maintained fork of SerpBear. It adds:
  - smart multi-page scraping, with per-domain controls over how many result pages are scraped
  - hardened auth and API keys, atomic settings writes
  - refresh coordination, a locked retry queue
  - request IDs and DB indexes
- CLI/MCP: no. DB: SQLite.
- Limitations: a fork; same scope as upstream.
- **HEO strategy: D** (its operational hardening list is a good checklist for HEO's own tracker).

### seopanel/Seo-Panel
- URL: https://github.com/seopanel/Seo-Panel · exists: yes · archived: no
- Last push: 2026-11-17 · Language: PHP · Licence: **GPL-2.0-or-later** · Stars: ~155
- What it does: a long-running, multi-user SEO control panel. Modules: keyword rank, backlinks, site auditor, sitemap, PageSpeed, MOZ/DataForSEO, Google Analytics/Search Console, directory submission, saturation checker, schema generator, reviews, social media, alerts, reports, plugins and API. Its controllers now include **AI visibility, AI overview, AI perception, local AI and MCP**.
- CLI: no (web app). MCP: has an MCP controller. DB: **MySQL**.
- Limitations: GPL, an old PHP codebase, default-credentials install.
- **HEO strategy: D** (module list as a feature map only).

## 4. AEO / GEO trackers

### danishashko/geo-aeo-tracker
- URL: https://github.com/danishashko/geo-aeo-tracker · exists: yes · archived: no
- Last push: 2026-12-18 · Language: TypeScript (Next.js 16) · Licence: **MIT** · Stars: ~341
- What it does: an AI-visibility prompt tracker for ChatGPT, Gemini and Google AI Mode, collected through Bright Data scrapers. Features:
  - prompt hub with `{brand}` placeholders, persona fan-out, niche query generator
  - answers browser, citations by domain, citation gaps with outreach briefs
  - competitor battlecards, country-scoped runs
  - drift alerts and scheduled runs
  - a 20-check AEO page audit
  - "SRO" analysis and "Rank Signal" A/B passage tests
- CLI: yes (`npx geo-aeo-tracker`, with a `--min-score` CI gate). **MCP: yes** (`/api/mcp`, 4 tools). DB: browser IndexedDB, optional Supabase/Postgres KV.
- Limitations: depends on paid Bright Data and OpenRouter; sentiment is a simple word list.
- **HEO strategy: A** (clean, native GEO tracker; MIT allows reuse with notice, but we write our own).

### 7and1/geo-aeo-tracker
- URL: https://github.com/7and1/geo-aeo-tracker · exists: yes · archived: n/r
- Last push: 2026-03-16 · Language: TypeScript · Licence: **no licence file** (its README says "MIT") · Stars: n/r
- What it does: an earlier copy of the same project. Its README clones danishashko's older repo name. It has 12 tabs and tracks 6 engines (ChatGPT, Perplexity, Gemini, Copilot, Google AI Overview, Grok). It is local-first (IndexedDB) and uses Bright Data + OpenRouter.
- CLI/MCP: no. DB: IndexedDB/localStorage.
- Limitations: stale copy; licence is unclear without a licence file.
- **HEO strategy: D** (use the upstream danishashko repo instead).

### AI2HU/gego
- URL: https://github.com/AI2HU/gego · exists: yes · archived: no
- Last push: 2026-07-23 · Language: Go (+ Vue 3 UI) · Licence: **GPL-3.0** · Stars: ~108
- What it does: a GEO tracker that schedules prompts across LLM APIs (OpenAI, Anthropic, Ollama, Google, Perplexity Sonar, plus custom providers). It also has:
  - capture of web-search citations from the responses
  - brand tracking with canonical brands and aliases
  - keyword extraction with exclusion words
  - brand-to-citation proximity attribution
  - cron scheduling through an etcd job queue and worker processes
  - JWT roles, a REST API and a CLI
- CLI: yes. MCP: no. DB: **Postgres** (config/auth) + **MongoDB** (responses/analytics); SQLite for older installs only.
- Limitations: GPL; heavy infrastructure (Postgres + Mongo + etcd).
- **HEO strategy: D** (concepts only; clean-room).

### How the GEO trackers measure mentions, citations and share of voice (concepts only)

Shared model: a **project** (brand + aliases + website domains + competitors) × **prompts** (buyer questions, often templated with a brand slot and fanned out by persona or country) × **engines** (an AI product or model) × **runs over time**. Each run stores the answer text and any cited URLs.

- **Brand mention detection** (both trackers):
  - The brand and each alias are matched as whole words: case-insensitive and Unicode-aware, with whitespace-tolerant multi-word terms.
  - Overlapping aliases ("Acme" inside "Acme Inc") count once, as the longest match.
  - gego also runs a general keyword/token extraction over every answer. It then maps tokens to canonical brands through an alias table, so unknown competitors show up as frequent keywords. An admin-managed exclusion-word list removes noise words.
- **Citations**:
  - Cited URLs come from the engine's own search/grounding results (gego reads the provider's returned search URLs; the danishashko tracker reads them from the scraped answer).
  - They are normalised to domains and aggregated as top cited domains and URLs, URLs per query, and a keyword × domain matrix.
  - **"Own-site cited"** is a yes/no flag: does any cited URL fall on the brand's own domains?
  - gego also does **proximity attribution**: it links each brand mention to the nearest inline citation in the text, giving "domains cited near brand X".
  - danishashko adds **citation gaps**: URLs where competitors are cited and the brand is not.
- **Visibility score** (danishashko, 0–100, per answer). An additive heuristic:
  - zero if the brand is not mentioned
  - a base amount for being mentioned
  - a bonus if the first mention is near the start of the answer (prominence/position)
  - a bonus that grows with the number of mentions (frequency)
  - a bonus if the brand's own domain is among the cited sources
  - a bonus for positive or neutral sentiment
  - capped at 100

  Sentiment is a simple lexicon test: count positive vs negative cue words in an answer that mentions the brand; call it positive or negative only when one side clearly outweighs the other. Scores are averaged per prompt, per engine and per country, tracked over time, and alerts fire on a large drift. The CLI can fail CI below a minimum score.
- **Share of voice**:
  - Neither repo publishes a single "SoV" formula. Both expose the inputs: mention counts for the brand and for each competitor per answer, the mention rate (answers that mention the brand ÷ all answers, e.g. "72 of 107"), and the provider/model distribution (gego).
  - HEO should define SoV explicitly. Suggestion: brand mentions ÷ (brand + tracked-competitor mentions), computed per engine, prompt set and period. Also a citation SoV: brand-domain citations ÷ all citations to tracked domains.

## 5. Agent skills / content

### Illyism/seo-skills
- URL: https://github.com/Illyism/seo-skills · exists: yes · archived: no
- Last push: 2026-12-15 · Language: Markdown (SKILL.md) · Licence: **MIT** (LICENSE.md; GitHub's sidebar shows none) · Stars: ~2.1k
- What it does: 32 agent skills (Agent Skills spec), installable as a Claude Code plugin or with `npx skills`. Their outputs are PRs and files rather than reports. Skills include:
  - GSC striking-distance, seo-autopilot (a daily agent keeping state in `seo/`), seo-roast
  - blitz-seo (a 30-day plan for one page), Ahrefs/DataForSEO workflows
  - proof-kb (a fact store), vs/alternatives pages, internal-link graph, domain migration with 301 verification
  - title optimisation, on-page checks, blog refresher, block-ai-scrapers, AI SEO report, directory submissions, Reddit SERP
- CLI/MCP: relies on external MCPs (a hosted GSC MCP, Ahrefs, DataForSEO). DB: none (repo files).
- Limitations: prompts, not software; needs paid data sources.
- **HEO strategy: D** (ideas for HEO's own skill pack and agent workflows).

### RomeoSEO/seo-skills
- URL: https://github.com/RomeoSEO/seo-skills · exists: yes · archived: no
- Last push: 2026-12-04 · Language: Markdown (+ install.sh) · Licence: **MIT** · Stars: ~0 (cached page)
- What it does: 52 skills covering:
  - a start-here router, content inventory, a 90-day plan
  - opportunity research, SERP-overlap topic clusters, intent match
  - technical, on-page and landing-page audits, cannibalisation, internal linking
  - schema, hreflang, image SEO, e-commerce and local
  - AI-specific skills: AI search visibility, AI brand facts, AI-citable pages, AI prompt research, AI shopping visibility, AI traffic analytics, query fan-out coverage, Google AI Overviews audit, reviews for AI answers, a DataForSEO AI tracker, an MCP directory publisher
- CLI/MCP: none of its own. DB: none.
- Limitations: prompt files only.
- **HEO strategy: D** (the widest AEO/GEO workflow taxonomy; use it to name HEO's modules).

### TheCraigHewitt/seomachine
- URL: https://github.com/TheCraigHewitt/seomachine · exists: yes · archived: no
- Last push: 2026-10-23 · Language: Python (+ Markdown commands/agents, a little PHP for WordPress) · Licence: **MIT** · Stars: ~7.6k
- What it does: a Claude Code workspace for long-form SEO content.
  - Commands: research, write, rewrite, analyze, optimize, performance review, publish draft.
  - Agents: content analyser, meta, internal linking, keyword mapping, editor, headline, CRO.
  - Analysis modules: intent detection, keyword density/clustering, readability, a 0–100 SEO quality rating.
  - Integrations: GA4, GSC, DataForSEO.
  - Context files for brand voice and style.
- CLI: via Claude Code. MCP: no. DB: none (folders).
- Limitations: tied to Claude Code and DataForSEO; Python.
- **HEO strategy: D** (the content workflow and "context files" pattern; the content scoring metrics to build natively, A).

### ubersuggest/seo-skills
- URL: https://github.com/ubersuggest/seo-skills · exists: yes · archived: no
- Last push: 2026-10-30 · Language: Markdown (+ an .mjs index builder) · Licence: **Apache-2.0** · Stars: ~4
- What it does: 9 official Ubersuggest skills: AI visibility, competitor analysis, content brief, content demand finder, keyword research, project setup, SEO action plan, foundations, site audit. Most of them call the Ubersuggest remote MCP (OAuth). It ships a generated `skills.json` index and portable skills with tool names that carry no prefix.
- MCP: consumes the remote Ubersuggest MCP. DB: none.
- Limitations: needs an Ubersuggest account.
- **HEO strategy: D** (the packaging pattern: skills.json index plus portable SKILL.md bound to an MCP server; HEO can ship skills that bind to HEO's own MCP).

## 6. llms.txt

**llms.txt format (llmstxt.org, checked 2026-12-28).**
- A Markdown file at `/llms.txt`.
- **H1** with the site or project name: the only required part.
- Optional **blockquote** summary.
- Optional free Markdown details (paragraphs, lists, H3+ subheadings).
- Zero or more **H2 sections**, each with an optional short summary, then a **list of Markdown links** (`- [title](url): optional notes`).

Recent spec changes:
- v2 (Aug 2026):
  - `rel="alternate" type="text/markdown"` links to a page's Markdown version, and `rel="describedby"` links to the llms.txt that covers it
  - `.md` page variants, by appending `.md` or by replacing the extension
  - files in a subpath cover the pages under that path
- **v2.1 (Nov 2026)**:
  - relative links, plus an optional `Base URL:` line
  - **the old "## Optional" section convention was dropped.** HEO's parser should still accept and flag it as legacy, and the generator should not emit it by default (or emit it only on request).
- `llms-full.txt`, the full concatenated content, is a widely used convention but not part of the spec.

### firecrawl/create-llmstxt-py
- URL: https://github.com/firecrawl/create-llmstxt-py · exists: yes · archived: no
- Last push: **2025-06-02 (stale)** · Language: Python (one script) · Licence: **no licence file** (its README says MIT) · Stars: ~327
- What it does: maps a site with Firecrawl's map endpoint, scrapes Markdown, asks OpenAI to write a title and description per page, and writes llms.txt and llms-full.txt.
- CLI: yes (script). MCP/DB: no.
- Limitations: needs Firecrawl + OpenAI keys; stale; licence unclear.
- **HEO strategy: D.**

### trakkr-aisearch/llms-txt-generator
- URL: https://github.com/trakkr-aisearch/llms-txt-generator · exists: yes · archived: no
- Last push: 2026-05-29 · Language: Python · Licence: **MIT** · Stars: ~1
- What it does: `llmstxt-gen <domain>`. It crawls like an agent would: homepage, sitemap, robots.txt, then the pages with the most signal. It writes a spec-compliant llms.txt with **only links it actually saw (no invented URLs)**. It works with any model provider: OpenAI, Anthropic, DeepSeek, Together, OpenRouter, Groq, Ollama.
- CLI: yes. MCP/DB: no.
- Limitations: needs an LLM for summaries.
- **HEO strategy: A** (the "only verified links" rule and page-selection heuristic are worth adopting).

### Blimeo/llms-txt-generator
- URL: https://github.com/Blimeo/llms-txt-generator · exists: yes · archived: no
- Last push: **2025-09-28 (stale)** · Language: Python worker + Next.js app · Licence: **none** (no licence file; sidebar shows none) · Stars: 0
- What it does: a SaaS-style llms.txt monitor:
  - projects per site, daily or weekly crawls
  - change detection on new pages and metadata, versioned llms.txt
  - outgoing webhooks on a new version
  - Google sign-in
- CLI: no. MCP: no. DB: Supabase/Postgres; Google Cloud Run + Cloud Tasks.
- Limitations: static sites only; unlicensed; stale.
- **HEO strategy: D** (use the idea: scheduled llms.txt regeneration with diff + webhook).

### chrisballam/llms-txt-generator
- URL: https://github.com/chrisballam/llms-txt-generator · exists: yes · archived: no
- Last push: 2026-08-19 · Language: JavaScript (Node, no dependencies) · Licence: **MIT** · Stars: 0
- What it does: reads the sitemap first (including sitemap indexes) and falls back to a bounded same-origin crawl. It writes llms.txt and llms-full.txt, has exclude globs and stdout output, and works as a CLI or a library.
- MCP/DB: no.
- Limitations: no LLM summaries (uses page metadata); small project.
- **HEO strategy: A** (the simple, deterministic, no-LLM mode HEO should offer by default).

## 7. Analytics

### plausible/analytics
- URL: https://github.com/plausible/analytics · exists: yes · archived: no
- Last push: 2026-12-24 · Language: Elixir (+ React/TSX) · Licence: **AGPL-3.0** · Stars: ~30k
- What it does: privacy-first, cookie-free web analytics. It has a lightweight script, an events API, goals, funnels, revenue and custom properties, SPA support, and a single-page dashboard.
- CLI: no. MCP: no. DB: **PostgreSQL + ClickHouse**.
- Limitations: AGPL; Elixir stack.
- **HEO strategy: C** (import from the Plausible Stats API for AI-referral and organic traffic; no code reuse) + D.

### matomo-org/matomo
- URL: https://github.com/matomo-org/matomo · exists: yes · archived: no
- Last push: 2026-12-22 · Language: PHP · Licence: **GPL-3.0-or-later** · Stars: ~21.9k
- What it does: a full self-hosted analytics suite (a Google Analytics alternative): JS tracker, real-time reports, plugins, log import.
- CLI: has a console tool. MCP: no. DB: **MySQL/MariaDB**.
- Limitations: GPL; heavy.
- **HEO strategy: C** (Matomo Reporting API adapter) + D.

### allinurl/goaccess
- URL: https://github.com/allinurl/goaccess · exists: yes · archived: no
- Last push: 2026-12-27 · Language: C · Licence: **MIT** · Stars: ~21.2k
- What it does: a real-time web server log analyser with a terminal UI and live HTML, JSON and CSV reports. It knows many log formats and reports visitors, response times, status codes and crawlers.
- CLI: yes. MCP: no. DB: in-memory (optional on-disk persistence).
- Limitations: no SEO-specific bot verification or AI-crawler grouping.
- **HEO strategy: A** (a native log parser focused on search and AI crawler hits, with reverse-DNS verification) + **C** (accept GoAccess JSON as input).

## 8. Infrastructure (Rust building blocks)

### modelcontextprotocol/rust-sdk
- URL: https://github.com/modelcontextprotocol/rust-sdk · exists: yes · archived: no
- Last push: 2026-12-24 · Language: Rust · Licence: **Apache-2.0** (crate). The repo LICENSE describes an MIT→Apache-2.0 transition, with some older contributions still MIT. · Stars: ~4.1k
- What it does: the official `rmcp` crate plus `rmcp-macros`. It implements MCP spec 2026-07-28 (compatible with 2025-11-25) on tokio, with stdio and streamable-HTTP transports and tool macros. Sampling, roots and logging are now deprecated (SEP-2577).
- **HEO strategy: B** (use `rmcp` for HEO's MCP server).

### modelcontextprotocol/modelcontextprotocol
- URL: https://github.com/modelcontextprotocol/modelcontextprotocol · exists: yes · archived: no
- Last push: 2026-12-28 · Language: MDX/TypeScript (spec + schema) · Licence: **MIT → Apache-2.0 transition**; docs are CC-BY-4.0. GitHub's sidebar shows MIT. · Stars: ~9.6k
- What it does: the MCP specification, the TypeScript schema with JSON Schema, and the docs site.
- **HEO strategy: D** (the normative reference for HEO's MCP tool and resource design).

### tokio-rs/tokio
- URL: https://github.com/tokio-rs/tokio · last push 2026-12-27 · Rust · **MIT** · ~33.7k stars · archived: no
- The async runtime. **HEO strategy: B.**

### tokio-rs/axum
- URL: https://github.com/tokio-rs/axum · last push 2026-12-26 · Rust · **MIT** · ~28.2k stars · archived: no
- Web framework on tower/hyper. Use it for the HEO API and dashboard backend. **HEO strategy: B.**

### seanmonstar/reqwest
- URL: https://github.com/seanmonstar/reqwest · last push 2026-12-25 · Rust · **MIT OR Apache-2.0** · ~11.9k stars · archived: no
- HTTP client. Use it for the crawler and provider/API calls. **HEO strategy: B.**

### launchbadge/sqlx
- URL: https://github.com/launchbadge/sqlx · last push 2026-12-20 · Rust · **MIT OR Apache-2.0** · ~17.6k stars · archived: no
- Async SQL toolkit with compile-time-checked queries for SQLite, Postgres and MySQL. Use it for the HEO storage layer: SQLite for the desktop/single binary, Postgres for teams. **HEO strategy: B.**

### quickwit-oss/tantivy
- URL: https://github.com/quickwit-oss/tantivy · last push 2026-12-23 · Rust · **MIT** · ~16.4k stars · archived: no
- Full-text search engine library. Use it for search over crawled pages and stored AI answers (what gego does with Mongo text search). **HEO strategy: B.**

### tower-rs/tower
- URL: https://github.com/tower-rs/tower · last push 2026-06-22 · Rust · **MIT** · ~4.3k stars · archived: no
- Service and middleware abstractions: rate limit, retry, timeout, concurrency limit. Use them for crawler politeness and provider rate limiting. **HEO strategy: B.**

### clap-rs/clap
- URL: https://github.com/clap-rs/clap · last push 2026-11-30 · Rust · **MIT OR Apache-2.0** · stars n/r · archived: no
- CLI argument parser for the `heo` CLI. **HEO strategy: B.**

### tauri-apps/tauri
- URL: https://github.com/tauri-apps/tauri · last push 2026-12-23 · Rust (+ TS) · **Apache-2.0 OR MIT** · ~112.5k stars · archived: no
- Desktop and mobile app shell with a web UI. Use it for an optional HEO desktop app. **HEO strategy: B.**

---

## Extra projects from directories

Taken from deeflect/awesome-geo, serpapi/awesome-seo-tools and i365dev/awesome-seo. Licence and last-commit date come from each repo's licence file, read with a git read. Stars are the directory's figures.

| Project | What it is | Licence | Last commit | Stars | Why it matters to HEO |
|---|---|---|---|---|---|
| AnswerDotAI/llms-txt | The official llms.txt spec + Python parser | Apache-2.0 | 2026-12-21 | ~2.8k | Normative format for HEO's llms.txt validator/generator |
| ai-robots-txt/ai.robots.txt | Community list of AI crawler user agents; generates robots.txt, .htaccess, nginx and HAProxy configs | MIT | 2026-12-28 | ~4.3k | Seed data for HEO's AI-crawler registry (MIT, data reuse OK with notice) |
| StJudeWasHere/seonaut | Upstream SEOnaut auditor (Go/MySQL) | MIT | 2026-10-08 | ~897 | Issue taxonomy and severity model |
| every-app/open-seo | Self-hosted "AI-native" SEO suite: keywords, competitors, backlinks, audits | MIT | 2026-12-24 | ~31.4k | Biggest open competitor; feature benchmark |
| elmohq/elmo | Self-hosted AI visibility platform (ChatGPT, Claude, Perplexity, Gemini, AIO) | MIT | 2026-12-26 | ~953 | GEO tracker competitor |
| limelit-co/open | AI visibility tracker shipped as a single Go binary with SQLite | Apache-2.0 | 2026-11-29 | ~429 | Same "single binary + SQLite" shape HEO targets |
| Canonry/canonry | Location-aware mention and citation tracker with CLI + MCP | MIT | 2026-12-27 | ~236 | Geo-scoped GEO tracking via MCP |
| GEO-optim/GEO | Princeton GEO paper code + GEO-bench (KDD '24) | Apache-2.0 | 2025-10-29 | ~363 | Research basis for content-rewrite strategies and visibility metrics |
| TecharoHQ/anubis | Reverse-proxy firewall that challenges AI scrapers with proof-of-work | MIT (ISC in package.json) | 2026-12-20 | ~25.1k | HEO's AI-access checks must detect such challenges |
| yaojingang/GEOInflow | Self-hosted analytics for AI crawler visits and AI referrals (Umami-based) | MIT | 2026-12-14 | ~913 | AI-referral and crawler analytics reference |
| cloudflare/web-bot-auth | Rust library to sign and verify bot requests (Web Bot Auth, RFC 9421) | Apache-2.0 | 2026-12-20 | ~205 | **B candidate**: Rust; verify signed AI bots |
| scrapinghub/extruct | Extracts JSON-LD, Microdata, RDFa, OpenGraph and Microformats | BSD-3-Clause | 2026-10-15 | ~994 | Reference for HEO's structured-data extractor |
| schemaorg/schemaorg | Schema.org vocabulary and data files | Apache-2.0 | 2026-12-23 | ~6.3k | Vocabulary data for schema validation |
| sethblack/python-seo-analyzer | Crawl-and-analyse SEO tool (the same author also has a CLI, black-seo-analyzer) | BSD-3-Clause | 2026-12-26 | n/a | Simple on-page analysis reference |
| IJONIS/geo-lint | GEO linter with 92 rules (structured data, citation, etc.) | MIT | 2026-03-19 | n/a | Rule catalogue for HEO's AEO content checks |
| crawlseo/crawlseo | Self-hosted SEO + AI visibility monitor (GSC, crawl, CWV, AIO) | MIT | 2026-12-20 | ~756 | Close functional competitor |
| dotenvx/llmstxt | CLI: sitemap.xml → llms.txt | BSD-3-Clause | 2026-03-05 | ~148 | Minimal generator reference |
| hilmanski/contentswift | Content research/optimisation tool | **none** (no licence file) | 2023-10-31 | n/a | Reference-only; stale |
