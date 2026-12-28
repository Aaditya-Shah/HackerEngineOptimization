//! Every check HEO runs, with its explanation, fix and how to verify it. One catalogue for crawl,
//! page, AEO, GEO and AI-access checks, so the UI, CLI, reports and MCP all say the same thing.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Finding {
    #[serde(default)]
    pub id: i64,
    pub code: String,
    pub category: String,
    pub severity: String,
    pub url: String,
    pub title: String,
    pub explanation: String,
    pub evidence: String,
    pub why: String,
    pub fix: String,
    pub example: String,
    pub auto_fix: bool,
    pub impact: String,
    pub verify: String,
}

pub struct Def {
    pub code: &'static str,
    pub category: &'static str,
    pub severity: &'static str,
    pub title: &'static str,
    pub explanation: &'static str,
    pub why: &'static str,
    pub fix: &'static str,
    pub example: &'static str,
    pub auto_fix: bool,
    pub impact: &'static str,
    pub verify: &'static str,
}

macro_rules! d {
    ($code:expr, $cat:expr, $sev:expr, $title:expr, $expl:expr, $why:expr, $fix:expr, $ex:expr, $auto:expr, $imp:expr, $ver:expr) => {
        Def { code: $code, category: $cat, severity: $sev, title: $title, explanation: $expl, why: $why, fix: $fix, example: $ex, auto_fix: $auto, impact: $imp, verify: $ver }
    };
}

pub static DEFS: &[Def] = &[
    d!("http_5xx", "crawl", "critical", "Server error", "The URL answered with a 5xx status.", "Search engines and AI crawlers cannot read the page and may drop it from their index if errors persist.", "Check server logs for the failing route and fix the error, or return a proper 404/410 if the page is gone.", "", false, "High: the page cannot rank or be cited while it errors.", "Re-crawl the URL and confirm it returns 200."),
    d!("http_4xx", "crawl", "high", "Page not found or blocked (4xx)", "The URL answered with a 4xx status.", "Links pointing here waste crawl budget and send users to a dead end.", "Restore the page, 301-redirect it to the closest live page, or remove links to it.", "Redirect 301 /old-page /new-page", false, "Medium to high, depending on how many links point here.", "Re-crawl and confirm the status is 200 or a single 301."),
    d!("broken_internal_link", "links", "high", "Broken internal link", "A page links to an internal URL that returns 4xx/5xx.", "Broken links hurt user experience and stop link equity from flowing.", "Update the link to the correct URL or remove it.", "<a href=\"/pricing\">Pricing</a>", false, "Medium.", "Re-crawl and confirm no page links to the broken URL."),
    d!("redirect_chain", "crawl", "medium", "Redirect chain", "The URL goes through more than one redirect before reaching the final page.", "Each hop adds latency and some crawlers stop following long chains.", "Point the first URL (and internal links) straight at the final destination.", "Redirect 301 /a /c   # instead of /a -> /b -> /c", false, "Low to medium.", "Fetch the URL and confirm a single 301 to the final page."),
    d!("redirect_loop", "crawl", "critical", "Redirect loop", "The redirects for this URL lead back to a URL already visited.", "Browsers and crawlers give up; the page is unreachable.", "Fix the redirect rules so the chain ends at a 200 page.", "", false, "High.", "Fetch the URL and confirm it ends on a 200."),
    d!("internal_redirect_link", "links", "low", "Internal link points to a redirect", "Pages link internally to a URL that redirects.", "Wastes a hop for users and crawlers.", "Update internal links to point at the final URL.", "", true, "Low.", "Re-crawl: inlinks to the redirecting URL should be zero."),
    d!("title_missing", "content", "high", "Missing <title>", "The page has no title element or it is empty.", "The title is the main headline in search results and a strong relevance signal.", "Add a unique, descriptive title of about 30-60 characters.", "<title>Rust SEO Platform for Teams | HEO</title>", true, "High for this page.", "View source and confirm a non-empty <title>."),
    d!("title_length", "content", "low", "Title too long or too short", "The title is outside the usual 30-60 character range.", "Long titles get cut off in results; very short ones waste relevance.", "Rewrite the title to roughly 30-60 characters with the main topic first.", "", true, "Low.", "Re-crawl and check the title length."),
    d!("title_duplicate", "content", "medium", "Duplicate title", "Several indexable pages share the same title.", "Search engines struggle to tell the pages apart and may pick the wrong one.", "Give each page a unique title that states what is different about it.", "", true, "Medium.", "Re-crawl: the duplicate group should be gone."),
    d!("meta_description_missing", "content", "medium", "Missing meta description", "The page has no meta description.", "Search engines then write their own snippet, which is often less compelling.", "Add a unique description of about 70-160 characters that answers why to click.", "<meta name=\"description\" content=\"...\">", true, "Low to medium (click-through rate).", "View source and confirm the meta description."),
    d!("meta_description_duplicate", "content", "low", "Duplicate meta description", "Several pages share the same meta description.", "Snippets look identical in results.", "Write a unique description per page.", "", true, "Low.", "Re-crawl and check duplicates."),
    d!("h1_missing", "content", "medium", "Missing H1", "The page has no H1 heading.", "The H1 tells users and machines what the page is about.", "Add one H1 that states the page topic.", "<h1>Technical SEO audit</h1>", true, "Medium.", "View source and confirm one H1."),
    d!("h1_multiple", "content", "low", "Several H1 headings", "The page has more than one H1.", "Mostly harmless, but one clear H1 makes the outline easier to parse.", "Keep one H1 and turn the rest into H2s.", "", true, "Low.", "Check the heading outline."),
    d!("heading_skip", "content", "low", "Heading levels skipped", "The heading outline jumps a level (for example H2 to H4).", "A clean outline helps screen readers and answer engines extract sections.", "Use heading levels in order.", "", true, "Low.", "Check the heading outline."),
    d!("thin_content", "content", "medium", "Thin content", "The page has very little readable text.", "Pages with little text rarely rank or get cited.", "Expand the page with useful, specific content, or noindex it if it is a utility page.", "", false, "Medium.", "Re-crawl and check the word count."),
    d!("img_missing_alt", "content", "low", "Images without alt text", "Images are missing the alt attribute.", "Alt text is needed for accessibility and image search, and helps AI understand the page.", "Add short alt text describing each meaningful image; use alt=\"\" for decorative ones.", "<img src=\"chart.png\" alt=\"Monthly organic clicks, 2026\">", true, "Low.", "Re-crawl and check images without alt."),
    d!("canonical_missing", "technical", "low", "No canonical tag", "The page does not declare a canonical URL.", "Without it, URL variants (parameters, trailing slashes) can split signals.", "Add a self-referencing canonical.", "<link rel=\"canonical\" href=\"https://example.com/page\">", true, "Low.", "View source and confirm the canonical."),
    d!("canonical_other", "technical", "info", "Canonical points elsewhere", "The canonical points to another URL, so this page asks not to be indexed itself.", "Intended for duplicates; a mistake here removes the page from search.", "Confirm the canonical target is right; otherwise make it self-referencing.", "", false, "High if accidental.", "Check the canonical target returns 200 and is the preferred URL."),
    d!("canonical_broken", "technical", "high", "Canonical target is broken", "The canonical URL returns an error or redirects.", "Search engines may ignore the canonical or drop both pages.", "Point the canonical at a live 200 URL.", "", false, "High.", "Fetch the canonical target and confirm 200."),
    d!("noindex", "technical", "info", "Page is noindex", "The page asks search engines not to index it (meta robots or X-Robots-Tag).", "Correct for utility pages, harmful if accidental.", "Remove noindex if the page should appear in search.", "<meta name=\"robots\" content=\"index,follow\">", false, "High if accidental.", "View source and response headers."),
    d!("noindex_in_sitemap", "technical", "medium", "Noindex page listed in the sitemap", "The sitemap lists a page that is noindex.", "Sends mixed signals and wastes crawl budget.", "Remove noindex pages from the sitemap.", "", true, "Low to medium.", "Re-fetch the sitemap."),
    d!("sitemap_non200", "technical", "medium", "Sitemap lists a non-200 URL", "The sitemap lists URLs that redirect or error.", "Sitemaps should only list final, indexable URLs.", "Update the sitemap generator to list final 200 URLs only.", "", true, "Low to medium.", "Re-fetch the sitemap and crawl it."),
    d!("sitemap_missing", "technical", "medium", "No XML sitemap found", "No sitemap was found in robots.txt or at /sitemap.xml.", "Sitemaps help crawlers and AI bots find all important pages.", "Publish /sitemap.xml and reference it in robots.txt.", "Sitemap: https://example.com/sitemap.xml", true, "Medium for larger sites.", "Open /sitemap.xml."),
    d!("robots_missing", "technical", "low", "No robots.txt", "robots.txt returned an error or was not found.", "Crawlers then assume everything is allowed and cannot find your sitemap from it.", "Publish a robots.txt with your crawl policy and sitemap line.", "User-agent: *\nAllow: /\nSitemap: https://example.com/sitemap.xml", true, "Low.", "Open /robots.txt."),
    d!("orphan_page", "links", "medium", "Orphan page", "The page is in the sitemap but no crawled page links to it.", "Pages without internal links get little authority and are hard to discover.", "Link to the page from relevant pages and navigation.", "", false, "Medium.", "Re-crawl: inlinks should be above zero."),
    d!("deep_page", "links", "low", "Page is deep in the site", "The page is more than 4 clicks from the start page.", "Deep pages are crawled less often and get less internal authority.", "Link to it from higher-level pages or hubs.", "", false, "Low.", "Re-crawl and check the depth."),
    d!("duplicate_content", "content", "medium", "Duplicate or near-duplicate content", "The page's text is identical or nearly identical to another page.", "Search engines pick one version and may ignore the rest.", "Merge the pages, make them distinct, or set a canonical.", "", false, "Medium.", "Re-crawl and check the duplicate groups."),
    d!("slow_response", "technical", "medium", "Slow server response", "The server took more than 1.5 seconds to send the page.", "Slow responses hurt user experience and Core Web Vitals (LCP).", "Add caching, a CDN, or optimize the backend for this route.", "", false, "Medium.", "Re-measure response time; for field data use PageSpeed Insights / CrUX."),
    d!("large_page", "technical", "low", "Large HTML", "The HTML document is over 1 MB.", "Large documents slow parsing and some crawlers truncate them.", "Move inline data and scripts out of the HTML.", "", false, "Low.", "Re-crawl and check the byte size."),
    d!("not_https", "security", "high", "Page served over HTTP", "The page is not served over HTTPS.", "Browsers flag it as not secure; HTTPS is a known ranking signal.", "Serve the site over HTTPS and 301-redirect HTTP to HTTPS.", "", false, "High.", "Open the http:// URL and confirm a 301 to https://."),
    d!("mixed_content", "security", "medium", "Mixed content", "An HTTPS page loads resources over HTTP.", "Browsers block or warn about insecure resources.", "Load every resource over HTTPS.", "", true, "Medium.", "Check the browser console for mixed-content warnings."),
    d!("missing_hsts", "security", "low", "No HSTS header", "Strict-Transport-Security is not set.", "HSTS stops downgrade attacks.", "Send Strict-Transport-Security on HTTPS responses.", "Strict-Transport-Security: max-age=31536000; includeSubDomains", false, "Low (security).", "Check the response headers."),
    d!("missing_security_headers", "security", "low", "Missing security headers", "Some common security headers are not set.", "They reduce clickjacking, sniffing and data leaks.", "Add the missing headers in your server or CDN config.", "X-Content-Type-Options: nosniff\nReferrer-Policy: strict-origin-when-cross-origin\nContent-Security-Policy: frame-ancestors 'self'", false, "Low (security).", "Check the response headers."),
    d!("viewport_missing", "technical", "medium", "No mobile viewport", "The page has no viewport meta tag.", "Without it, phones render the desktop layout; mobile-first indexing suffers.", "Add a responsive viewport tag.", "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">", true, "Medium.", "View source."),
    d!("lang_missing", "technical", "low", "No lang attribute", "The <html> element has no lang attribute.", "Helps search engines, AI and screen readers know the language.", "Add lang to the html element.", "<html lang=\"en\">", true, "Low.", "View source."),
    d!("hreflang_no_return", "technical", "medium", "Hreflang without return link", "A page lists an hreflang alternate that does not link back.", "Search engines ignore hreflang pairs that are not reciprocal.", "Make every alternate list all the others, including itself.", "", false, "Medium for international sites.", "Re-crawl both pages."),
    d!("hreflang_invalid", "technical", "medium", "Invalid hreflang code", "An hreflang value is not a valid language(-region) code.", "Invalid values are ignored.", "Use ISO 639-1 language codes, optionally with ISO 3166-1 region (en, en-GB, x-default).", "<link rel=\"alternate\" hreflang=\"en-gb\" href=\"...\">", false, "Medium.", "View source."),
    d!("og_missing", "content", "low", "Missing Open Graph tags", "og:title, og:description or og:image is missing.", "Shares on social apps and chat previews look broken.", "Add Open Graph tags.", "<meta property=\"og:title\" content=\"...\">\n<meta property=\"og:image\" content=\"https://.../card.png\">", true, "Low.", "Use a share preview debugger."),
    d!("schema_missing", "schema", "low", "No structured data", "The page has no JSON-LD or microdata.", "Structured data helps search features, answer engines and AI understand entities.", "Add JSON-LD for the page type (Article, Product, Organization, FAQPage...).", "", true, "Low to medium.", "Validate with HEO's schema validator or Google's Rich Results Test."),
    d!("schema_invalid", "schema", "medium", "Structured data has errors", "JSON-LD is unparseable or misses required properties.", "Invalid structured data is ignored.", "Fix the JSON syntax and add the required properties.", "", true, "Medium.", "Run HEO schema validate on the URL."),
    d!("js_only_content", "technical", "high", "Content needs JavaScript", "The raw HTML has almost no text but loads scripts, so content is probably rendered in the browser.", "Many AI crawlers (GPTBot, ClaudeBot, PerplexityBot) do not run JavaScript, so they see an empty page.", "Server-render or pre-render the main content.", "", false, "High for AI visibility.", "Fetch the page with curl and confirm the main text is in the HTML."),
    d!("nofollow_internal", "links", "low", "Internal links marked nofollow", "Internal links carry rel=nofollow.", "Stops internal authority flowing to your own pages.", "Remove nofollow from internal links.", "", true, "Low.", "View source."),
    d!("url_structure", "technical", "info", "URL could be cleaner", "The URL is very long, has uppercase letters, underscores or many parameters.", "Short, readable URLs are easier to share and understand.", "Use lowercase, hyphen-separated, short paths for new pages (do not change live URLs without redirects).", "", false, "Low.", "Review the URL."),
    // AEO
    d!("aeo_no_questions", "aeo", "medium", "No question-style headings", "The page has no headings phrased as questions.", "Answer engines match user questions to question headings with direct answers below.", "Add headings for the real questions your audience asks, each followed by a short direct answer.", "<h2>How long does an SEO audit take?</h2>\n<p>A typical audit of a 500-page site takes about ten minutes...</p>", false, "Medium for answer features.", "Re-run the AEO audit."),
    d!("aeo_answer_length", "aeo", "low", "Answers are not concise", "Answers under question headings are much longer or shorter than 40-60 words.", "Snippets and voice answers favour a short, complete first paragraph.", "Open each answer with a 40-60 word direct answer, then add detail.", "", false, "Low to medium.", "Re-run the AEO audit."),
    d!("aeo_no_faq_schema", "aeo", "low", "Q&A content without FAQPage schema", "The page has question/answer pairs but no FAQPage structured data.", "Structured Q&A is easier for machines to extract (note: Google limits FAQ rich results to some sites).", "Add FAQPage JSON-LD built from the questions and answers on the page.", "", true, "Low.", "Validate the JSON-LD."),
    d!("aeo_readability", "aeo", "low", "Hard to read", "The text's Flesch reading ease is below 40.", "Plain, direct sentences are easier to quote in answers.", "Shorten sentences and use plain words.", "", false, "Low.", "Re-run the AEO audit."),
    // GEO
    d!("geo_no_org_entity", "geo", "medium", "No Organization entity", "No Organization/Person JSON-LD with name, url, logo and sameAs was found.", "AI systems rely on clear entity data to describe and recommend a brand correctly.", "Add Organization JSON-LD with sameAs links to your official profiles.", "", true, "Medium.", "Run HEO schema validate."),
    d!("geo_no_dates", "geo", "low", "No published or updated date", "The page shows no datePublished/dateModified or visible date.", "Freshness is a common factor in what AI answers cite.", "Add dates in Article JSON-LD and visibly on the page.", "", true, "Low to medium.", "Re-run GEO readiness."),
    d!("geo_no_author", "geo", "low", "No author or expert attribution", "No author name or Person markup was found.", "Expert attribution builds trust signals that answer engines look for.", "Add an author byline and author in Article JSON-LD.", "", true, "Low.", "Re-run GEO readiness."),
    d!("geo_no_stats", "geo", "low", "No concrete facts or statistics", "The page has few numbers, percentages or data points.", "Generative engines tend to quote specific, verifiable facts.", "Add sourced statistics and concrete data.", "", false, "Low to medium.", "Re-run GEO readiness."),
    d!("geo_no_sources", "geo", "low", "No outbound sources", "The page does not link to external references.", "Citing sources is a trust signal and helps AI verify claims.", "Link to the primary sources behind your claims.", "", false, "Low.", "Re-run GEO readiness."),
    // AI access
    d!("ai_bot_blocked", "ai-access", "medium", "AI crawler blocked in robots.txt", "robots.txt disallows one or more AI search/answer crawlers.", "Blocked bots cannot read the site, so their answers cannot cite it. Blocking training-only bots is a legitimate choice.", "Allow the AI search bots you want visibility in (e.g. OAI-SearchBot, PerplexityBot, Claude-SearchBot).", "User-agent: OAI-SearchBot\nAllow: /", false, "High for that engine.", "Run HEO AI access audit."),
    d!("llms_txt_missing", "ai-access", "info", "No llms.txt", "The site has no /llms.txt file.", "llms.txt is a proposed convention that gives AI tools a curated map of your site. It is not a ranking factor.", "Generate one with HEO from a crawl and publish it at /llms.txt.", "", true, "Low (proposed standard).", "Open /llms.txt and run HEO llms validate."),
];

pub fn def(code: &str) -> Option<&'static Def> { DEFS.iter().find(|d| d.code == code) }

pub fn make(code: &str, url: &str, evidence: impl Into<String>) -> Finding {
    let d = def(code).unwrap_or_else(|| panic!("unknown finding code {code}"));
    Finding {
        id: 0,
        code: d.code.into(), category: d.category.into(), severity: d.severity.into(), url: url.into(),
        title: d.title.into(), explanation: d.explanation.into(), evidence: evidence.into(), why: d.why.into(),
        fix: d.fix.into(), example: d.example.into(), auto_fix: d.auto_fix, impact: d.impact.into(), verify: d.verify.into(),
    }
}

pub fn severity_rank(s: &str) -> u8 {
    match s { "critical" => 0, "high" => 1, "medium" => 2, "low" => 3, _ => 4 }
}

/// HEO health score: 100 minus weighted penalties, capped per check so one repeated issue cannot zero
/// the score. Labelled everywhere as HEO's own score, not a Google metric.
pub fn score(findings: &[Finding], pages: usize) -> u8 {
    use std::collections::HashMap;
    let mut per_code: HashMap<&str, (u8, usize)> = HashMap::new();
    for f in findings {
        let e = per_code.entry(f.code.as_str()).or_insert((severity_rank(&f.severity), 0));
        e.1 += 1;
    }
    let pages = pages.max(1) as f64;
    let mut penalty = 0.0;
    for (_, (sev, n)) in per_code {
        let w = match sev { 0 => 12.0, 1 => 7.0, 2 => 4.0, 3 => 1.5, _ => 0.0 };
        let share = (n as f64 / pages).min(1.0);
        penalty += w * (0.35 + 0.65 * share);
    }
    (100.0 - penalty).clamp(0.0, 100.0).round() as u8
}
