# Licence audit

Audit date: 2026-12-28. HEO is a commercial product its owner plans to sell. The rule below sets how each repo's code may be used.

**Rule**
- **GPL / AGPL / LGPL-style copyleft, or no licence at all** → no code reuse. These repos are reference-only, and HEO builds those features clean-room.
- **MIT / Apache-2.0 / BSD / ISC / CC0** → reuse is allowed if the licence notice is kept (Apache-2.0 also needs its NOTICE file kept, if one exists, and changes stated). HEO still plans to write its own code; this column only says what would be legal.
- Linking a permissive Rust crate as a dependency (strategy B) is fine. Ship a third-party licence file (for example, generated with `cargo about` or `cargo deny`) with every release.

**Method**
- The SPDX ids come from each repo's licence file text and its package manifests, read with a shallow git read. The GitHub REST API was refused in this session (see REPOSITORY_AUDIT.md).
- Where GitHub's web sidebar disagrees with the file, that is noted.
- A README that only *says* "MIT" without a licence file is treated as **unlicensed**. That is how GitHub's API reports it, and it is the safe reading for a commercial product.

| Repository | Licence (SPDX) | Can HEO bundle code? | Notes |
|---|---|---|---|
| serpapi/awesome-seo-tools | none | No: reference-only | A list; no licence file |
| deeflect/awesome-geo | CC0-1.0 | Yes (public domain) | List content; ideas and data only |
| i365dev/awesome-seo | MIT | Yes, with notice | List content |
| janreges/siteone-crawler | MIT | Yes, with notice | Rust; the closest architecture reference |
| SafrowLabs/codoSEO | AGPL-3.0-only | **No: clean-room only** | Direct Rust competitor; do not read its code while writing HEO's checks. Its public check list is fine as a feature checklist |
| SEOptimize-LLC/SEO-Audits | MIT | Yes, with notice | A stale fork of StJudeWasHere/seonaut (MIT) |
| JustinBeckwith/linkinator | MIT | Yes, with notice | |
| GoogleChrome/lighthouse | Apache-2.0 | Yes, with notice + NOTICE | Planned as an external CLI adapter (C) |
| GoogleChrome/lighthouse-ci | Apache-2.0 | Yes, with notice + NOTICE | |
| scrapy/scrapy | BSD-3-Clause | Yes, with notice | Python; design reference only |
| firecrawl/firecrawl | AGPL-3.0 | **No: API/adapter only** | Call the hosted API or local binary as a separate process; never link or copy |
| eliasdabbas/advertools | MIT | Yes, with notice | |
| towfiqi/serpbear | MIT | Yes, with notice | |
| gigerIT/serpbear | MIT | Yes, with notice | Fork of serpbear |
| seopanel/Seo-Panel | GPL-2.0-or-later | **No: reference-only** | |
| danishashko/geo-aeo-tracker | MIT | Yes, with notice | Concepts documented in REPOSITORY_AUDIT.md; HEO writes its own scoring |
| 7and1/geo-aeo-tracker | none (README says MIT, no licence file) | **No: reference-only** | An older copy of danishashko's project; use upstream instead |
| AI2HU/gego | GPL-3.0 | **No: clean-room only** | Concepts only |
| Illyism/seo-skills | MIT | Yes, with notice | LICENSE.md is MIT, though GitHub's sidebar shows none. Prompt text: write our own skills |
| RomeoSEO/seo-skills | MIT | Yes, with notice | Prompt text |
| TheCraigHewitt/seomachine | MIT | Yes, with notice | Copyright Castos + contributors |
| ubersuggest/seo-skills | Apache-2.0 | Yes, with notice + NOTICE | Bound to the Ubersuggest MCP |
| firecrawl/create-llmstxt-py | none (README says MIT, no licence file) | **No: reference-only** | Stale since 2025-06 |
| trakkr-aisearch/llms-txt-generator | MIT | Yes, with notice | |
| Blimeo/llms-txt-generator | none | **No: reference-only** | Stale since 2025-09 |
| chrisballam/llms-txt-generator | MIT | Yes, with notice | |
| plausible/analytics | AGPL-3.0 | **No: API adapter only** | Use the Plausible Stats API |
| matomo-org/matomo | GPL-3.0-or-later | **No: API adapter only** | Use the Matomo Reporting API |
| allinurl/goaccess | MIT | Yes, with notice | C; HEO can accept GoAccess JSON |
| modelcontextprotocol/rust-sdk | Apache-2.0 (crate; repo is mid-transition from MIT) | Yes, as a dependency | `rmcp` crate; keep both MIT and Apache texts in the third-party notices |
| modelcontextprotocol/modelcontextprotocol | MIT → Apache-2.0 transition; docs CC-BY-4.0 | Yes, with notice | Spec; implementing a spec needs no licence |
| tokio-rs/tokio | MIT | Yes (dependency) | |
| tokio-rs/axum | MIT | Yes (dependency) | |
| seanmonstar/reqwest | MIT OR Apache-2.0 | Yes (dependency) | |
| launchbadge/sqlx | MIT OR Apache-2.0 | Yes (dependency) | |
| quickwit-oss/tantivy | MIT | Yes (dependency) | |
| tower-rs/tower | MIT | Yes (dependency) | |
| clap-rs/clap | MIT OR Apache-2.0 | Yes (dependency) | |
| tauri-apps/tauri | Apache-2.0 OR MIT | Yes (dependency) | |

## Summary

- **Code reuse blocked (10: 9 code repos + 1 list):**
  - AGPL: codoSEO, firecrawl, plausible
  - GPL: gego, Seo-Panel, matomo
  - no licence file: 7and1/geo-aeo-tracker, firecrawl/create-llmstxt-py, Blimeo/llms-txt-generator, plus the serpapi list (a list, not code)
- **Permissive:** everything else, including all the Rust infrastructure crates HEO plans to depend on.
- **Clean-room practice for the blocked repos:** describe features from READMEs and docs only (as REPOSITORY_AUDIT.md does). Don't open their source files while implementing the matching HEO feature. Write tests from HEO's own spec.

## Extra projects (from directories)

| Repository | Licence | Can HEO bundle code? |
|---|---|---|
| AnswerDotAI/llms-txt | Apache-2.0 | Yes, with notice + NOTICE |
| ai-robots-txt/ai.robots.txt | MIT | Yes, with notice (good seed data for the AI-crawler registry) |
| StJudeWasHere/seonaut | MIT | Yes, with notice |
| every-app/open-seo | MIT | Yes, with notice |
| elmohq/elmo | MIT | Yes, with notice |
| limelit-co/open | Apache-2.0 | Yes, with notice + NOTICE |
| Canonry/canonry | MIT | Yes, with notice |
| GEO-optim/GEO | Apache-2.0 | Yes, with notice + NOTICE |
| TecharoHQ/anubis | MIT (package.json says ISC) | Yes, with notice |
| yaojingang/GEOInflow | MIT (Umami-derived) | Yes, with notice |
| cloudflare/web-bot-auth | Apache-2.0 | Yes; a Rust crate, usable as a dependency |
| scrapinghub/extruct | BSD-3-Clause | Yes, with notice |
| schemaorg/schemaorg | Apache-2.0 | Yes (vocabulary data) |
| sethblack/python-seo-analyzer | BSD-3-Clause | Yes, with notice |
| IJONIS/geo-lint | MIT | Yes, with notice |
| crawlseo/crawlseo | MIT | Yes, with notice |
| dotenvx/llmstxt | BSD-3-Clause | Yes, with notice |
| hilmanski/contentswift | none | **No: reference-only** |

*This is an engineering summary, not legal advice. Have the final third-party notice file reviewed before the first commercial release.*
