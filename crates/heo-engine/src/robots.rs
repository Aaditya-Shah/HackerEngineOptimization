//! robots.txt parser (RFC 9309: groups, Allow/Disallow, * and $ wildcards, longest match wins).
#[derive(Clone, Debug, Default)]
pub struct Robots {
    groups: Vec<Group>,
    pub sitemaps: Vec<String>,
    pub content_signal: Option<String>,
    pub raw: String,
}

#[derive(Clone, Debug, Default)]
struct Group { agents: Vec<String>, rules: Vec<(bool, String)>, crawl_delay: Option<f64> }

impl Robots {
    pub fn parse(txt: &str) -> Robots {
        let mut r = Robots { raw: txt.to_string(), ..Default::default() };
        let mut cur: Option<Group> = None;
        let mut last_was_agent = false;
        for line in txt.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((k, v)) = line.split_once(':') else { continue };
            let k = k.trim().to_lowercase();
            let v = v.trim().to_string();
            match k.as_str() {
                "user-agent" => {
                    if !last_was_agent { if let Some(g) = cur.take() { r.groups.push(g); } cur = Some(Group::default()); }
                    cur.get_or_insert_with(Group::default).agents.push(v.to_lowercase());
                    last_was_agent = true;
                }
                "allow" | "disallow" => {
                    last_was_agent = false;
                    if let Some(g) = cur.as_mut() { if !(k == "disallow" && v.is_empty()) { g.rules.push((k == "allow", v)); } }
                }
                "crawl-delay" => { last_was_agent = false; if let Some(g) = cur.as_mut() { g.crawl_delay = v.parse().ok(); } }
                "sitemap" => { r.sitemaps.push(v); }
                "content-signal" => { r.content_signal = Some(v); }
                _ => { last_was_agent = false; }
            }
        }
        if let Some(g) = cur.take() { r.groups.push(g); }
        r
    }

    fn group_for(&self, ua: &str) -> Option<&Group> {
        let ua = ua.to_lowercase();
        // most specific (longest) matching product token wins; then '*'
        let mut best: Option<(&Group, usize)> = None;
        for g in &self.groups {
            for a in &g.agents {
                if a != "*" && ua.contains(a.as_str()) && best.map(|b| a.len() > b.1).unwrap_or(true) { best = Some((g, a.len())); }
            }
        }
        best.map(|b| b.0).or_else(|| self.groups.iter().find(|g| g.agents.iter().any(|a| a == "*")))
    }

    /// Returns (allowed, matching rule).
    pub fn check(&self, ua: &str, path: &str) -> (bool, Option<String>) {
        let Some(g) = self.group_for(ua) else { return (true, None) };
        let mut best: Option<(usize, bool, &str)> = None;
        for (allow, pat) in &g.rules {
            if pattern_match(pat, path) {
                let len = pat.len();
                let better = match best { None => true, Some((l, a, _)) => len > l || (len == l && *allow && !a) };
                if better { best = Some((len, *allow, pat)); }
            }
        }
        match best {
            None => (true, None),
            Some((_, a, p)) => (a, Some(format!("{}: {}", if a { "Allow" } else { "Disallow" }, p))),
        }
    }

    pub fn crawl_delay(&self, ua: &str) -> Option<f64> { self.group_for(ua).and_then(|g| g.crawl_delay) }
}

fn pattern_match(pat: &str, path: &str) -> bool {
    let anchored = pat.ends_with('$');
    let pat = pat.trim_end_matches('$');
    let parts: Vec<&str> = pat.split('*').collect();
    let mut pos = 0usize;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            if !path.starts_with(part) { return false; }
            pos = part.len();
        } else if let Some(f) = path[pos..].find(part) {
            pos += f + part.len();
        } else { return false; }
    }
    if anchored { if parts.last().map(|l| l.is_empty()).unwrap_or(false) { return true; } return pos == path.len(); }
    true
}

/// Known AI crawlers and agents. Purpose: "search" (answers/citations), "user" (fetches on a user's request), "training".
pub const AI_BOTS: &[(&str, &str, &str)] = &[
    ("OAI-SearchBot", "OpenAI", "search"),
    ("ChatGPT-User", "OpenAI", "user"),
    ("GPTBot", "OpenAI", "training"),
    ("Claude-SearchBot", "Anthropic", "search"),
    ("Claude-User", "Anthropic", "user"),
    ("ClaudeBot", "Anthropic", "training"),
    ("PerplexityBot", "Perplexity", "search"),
    ("Perplexity-User", "Perplexity", "user"),
    ("Google-Extended", "Google", "training"),
    ("Googlebot", "Google", "search"),
    ("Bingbot", "Microsoft", "search"),
    ("Applebot", "Apple", "search"),
    ("Applebot-Extended", "Apple", "training"),
    ("DuckAssistBot", "DuckDuckGo", "search"),
    ("Amazonbot", "Amazon", "search"),
    ("meta-externalagent", "Meta", "training"),
    ("meta-externalfetcher", "Meta", "user"),
    ("MistralAI-User", "Mistral", "user"),
    ("cohere-ai", "Cohere", "training"),
    ("CCBot", "Common Crawl", "training"),
    ("Bytespider", "ByteDance", "training"),
    ("Diffbot", "Diffbot", "training"),
    ("YouBot", "You.com", "search"),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        let r = Robots::parse("User-agent: *\nDisallow: /private\nAllow: /private/ok$\n\nUser-agent: GPTBot\nUser-agent: CCBot\nDisallow: /\nSitemap: https://x.test/s.xml");
        assert!(!r.check("Mozilla HEO", "/private/x").0);
        assert!(r.check("HEO", "/private/ok").0);
        assert!(r.check("HEO", "/public").0);
        assert!(!r.check("GPTBot", "/").0);
        assert!(!r.check("CCBot/2.0", "/a").0);
        assert_eq!(r.sitemaps.len(), 1);
        let r2 = Robots::parse("User-agent: *\nDisallow: /*.pdf$");
        assert!(!r2.check("x", "/a/b.pdf").0);
        assert!(r2.check("x", "/a/b.pdf?x").0);
    }
}
