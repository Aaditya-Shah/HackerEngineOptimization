# Feature inventory

A deduplicated list of features found across the audited repos, with the repos that have each one. Sources are each repo's README and file structure (see REPOSITORY_AUDIT.md); no code was copied.

**Repo abbreviations**

| Abbrev. | Repo | Abbrev. | Repo |
|---|---|---|---|
| SO | janreges/siteone-crawler | ILL | Illyism/seo-skills |
| CODO | SafrowLabs/codoSEO | ROM | RomeoSEO/seo-skills |
| NAUT | SEOnaut (SEOptimize-LLC/SEO-Audits fork) | SM | TheCraigHewitt/seomachine |
| LINK | linkinator | UBER | ubersuggest/seo-skills |
| LH | lighthouse | FC-LT | firecrawl/create-llmstxt-py |
| LHCI | lighthouse-ci | TRK | trakkr-aisearch/llms-txt-generator |
| SCR | scrapy | BLM | Blimeo/llms-txt-generator |
| FC | firecrawl | CB | chrisballam/llms-txt-generator |
| ADV | advertools | PL | plausible |
| SB | serpbear (towfiqi + gigerIT fork) | MAT | matomo |
| SP | Seo-Panel | GOA | goaccess |
| GAT | geo-aeo-tracker (danishashko; 7and1 is an older copy) | GEGO | AI2HU/gego |

Extra projects from the directories are named in full.

## 1. Crawl and technical SEO

| Feature | Repos |
|---|---|
| Full-site crawl with concurrency, depth and URL filters | SO, CODO, NAUT, SCR, FC, ADV, LINK |
| robots.txt obeyed, including Crawl-delay; Retry-After back-off; stop on 401/403/bot challenge | CODO, SO, SCR (AutoThrottle), ADV |
| Sitemap ingestion (index, gzip, sitemap-only mode) | SO, CODO, ADV, CB, TRK |
| Sitemap generation (xml/txt) | SO, SP |
| Status codes, redirect chains and loops, 4xx/5xx | CODO, NAUT, SO, LINK, LH |
| Broken internal and external links, including in non-`<a>` elements and Markdown/local files | LINK, CODO, NAUT, SO |
| Indexability: noindex, canonical (missing/multiple/conflicting/relative/header mismatch), hreflang, pagination | CODO, LH, NAUT |
| On-page: title, meta description, H1/heading order, duplicates, thin content, near-duplicate pages | CODO, NAUT, SO, LH, SP, ROM/ILL (as agent workflows) |
| Structured data / Schema.org / OpenGraph extraction and validation | CODO, LH, SO, SP (schema generator), extruct, schemaorg |
| Security headers / HTTPS / mixed content | CODO, SO |
| Accessibility checks (WCAG subset) | CODO, LH, SO |
| Performance / Core Web Vitals | LH, LHCI, SP (PageSpeed), SO (slowest URLs), crawlseo |
| JS rendering (headless browser) | LH, FC, SO (optional) |
| Click depth, crawl tree, folder tree, link graph / bubble map | CODO, ILL (internal-link graph) |
| Health or quality score (0–100 or 0–10) | CODO, SO, NAUT (severity levels), LH |
| Audit diff between runs; regression detection | CODO, LHCI |
| CI quality gate (exit code, thresholds, GitHub Action) | CODO, SO, LHCI, LINK, GAT (`--min-score`) |
| Scheduled crawls + alerts (email/Slack/Discord/webhook) | CODO (web), SO (email), SP |
| Website → Markdown / offline clone | SO, FC |
| Log-file analysis; search-bot verification by reverse DNS | ADV, GOA, GEOInflow, geo-monitor |
| Output formats: HTML report, JSON, Markdown, CSV | SO, CODO, GOA, GAT |

## 2. Keywords and rank tracking

| Feature | Repos |
|---|---|
| Google position tracking for domain × keyword, with history | SB, SP |
| Pluggable SERP providers (SerpApi, Serper, SearchApi, HasData…) or own proxies | SB |
| Multi-page "smart" SERP scraping, per-domain scrape strategy | SB (gigerIT fork) |
| Ranking-change notifications (daily/weekly/monthly email) | SB |
| Keyword ideas + search volume (Google Ads API) | SB, SP, UBER, ILL (DataForSEO/Ahrefs) |
| Google Search Console clicks/impressions per keyword; striking-distance queries | SB, SP, ILL, SM |
| Keyword clustering by SERP overlap | ILL, ROM |
| Cannibalisation detection | ROM |
| Keyword generation from templates/combinations | ADV |
| Backlinks / DR / link targets | SP (MOZ), ILL (Ahrefs), UBER, open-seo |
| Competitor top-pages gap | ILL, UBER |
| REST API for reporting | SB, SP, CODO |

## 3. AEO (answer-engine optimisation: page readiness)

| Feature | Repos |
|---|---|
| Page-level AEO audit: direct answer up front (BLUF), heading hierarchy, content depth, FAQ schema, JSON-LD, OG, canonical, meta | GAT (20 checks), ROM, ILL (on-page), geo-lint |
| Server-rendered text share vs client-side app shell; `<noscript>`; JS weight | GAT, CODO (`content_missing`), ILL |
| Markdown version for agents (`Accept: text/markdown`, `.md` variants) | CODO, Dualmark, llms.txt v2 spec |
| "AI-citable page" patterns (Q&A H2s, HTML tables, first-hand proof, stats) | ILL (proof-kb, on-page), ROM (ai-citable-pages) |
| Comparison / alternatives / "best for" pages | ILL, ROM |
| Brand-facts page / knowledge base kept consistent across pages | ILL (proof-kb), ROM (ai-brand-facts) |
| Query fan-out coverage | ROM, ILL |
| Google AI Overviews audit | ROM, ILL (DataForSEO), crawlseo |

## 4. GEO / AI visibility

| Feature | Repos |
|---|---|
| Prompt library with brand placeholders, tags | GAT, GEGO |
| Persona fan-out and niche/high-intent prompt generation | GAT |
| Multi-engine runs (ChatGPT, Gemini, AI Mode, Perplexity, Copilot, AIO, Grok, Claude) | GAT (via Bright Data scrapers), GEGO (via LLM APIs), elmo, limelit, canonry |
| Two collection modes: **scraping the consumer UI** vs **calling model APIs with web search on** | GAT = UI scrape; GEGO = API |
| Country/location-scoped runs | GAT, Canonry |
| Brand + alias mention detection (whole word, longest match) | GAT, GEGO |
| Canonical-brand mapping of detected tokens; exclusion words | GEGO |
| Citation extraction → top domains/URLs, URLs per query, keyword × domain matrix | GEGO, GAT |
| Own-domain-cited flag; citation gaps (competitor cited, you not) + outreach briefs | GAT |
| Brand-to-citation proximity attribution | GEGO |
| Visibility score 0–100 (mention, position, frequency, citation, sentiment) | GAT |
| Lexicon sentiment | GAT |
| Share of voice / provider distribution / brand trends | GEGO (distribution, trends), GAT (competitor mentions) |
| Drift alerts, scheduled runs (cron / GitHub Actions / etcd workers), retries, error log | GAT, GEGO |
| Competitor battlecards (LLM-generated) | GAT |
| Passage A/B "rank signal" tests, SRO score | GAT |
| Full-text search over stored answers | GEGO |
| Exports CSV/JSON | GAT |
| MCP tools: `check_visibility`, `audit_page`, `google_serp` | GAT, Canonry, ZZ Geo |

## 5. llms.txt and AI crawlers

| Feature | Repos |
|---|---|
| Generate llms.txt (H1, blockquote, H2 link lists) | FC-LT, TRK, BLM, CB, FC, dotenvx/llmstxt, framework plugins |
| Generate llms-full.txt (full content) | FC-LT, CB, FC |
| LLM-written page titles/descriptions vs deterministic metadata | FC-LT, TRK (LLM); CB, dotenvx (deterministic) |
| "Only verified links" (no invented URLs) | TRK |
| Sitemap-first, crawl fallback; page-importance selection | CB, TRK |
| Scheduled regeneration, change detection, versioning, webhooks | BLM |
| Validate llms.txt against the spec (Lighthouse agentic audit) | LH, CODO (llms.txt tree + format checks), GAT (presence) |
| llms.txt v2/v2.1 features: `rel=alternate text/markdown`, `rel=describedby`, subpath scope, `Base URL:`, relative links; "Optional" section dropped | AnswerDotAI/llms-txt (spec), not yet in the generators |
| AI crawler access matrix from robots.txt (wanted vs unwanted bots) | CODO, GAT, ILL (block-ai-scrapers), ai.robots.txt |
| Synthetic fetch with bot user agents to detect WAF/CDN blocks and challenges | CODO |
| Content-Signal (`search`, `ai-input`, `ai-train`) in robots.txt | CODO |
| AI-crawler registry / user-agent list | ai.robots.txt, awesome-geo |
| Signed bot verification (Web Bot Auth) | cloudflare/web-bot-auth |
| AI crawler hits from server logs | GEOInflow, geo-monitor, GOA (generic crawlers) |

## 6. Content and agent skills

| Feature | Repos |
|---|---|
| SKILL.md skill packs, Claude Code plugin marketplace, `npx skills` | ILL, ROM, UBER |
| Generated `skills.json` index; portable skills bound to an MCP server | UBER |
| Start-here router skill | ROM |
| Daily autopilot agent with state in the repo | ILL (seo-autopilot) |
| Research → brief → write → optimise → publish pipeline | SM, ROM |
| Context files: brand voice, style guide, internal-link map, target keywords, competitors | SM |
| Content scoring: intent, keyword density, readability, length vs SERP, 0–100 quality | SM |
| Title/H1 rewrite against the live SERP and truncation | ILL |
| Blog refresh against the current top 10 | ILL |
| Domain migration with redirect verification | ILL |
| CMS publishing (WordPress) | SM, ROM (cms-publishing-adapter) |
| MCP servers for agents | CODO, GAT, FC, LINK (companion), SP |

## 7. Analytics

| Feature | Repos |
|---|---|
| Privacy-first, cookie-free page analytics, events API, goals/funnels/revenue | PL, MAT |
| Full self-hosted analytics suite with plugins | MAT |
| Real-time log analytics (TUI/HTML/JSON/CSV) | GOA |
| AI-referral traffic (visits from chat.openai.com, perplexity.ai, …) | GEOInflow, ROM (ai-traffic-analytics), seo-ai-search-dashboard |
| GA4 / GSC integration | SM, SP, SB (GSC), crawlseo |

## Top ideas for HEO (from this inventory)

1. **One Rust binary** that crawls, audits, scores and diffs, with a CI gate. Combines SiteOne/CodoSEO, written clean-room.
2. **GEO tracker** with an explicit, documented share-of-voice and visibility formula, both collection modes (model APIs with web search, plus an optional SERP/scraper adapter), citation gaps and proximity attribution.
3. **AI-access checks**: robots.txt AI-bot matrix, synthetic bot-UA fetch, Content-Signal, Markdown negotiation, and llms.txt v2.1 validation plus a generator (deterministic by default, verified links only).
4. **MCP server via `rmcp`** exposing crawl/audit/visibility/llms.txt tools, plus a HEO skill pack (SKILL.md + skills.json) bound to it.
5. **Log-based AI-crawler analytics** with reverse-DNS and Web Bot Auth verification, plus adapters to GSC, Plausible and Matomo for AI-referral traffic.
