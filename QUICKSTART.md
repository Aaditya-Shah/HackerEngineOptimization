# HEO quick start

1. **Open the app.** Windows: double-click `heo-desktop.exe`. Linux/macOS: `./heo app`. HEO starts a private server on `127.0.0.1` and opens its own window (Edge/Chrome app window; otherwise your default browser). Closing the window stops HEO.
2. **Add a site** (Sites → Add site): URL, your brand name, competitor names. Brand and competitors power AI visibility.
3. **Crawl it** (Crawler → New crawl). Watch progress live; open the crawl for pages and findings; download the HTML report.
4. **Check one page** (Page Analyzer): SEO, AEO and GEO scores for any URL.
5. **AI crawlers & llms.txt**: see which AI bots your robots.txt allows; generate and validate llms.txt.
6. **AI visibility** (needs an AI provider):
   - AI Providers → pick a preset (Perplexity and Gemini return real citations; OpenAI/Anthropic do when "web search" is on) → paste your key → Test.
   - AI Visibility → generate prompt ideas → keep the realistic ones → Run.
7. **Connect your agent**: MCP Hub → "HEO as server" → copy the Claude Desktop or OpenCode snippet.
8. **Search data** (Integrations page):
   - **PageSpeed Insights** works without a key at a low shared quota; add your free Google API key for reliable use. Then Performance → Measure.
   - **DataForSEO** or **SerpApi** for rank tracking (Rank Tracker) and DataForSEO for search volume/CPC/difficulty (Keywords → Get volume & CPC). These are paid by the provider.
   - **Google Search Console + GA4**: in Google Cloud Console create a project → enable "Google Search Console API", "Google Analytics Data API" and "Google Analytics Admin API" → OAuth consent screen (External, add yourself as a test user) → Credentials → Create OAuth client ID → type **Desktop app**. Paste the client ID and secret into Integrations → Save → **Connect Google**, sign in, then open Search & Traffic and link each site to its properties.
   - **Bing Webmaster Tools**: Settings → API access → copy the API key into Integrations.
9. **Content Studio**: analyse a page or a pasted draft for a keyword, then write a brief, outline, draft, rewrite, titles/descriptions or FAQ with one of your AI providers. Everything is saved under Documents with versions; check facts before publishing.
10. **Backlinks**: connect DataForSEO, then Backlinks → Refresh. The free Link monitor tab watches pages you already know link to you.
11. **Publishing** (WordPress or Shopify):
   - WordPress: Users → Profile → Application Passwords → add one named "HEO". Use an Editor account where you can.
   - Shopify: Settings → Apps → Develop apps → create an app with product and content read/write scopes → install → copy the Admin API access token.
   - Ghost: Settings → Integrations → Add custom integration → copy the Admin API key.
   - Webflow: Site settings → Apps & integrations → API access → token with CMS read/write, plus the Site ID.
   - Publishing → Connect → open an item → propose a change → Changes → review the diff → Publish. Roll back from the same screen.
12. **Drive HEO from your own agent** (Agent Hub): copy the OpenCode / Claude snippet, or run `heo agent setup --dir your-project` to write AGENTS.md + opencode.json. Then ask your agent e.g. "use the optimize_site prompt for site 1". It reads the playbooks, the snapshot and the plan, and asks you before anything that costs money, contacts people or changes the live site.
13. **Clients**: add a client and their keywords, press Estimate for an effort and price range, create change requests from the plan, download the progress report.
14. **Plugins**: drag a plugin.json or .zip onto Plugins, read what it does, enable it. Examples: `examples/plugins`.
15. **Report delivery**: Report Delivery → add a Slack/Discord/Teams webhook or your email (SMTP server, port, username, app password) → Test. Then add the steps “Check alerts” and “Send the site report” to an automation.
16. **Brand mentions**: set the brand name on the site, connect DataForSEO or SerpApi, then Brand Mentions → Scan now.
17. **Automate**: Automations → steps + "every N hours". They run while HEO is open (`heo app` or `heo serve`).

18. **Local SEO**: Local SEO → Add location (address, phone, page, hours) → Schema for the JSON-LD → Run local audit.
19. **Team**: Team → Add user with a role, then run `heo serve --bind 0.0.0.0` behind HTTPS; teammates get a sign-in page.
20. **Pick a model**: AI Providers → Change (or Refresh models while adding) loads the provider's live model list.

Windows install: run `heo-setup.exe` (per user, no admin). Uninstall from Settings › Apps; your data is kept.

Data lives in your OS data folder under `HEO` (Windows: `%APPDATA%\HEO`), or `--data-dir` / `HEO_DATA_DIR`.
Local dev sites (localhost, 192.168.x.x) are blocked by default; enable "allow private" in Settings, per crawl, or use `--local` on the CLI.
Behind a company proxy that inspects TLS, set `HEO_CA_BUNDLE` to your company's PEM bundle.
