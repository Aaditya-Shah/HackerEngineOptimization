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
9. **Automate**: Automations → steps + "every N hours". They run while HEO is open (`heo app` or `heo serve`).

Data lives in your OS data folder under `HEO` (Windows: `%APPDATA%\HEO`), or `--data-dir` / `HEO_DATA_DIR`.
Local dev sites (localhost, 192.168.x.x) are blocked by default; enable "allow private" in Settings, per crawl, or use `--local` on the CLI.
Behind a company proxy that inspects TLS, set `HEO_CA_BUNDLE` to your company's PEM bundle.
