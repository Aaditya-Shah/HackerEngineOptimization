//! Generative Engine Optimization readiness and AI crawler access.
use crate::{crawl, findings::{make, Finding}, html::{self, PageData}, net, robots::{Robots, AI_BOTS}};
use serde::Serialize;
use url::Url;

#[derive(Serialize, Clone, Debug)]
pub struct BotAccess { pub bot: String, pub owner: String, pub purpose: String, pub allowed: bool, pub rule: Option<String> }

#[derive(Serialize, Clone, Debug)]
pub struct AiAccess {
    pub robots_url: String, pub robots_found: bool, pub llms_txt_found: bool, pub llms_full_found: bool,
    pub bots: Vec<BotAccess>, pub content_signal: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Signal { pub name: String, pub ok: bool, pub detail: String }

#[derive(Serialize, Clone, Debug)]
pub struct GeoReport { pub url: String, pub score: u8, pub signals: Vec<Signal>, pub ai_access: AiAccess, pub findings: Vec<Finding> }

pub async fn ai_access(client: &reqwest::Client, url: &Url, allow_private: bool) -> AiAccess {
    let (robots, _) = crawl::load_robots(client, url, allow_private).await;
    let path = url.path();
    let bots = AI_BOTS.iter().map(|(b, o, p)| {
        let (allowed, rule) = robots.as_ref().map(|r| r.check(b, path)).unwrap_or((true, None));
        BotAccess { bot: b.to_string(), owner: o.to_string(), purpose: p.to_string(), allowed, rule }
    }).collect();
    let exists = |p: &'static str| { let c = client.clone(); let u = url.join(p).ok(); async move {
        match u { Some(u) => net::fetch(&c, &u, allow_private, 64 * 1024).await.map(|f| f.status == 200 && !String::from_utf8_lossy(&f.body).trim_start().starts_with('<')).unwrap_or(false), None => false }
    } };
    let (l1, l2) = tokio::join!(exists("/llms.txt"), exists("/llms-full.txt"));
    AiAccess {
        robots_url: url.join("/robots.txt").map(|u| u.to_string()).unwrap_or_default(),
        robots_found: robots.is_some(), llms_txt_found: l1, llms_full_found: l2, bots,
        content_signal: robots.as_ref().and_then(|r: &Robots| r.content_signal.clone()),
    }
}

pub fn ai_access_findings(url: &str, a: &AiAccess) -> Vec<Finding> {
    let mut f = Vec::new();
    let blocked: Vec<String> = a.bots.iter().filter(|b| !b.allowed && b.purpose != "training").map(|b| format!("{} ({})", b.bot, b.owner)).collect();
    if !blocked.is_empty() { f.push(make("ai_bot_blocked", url, format!("Blocked search/user bots: {}", blocked.join(", ")))); }
    if !a.llms_txt_found { f.push(make("llms_txt_missing", url, "/llms.txt not found")); }
    f
}

pub fn readiness(url: &str, pd: &PageData, access: AiAccess) -> GeoReport {
    let items = html::jsonld_items(&pd.jsonld);
    let types = html::jsonld_types(&pd.jsonld);
    let org = items.iter().find(|i| { let t = i["@type"].to_string(); t.contains("Organization") || t.contains("LocalBusiness") || t.contains("\"Person\"") });
    let org_ok = org.map(|o| o.get("name").is_some() && o.get("sameAs").is_some()).unwrap_or(false);
    let has_date = items.iter().any(|i| i.get("datePublished").is_some() || i.get("dateModified").is_some()) || pd.time_tags > 0;
    let has_author = items.iter().any(|i| i.get("author").is_some()) || pd.author_meta.is_some();
    let stat_re = regex::Regex::new(r"\b\d+(\.\d+)?\s?(%|percent|million|billion|x\b)|\b(19|20)\d{2}\b|\b\d{1,3}(,\d{3})+\b").unwrap();
    let stats = stat_re.find_iter(&pd.text).count();
    let ext = pd.links.iter().filter(|l| !l.internal && !l.nofollow).count();
    let questions = pd.headings.iter().filter(|h| crate::aeo::is_question(&h.text)).count();
    let server_text = pd.word_count >= 150;
    let blocked_search = access.bots.iter().filter(|b| !b.allowed && b.purpose != "training").count();
    let signals = vec![
        Signal { name: "Entity data (Organization/Person with sameAs)".into(), ok: org_ok, detail: if org_ok { "Found".into() } else if org.is_some() { "Entity found but missing name or sameAs".into() } else { "No Organization/Person JSON-LD".into() } },
        Signal { name: "Published/updated date".into(), ok: has_date, detail: if has_date { "Found".into() } else { "No datePublished/dateModified or <time>".into() } },
        Signal { name: "Author attribution".into(), ok: has_author, detail: if has_author { "Found".into() } else { "No author markup or meta".into() } },
        Signal { name: "Concrete facts and numbers".into(), ok: stats >= 3, detail: format!("{stats} numbers, years or percentages") },
        Signal { name: "Outbound sources".into(), ok: ext >= 1, detail: format!("{ext} followed external links") },
        Signal { name: "Structured content (lists/tables)".into(), ok: pd.lists + pd.tables > 0, detail: format!("{} lists, {} tables", pd.lists, pd.tables) },
        Signal { name: "Question-led sections".into(), ok: questions > 0, detail: format!("{questions} question headings") },
        Signal { name: "Text present without JavaScript".into(), ok: server_text, detail: format!("{} words in raw HTML", pd.word_count) },
        Signal { name: "Structured data present".into(), ok: !types.is_empty(), detail: if types.is_empty() { "None".into() } else { types.join(", ") } },
        Signal { name: "AI search bots allowed".into(), ok: blocked_search == 0, detail: if blocked_search == 0 { "All AI search/user bots allowed".into() } else { format!("{blocked_search} blocked") } },
        Signal { name: "llms.txt published".into(), ok: access.llms_txt_found, detail: if access.llms_txt_found { "Found".into() } else { "Not found (optional, proposed standard)".into() } },
        Signal { name: "Markdown alternate".into(), ok: pd.md_alternate.is_some(), detail: pd.md_alternate.clone().unwrap_or_else(|| "No <link rel=alternate type=text/markdown>".into()) },
    ];
    let weights = [14, 10, 8, 10, 6, 8, 8, 14, 6, 10, 3, 3];
    let total: u32 = weights.iter().sum();
    let got: u32 = signals.iter().zip(weights.iter()).filter(|(s, _)| s.ok).map(|(_, w)| *w).sum();
    let mut f = Vec::new();
    if !org_ok { f.push(make("geo_no_org_entity", url, signals[0].detail.clone())); }
    if !has_date { f.push(make("geo_no_dates", url, signals[1].detail.clone())); }
    if !has_author { f.push(make("geo_no_author", url, signals[2].detail.clone())); }
    if stats < 3 { f.push(make("geo_no_stats", url, signals[3].detail.clone())); }
    if ext == 0 { f.push(make("geo_no_sources", url, "No followed external links")); }
    if !server_text && pd.script_count >= 3 { f.push(make("js_only_content", url, format!("{} words in raw HTML, {} scripts", pd.word_count, pd.script_count))); }
    f.extend(ai_access_findings(url, &access));
    GeoReport { url: url.into(), score: (got * 100 / total) as u8, signals, ai_access: access, findings: f }
}
