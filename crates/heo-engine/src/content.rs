//! Content studio: analysis (keyword coverage, readability, entities, internal links, duplication) that
//! works offline, plus AI drafting with the user's chosen provider. AI output is always a draft to review.
use crate::{app::{bad, not_found, App}, html, keywords};
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

fn words(t: &str) -> Vec<String> { t.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect() }

fn count_phrase(hay: &str, phrase: &str) -> usize {
    if phrase.trim().is_empty() { return 0; }
    let re = match regex::Regex::new(&format!(r"(?i)\b{}\b", regex::escape(phrase.trim()))) { Ok(r) => r, Err(_) => return 0 };
    re.find_iter(hay).count()
}

/// Proper-noun phrases (1-4 capitalised words) as a light, offline entity signal.
pub fn entities(text: &str) -> Vec<(String, usize)> {
    let re = regex::Regex::new(r"\b([A-Z][a-zA-Z0-9&]+(?:\s+[A-Z][a-zA-Z0-9&]+){0,3})\b").unwrap();
    let stop: HashSet<&str> = ["The", "A", "An", "This", "That", "These", "Those", "It", "In", "On", "For", "And", "But", "Or", "If", "When", "What", "Why", "How", "We", "You", "Our", "Your", "I", "Is", "Are", "With", "To", "Of", "At", "By", "From", "As", "Be", "Can", "Do", "Does"].into_iter().collect();
    let mut m: HashMap<String, usize> = HashMap::new();
    for c in re.captures_iter(text) {
        let p = c[1].to_string();
        if stop.contains(p.as_str()) || p.len() < 3 { continue; }
        let p = p.split_whitespace().skip_while(|w| stop.contains(w)).collect::<Vec<_>>().join(" ");
        if p.len() >= 3 { *m.entry(p).or_default() += 1; }
    }
    let mut v: Vec<(String, usize)> = m.into_iter().filter(|(_, n)| *n >= 2).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(25); v
}

impl App {
    /// Analyse a URL, HTML or plain text against an optional target keyword and the site's data.
    pub async fn content_analyze(&self, b: &Value) -> Result<Value> {
        let keyword = b["keyword"].as_str().unwrap_or("").trim().to_lowercase();
        let (url, pd) = if let Some(u) = b["url"].as_str().filter(|s| !s.trim().is_empty()) {
            let u = crate::net::normalize_url(u).map_err(|e| bad(e.to_string()))?;
            let client = crate::net::client(&self.ua(), 25);
            let f = crate::net::fetch(&client, &u, self.allow_private(), 8 * 1024 * 1024).await.map_err(|e| bad(format!("could not fetch {u}: {e}")))?;
            (Some(f.final_url.to_string()), html::parse(&String::from_utf8_lossy(&f.body), &f.final_url))
        } else if let Some(hs) = b["html"].as_str().filter(|s| !s.trim().is_empty()) {
            (None, html::parse(hs, &url::Url::parse("https://example.invalid/").unwrap()))
        } else if let Some(t) = b["text"].as_str().filter(|s| !s.trim().is_empty()) {
            // Markdown/plain text: headings from lines starting with #
            let mut wrapped = String::from("<html><body>");
            for line in t.lines() {
                let l = line.trim();
                let lvl = l.chars().take_while(|c| *c == '#').count();
                if lvl > 0 && lvl <= 6 { wrapped.push_str(&format!("<h{lvl}>{}</h{lvl}>", escape(l[lvl..].trim()))); }
                else if let Some(item) = l.strip_prefix("- ").or(l.strip_prefix("* ")) { wrapped.push_str(&format!("<ul><li>{}</li></ul>", escape(item))); }
                else if !l.is_empty() { wrapped.push_str(&format!("<p>{}</p>", escape(l))); }
            }
            wrapped.push_str("</body></html>");
            (None, html::parse(&wrapped, &url::Url::parse("https://example.invalid/").unwrap()))
        } else { return Err(bad("url, html or text is required")); };
        let text = &pd.text;
        let wc = pd.word_count;
        let site_id = b["site_id"].as_i64().or_else(|| url.as_deref().and_then(|u| self.find_site_by_url(u).ok().flatten()));
        let mut findings: Vec<Value> = Vec::new();
        let mut kw = Value::Null;
        if !keyword.is_empty() {
            let first100: String = text.split_whitespace().take(100).collect::<Vec<_>>().join(" ");
            let in_title = pd.title.as_deref().map(|t| count_phrase(t, &keyword) > 0).unwrap_or(false);
            let in_h1 = pd.headings.iter().any(|h| h.level == 1 && count_phrase(&h.text, &keyword) > 0);
            let in_sub = pd.headings.iter().filter(|h| h.level > 1 && count_phrase(&h.text, &keyword) > 0).count();
            let in_meta = pd.meta_description.as_deref().map(|t| count_phrase(t, &keyword) > 0).unwrap_or(false);
            let n = count_phrase(text, &keyword);
            let density = if wc > 0 { n as f64 * keyword.split_whitespace().count() as f64 / wc as f64 * 100.0 } else { 0.0 };
            if url.is_some() && !in_title { findings.push(json!({"severity": "high", "text": format!("The title does not contain \"{keyword}\".")})); }
            if !in_h1 && !pd.headings.is_empty() { findings.push(json!({"severity": "medium", "text": format!("The H1 does not contain \"{keyword}\".")})); }
            if count_phrase(&first100, &keyword) == 0 { findings.push(json!({"severity": "medium", "text": "The keyword is not in the first 100 words."})); }
            if density > 3.0 { findings.push(json!({"severity": "medium", "text": format!("The keyword makes up {density:.1}% of the words; this reads as stuffing. Aim for natural use.")})); }
            kw = json!({"keyword": keyword, "occurrences": n, "density_pct": (density * 100.0).round() / 100.0, "in_title": in_title, "in_h1": in_h1, "in_subheadings": in_sub, "in_meta_description": in_meta, "in_first_100_words": count_phrase(&first100, &keyword) > 0});
        }
        // related keywords and questions from the site's keyword list (real data the user added)
        let mut related = Vec::new(); let mut questions = Vec::new();
        if let Some(sid) = site_id {
            let target = keywords::tokens(&keyword);
            for k in self.list_keywords(sid).unwrap_or_default() {
                let kk = k["keyword"].as_str().unwrap_or("").to_string();
                if kk == keyword { continue; }
                let t = keywords::tokens(&kk);
                let related_to_target = !target.is_empty() && t.intersection(&target).count() > 0;
                let covered = count_phrase(text, &kk) > 0 || (!t.is_empty() && t.iter().all(|w| words(text).iter().any(|x| x.starts_with(w.as_str()))));
                if k["is_question"] == true && (related_to_target || target.is_empty()) {
                    let answered = pd.headings.iter().any(|h| { let ht = keywords::tokens(&h.text); !t.is_empty() && t.iter().filter(|w| ht.contains(*w)).count() * 2 >= t.len() });
                    questions.push(json!({"question": kk, "answered_as_heading": answered}));
                } else if related_to_target { related.push(json!({"keyword": kk, "covered": covered})); }
            }
        }
        let missing_related = related.iter().filter(|r| r["covered"] == false).count();
        if missing_related > 0 { findings.push(json!({"severity": "low", "text": format!("{missing_related} related keywords from your list are not covered.")})); }
        // internal links from the latest crawl
        let mut links = Vec::new(); let mut dup = Value::Null;
        if let Some(sid) = site_id {
            if let Some(cid) = self.db.opt_i64("SELECT id FROM crawls WHERE site_id=?1 AND status IN ('done','cancelled') ORDER BY id DESC LIMIT 1", [sid])? {
                let pages = crate::crawl::load_pages(self, cid)?;
                let ctoks: HashSet<String> = { let mut s = keywords::tokens(&keyword); s.extend(pd.headings.iter().flat_map(|h| keywords::tokens(&h.text))); s };
                let linked: HashSet<&str> = pd.links.iter().map(|l| l.url.as_str()).collect();
                let mut scored: Vec<(usize, &crate::crawl::PageRecord)> = pages.iter().filter(|p| p.indexable && Some(p.final_url.as_str()) != url.as_deref() && !linked.contains(p.final_url.as_str()))
                    .map(|p| { let pt = keywords::tokens(&format!("{} {}", p.title.clone().unwrap_or_default(), p.h1.join(" "))); (pt.intersection(&ctoks).count(), p) }).filter(|(n, _)| *n > 0).collect();
                scored.sort_by(|a, b| b.0.cmp(&a.0));
                links = scored.into_iter().take(10).map(|(n, p)| json!({"url": p.final_url, "title": p.title, "shared_terms": n, "suggested_anchor": p.h1.first().cloned().or(p.title.clone())})).collect();
                let sh = html::simhash(text);
                if sh != 0 && wc >= 50 {
                    if let Some((d, p)) = pages.iter().filter(|p| p.simhash != 0 && Some(p.final_url.as_str()) != url.as_deref()).map(|p| ((p.simhash ^ sh).count_ones(), p)).min_by_key(|x| x.0) {
                        if d <= 6 { dup = json!({"url": p.final_url, "similarity_pct": 100 - d * 100 / 64}); findings.push(json!({"severity": "high", "text": format!("Very similar to {} (about {}% alike).", p.final_url, 100 - d * 100 / 64)})); }
                    }
                }
            }
        }
        let fl = html::flesch(text);
        if wc > 150 && fl < 40.0 { findings.push(json!({"severity": "low", "text": format!("Hard to read (Flesch {fl:.0}). Shorter sentences and plainer words help readers and answer engines.")})); }
        if wc < 300 && b["text"].is_null() { findings.push(json!({"severity": "medium", "text": format!("Only {wc} words; most competitive topics need more depth.")})); }
        let year_re = regex::Regex::new(r"\b(20[0-3]\d)\b").unwrap();
        let years: Vec<i32> = year_re.captures_iter(text).filter_map(|c| c[1].parse().ok()).collect();
        let newest = years.iter().max().copied();
        let this_year = chrono::Utc::now().format("%Y").to_string().parse::<i32>().unwrap_or(2026);
        if let Some(y) = newest { if y < this_year - 1 { findings.push(json!({"severity": "low", "text": format!("The newest year mentioned is {y}; check whether facts need updating.")})); } }
        let ents = entities(text);
        let mut score: i32 = 100;
        for f in &findings { score -= match f["severity"].as_str() { Some("high") => 15, Some("medium") => 8, _ => 3 }; }
        Ok(json!({"url": url, "site_id": site_id, "score": score.clamp(0, 100), "score_note": "HEO content score, a checklist summary, not a ranking prediction",
            "word_count": wc, "readability": {"flesch": (fl * 10.0).round() / 10.0}, "headings": pd.headings, "keyword": kw,
            "related_keywords": related, "questions": questions, "entities": ents.into_iter().map(|(e, n)| json!({"entity": e, "mentions": n})).collect::<Vec<_>>(),
            "internal_link_suggestions": links, "near_duplicate": dup, "newest_year_mentioned": newest, "lists": pd.lists, "tables": pd.tables, "images": pd.images.len(),
            "findings": findings}))
    }

    fn site_context(&self, site_id: Option<i64>) -> String {
        let Some(sid) = site_id else { return String::new() };
        let Ok(site) = self.site(sid) else { return String::new() };
        format!("The website is {} ({}). Brand name: {}.", site["name"].as_str().unwrap_or(""), site["url"].as_str().unwrap_or(""), site["brand"].as_str().filter(|s| !s.is_empty()).unwrap_or(site["name"].as_str().unwrap_or("")))
    }

    /// AI writing tasks: brief, outline, draft, rewrite, metadata, faq. Saved as a content document with versions.
    pub async fn content_generate(&self, b: &Value) -> Result<Value> {
        let kind = b["kind"].as_str().ok_or_else(|| bad("kind is required: brief, outline, draft, rewrite, metadata, faq, marketing_plan, press_release, pr_pitch, outreach_email, social_post, newsletter or review_reply"))?;
        let pid = b["provider_id"].as_i64().ok_or_else(|| bad("pick an AI provider (add one under AI Providers)"))?;
        let provider = self.provider_cfg(pid)?;
        let site_id = b["site_id"].as_i64();
        let keyword = b["keyword"].as_str().unwrap_or("").trim().to_string();
        let source = b["source_text"].as_str().unwrap_or("").to_string();
        let instruction = b["instruction"].as_str().unwrap_or("").trim().to_string();
        let ctx = self.site_context(site_id);
        let mut facts = String::new();
        if let Some(sid) = site_id {
            let rel: Vec<String> = self.list_keywords(sid).unwrap_or_default().iter().filter_map(|k| k["keyword"].as_str().map(String::from))
                .filter(|k| !keyword.is_empty() && keywords::tokens(k).intersection(&keywords::tokens(&keyword)).count() > 0 && *k != keyword.to_lowercase()).take(25).collect();
            if !rel.is_empty() { facts.push_str(&format!("Related keywords the site tracks: {}.\n", rel.join("; "))); }
            if let Some(r) = self.db.row("SELECT top FROM rank_checks WHERE site_id=?1 AND keyword=?2 AND error IS NULL ORDER BY id DESC LIMIT 1", rusqlite::params![sid, keyword.to_lowercase()])? {
                let top: Vec<Value> = serde_json::from_str(r["top"].as_str().unwrap_or("[]")).unwrap_or_default();
                let list: Vec<String> = top.iter().take(10).map(|t| format!("{}. {} ({})", t["position"], t["title"].as_str().unwrap_or(""), t["url"].as_str().unwrap_or(""))).collect();
                if !list.is_empty() { facts.push_str(&format!("Current Google top results for this keyword (from the user's rank tracker):\n{}\n", list.join("\n"))); }
            }
        }
        let rules = "Rules: write for people first; be specific and accurate; do not invent statistics, quotes, studies, prices or customer names (write [add source] where a fact needs one); use plain language; use descriptive headings; put a direct 40-60 word answer under each question heading.";
        let (system, prompt, title) = match kind {
            "brief" => { if keyword.is_empty() { return Err(bad("keyword is required")); }
                ("You are a senior SEO content strategist.".to_string(), format!("{ctx}\n{facts}\nWrite a content brief in Markdown for the target keyword \"{keyword}\". Include: search intent, audience, recommended title (under 60 characters) and meta description (under 155 characters), angle that beats the current results, H2/H3 outline, questions to answer, entities and subtopics to cover, internal pages to link if known, word-count range with a reason, and E-E-A-T notes (expertise, sources to cite).\n{rules}"), format!("Brief: {keyword}")) }
            "outline" => { if keyword.is_empty() { return Err(bad("keyword is required")); }
                ("You are a senior SEO editor.".to_string(), format!("{ctx}\n{facts}\nWrite a detailed H1/H2/H3 outline in Markdown for an article targeting \"{keyword}\". Under each heading give 1-2 lines on what it must cover. Include an FAQ section with real user questions.\n{rules}"), format!("Outline: {keyword}")) }
            "draft" => { if keyword.is_empty() && source.is_empty() { return Err(bad("keyword or source_text (a brief or outline) is required")); }
                ("You are an expert writer who writes clear, useful, original articles.".to_string(), format!("{ctx}\n{facts}\nWrite a complete article in Markdown{}.{}\n{rules}", if keyword.is_empty() { String::new() } else { format!(" targeting \"{keyword}\"") }, if source.is_empty() { String::new() } else { format!(" Follow this brief/outline:\n\n{source}") }), format!("Draft: {}", if keyword.is_empty() { "article" } else { keyword.as_str() })) }
            "rewrite" => { if source.is_empty() { return Err(bad("source_text is required")); }
                ("You are a careful editor. Keep facts and meaning; improve clarity, structure and search intent alignment.".to_string(), format!("{ctx}\nRewrite the text below in Markdown. {}{}\n{rules}\n\nTEXT:\n{source}", if instruction.is_empty() { "Make it clearer and better structured." } else { instruction.as_str() }, if keyword.is_empty() { String::new() } else { format!(" Target keyword: \"{keyword}\".") }), "Rewrite".to_string()) }
            "metadata" => { if source.is_empty() && b["url"].is_null() { return Err(bad("source_text or url is required")); }
                let text = if let Some(u) = b["url"].as_str() { let a = self.content_analyze(&json!({"url": u})).await?; let hd: Vec<String> = a["headings"].as_array().cloned().unwrap_or_default().iter().filter_map(|h| h["text"].as_str().map(String::from)).collect(); format!("URL: {u}\nHeadings: {}", hd.join(" | ")) } else { source.chars().take(6000).collect() };
                ("You write search result titles and descriptions.".to_string(), format!("{ctx}\nGive 3 title options (under 60 characters) and 3 meta description options (120-155 characters){} for this page. Answer with JSON only: {{\"titles\":[...],\"descriptions\":[...]}}.\n\n{text}", if keyword.is_empty() { String::new() } else { format!(" that include \"{keyword}\" naturally") }), "Metadata".to_string()) }
            "faq" => { if source.is_empty() { return Err(bad("source_text is required")); }
                ("You write FAQ sections that answer real questions directly.".to_string(), format!("Write 5-8 FAQs in Markdown (### question, then a 40-60 word answer) based only on the text below. Do not add facts that are not in the text.\n\nTEXT:\n{source}"), "FAQ".to_string()) }
            "marketing_plan" => { let sid = site_id.ok_or_else(|| bad("site_id is required"))?;
                let plan = self.optimization_plan(sid)?; let snap = self.site_snapshot(sid)?;
                let acts: Vec<String> = plan["actions"].as_array().cloned().unwrap_or_default().iter().take(15).map(|a| format!("- [{}] {} (est. {}h)", a["area"].as_str().unwrap_or(""), a["title"].as_str().unwrap_or(""), a["effort_hours_estimate"])).collect();
                ("You are a senior growth marketer who plans honest, sustainable SEO, AI-search and PR campaigns.".to_string(), format!("{ctx}\n{facts}\nMeasured data from HEO (do not invent other numbers):\n{}\nPrioritised actions:\n{}\n\nWrite a 90-day marketing plan in Markdown: goals with measurable targets (stated as targets, not promises), weekly timeline, content calendar, technical fixes, AI-assistant visibility work (ChatGPT, Gemini, Perplexity, Claude, Copilot, Google AI Overviews), digital PR and partnership ideas, social distribution, and how each item will be measured in HEO. {}\nNo spam, link buying, fake reviews or misleading tactics.", serde_json::to_string_pretty(&snap).unwrap_or_default().chars().take(6000).collect::<String>(), acts.join("\n"), instruction), "Marketing plan".to_string()) }
            "press_release" => { if source.is_empty() && instruction.is_empty() { return Err(bad("describe the news in instruction or source_text")); }
                ("You write factual, newsworthy press releases in AP style.".to_string(), format!("{ctx}\nWrite a press release (headline, sub-headline, dateline placeholder, 4-6 paragraphs, a quote placeholder marked [QUOTE: name, title], boilerplate, media contact placeholder). Use only the facts given; mark anything missing as [ADD].\n\nNEWS:\n{instruction}\n{source}"), "Press release".to_string()) }
            "pr_pitch" => { if instruction.is_empty() && source.is_empty() { return Err(bad("say who the pitch is for and the angle in instruction")); }
                ("You write short, personal, honest pitches to journalists and site editors.".to_string(), format!("{ctx}\n{facts}\nWrite a pitch email (subject line + under 150 words) for: {instruction}. Offer real value (data, expert comment, a useful resource). No flattery templates, no false urgency, no request for a paid or followed link. Leave the recipient's name as [NAME].\n{source}"), "PR pitch".to_string()) }
            "outreach_email" => { if instruction.is_empty() && source.is_empty() { return Err(bad("describe the situation in instruction, e.g. 'they link to our old URL /pricing-2023'")); }
                ("You write polite, brief outreach emails.".to_string(), format!("{ctx}\nWrite a short outreach email (subject + under 120 words) for this situation: {instruction}. Be specific, helpful and easy to say yes or no to. Leave the recipient as [NAME]. Do not offer payment for links.\n{source}"), "Outreach email".to_string()) }
            "social_post" => { if source.is_empty() && instruction.is_empty() && keyword.is_empty() { return Err(bad("give source_text (e.g. an article) or an instruction")); }
                ("You write engaging, non-spammy social posts.".to_string(), format!("{ctx}\nWrite 3 LinkedIn posts (100-200 words) and 3 X posts (under 270 characters) {}. Hooks in the first line, one clear idea each, no hashtag stuffing (max 3), no engagement bait.\n{}\n{source}", if keyword.is_empty() { String::new() } else { format!("about \"{keyword}\"") }, instruction), "Social posts".to_string()) }
            "newsletter" => { if source.is_empty() && instruction.is_empty() { return Err(bad("give source_text or an instruction")); }
                ("You write useful email newsletters people want to read.".to_string(), format!("{ctx}\nWrite a newsletter issue in Markdown: subject line options (3), preview text, a short intro, 2-4 sections, one clear call to action. {instruction}\n{source}\n{rules}"), "Newsletter".to_string()) }
            "review_reply" => { if source.is_empty() { return Err(bad("paste the customer's review in source_text")); }
                ("You write short, sincere replies from a business owner to customer reviews.".to_string(), format!("{ctx}\nWrite 2 reply options (each under 90 words) to the customer review below. Thank them by first name if given, respond to the specific points, never argue or blame, take a serious complaint offline by inviting them to contact the business (leave contact details as [CONTACT]), and do not offer discounts or anything in exchange for changing the review. Do not invent facts about what happened. {instruction}\n\nREVIEW:\n{source}"), "Review reply".to_string()) }
            k => return Err(bad(format!("unknown kind {k}"))),
        };
        let a = crate::ai::ask(&provider, Some(&system), &prompt).await.map_err(|e| bad(e.to_string()))?;
        let mut body = a.text.trim().to_string();
        let mut parsed = Value::Null;
        if kind == "metadata" {
            let j = body.trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
            parsed = serde_json::from_str(j).unwrap_or(Value::Null);
        }
        if body.is_empty() { return Err(bad("the AI provider returned an empty answer")); }
        let meta = json!({"provider": provider.name, "model": provider.model, "generated_at": crate::now(), "kind": kind, "ai_generated": true, "latency_ms": a.latency_ms});
        let doc_title = b["title"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or(title);
        let id = self.db.insert("INSERT INTO content_docs (site_id, kind, title, keyword, body, meta, status, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,'draft',?7,?7)",
            rusqlite::params![site_id, kind, doc_title, keyword, body, meta.to_string(), crate::now()])?;
        self.db.insert("INSERT INTO content_versions (doc_id, body, note, created_at) VALUES (?1,?2,?3,?4)", rusqlite::params![id, body, format!("Generated by {} ({})", provider.name, provider.model), crate::now()])?;
        if kind != "metadata" { body.push_str(""); }
        let mut doc = self.get_doc(id)?;
        doc["parsed"] = parsed;
        doc["review_note"] = json!("AI-written draft. Check facts, add sources and your own experience before publishing.");
        Ok(doc)
    }

    pub fn list_docs(&self, site_id: Option<i64>) -> Result<Vec<Value>> {
        let rows = match site_id { Some(s) => self.db.rows("SELECT id, site_id, kind, title, keyword, status, meta, created_at, updated_at, length(body) AS chars FROM content_docs WHERE site_id=?1 ORDER BY id DESC", [s])?,
            None => self.db.rows("SELECT id, site_id, kind, title, keyword, status, meta, created_at, updated_at, length(body) AS chars FROM content_docs ORDER BY id DESC LIMIT 300", [])? };
        Ok(rows.into_iter().map(|mut m| { crate::db::parse_json_cols(&mut m, &["meta"]); Value::Object(m) }).collect())
    }
    pub fn get_doc(&self, id: i64) -> Result<Value> {
        let mut m = self.db.row("SELECT * FROM content_docs WHERE id=?1", [id])?.ok_or_else(|| not_found("document"))?;
        crate::db::parse_json_cols(&mut m, &["meta"]);
        m.insert("versions".into(), json!(self.db.rows("SELECT id, note, created_at, length(body) AS chars FROM content_versions WHERE doc_id=?1 ORDER BY id DESC", [id])?));
        Ok(Value::Object(m))
    }
    pub fn save_doc(&self, b: &Value) -> Result<Value> {
        let body = b["body"].as_str().ok_or_else(|| bad("body is required"))?;
        let note = b["note"].as_str().unwrap_or("Edited");
        match b["id"].as_i64() {
            Some(id) => {
                let cur = self.get_doc(id)?;
                self.db.exec("UPDATE content_docs SET body=?1, title=?2, keyword=?3, status=?4, updated_at=?5 WHERE id=?6", rusqlite::params![body,
                    b["title"].as_str().unwrap_or(cur["title"].as_str().unwrap_or("")), b["keyword"].as_str().unwrap_or(cur["keyword"].as_str().unwrap_or("")), b["status"].as_str().unwrap_or(cur["status"].as_str().unwrap_or("draft")), crate::now(), id])?;
                if cur["body"].as_str() != Some(body) { self.db.insert("INSERT INTO content_versions (doc_id, body, note, created_at) VALUES (?1,?2,?3,?4)", rusqlite::params![id, body, note, crate::now()])?; }
                self.get_doc(id)
            }
            None => {
                let id = self.db.insert("INSERT INTO content_docs (site_id, kind, title, keyword, body, meta, status, created_at, updated_at) VALUES (?1,'manual',?2,?3,?4,'{}','draft',?5,?5)",
                    rusqlite::params![b["site_id"].as_i64(), b["title"].as_str().unwrap_or("Untitled"), b["keyword"].as_str().unwrap_or(""), body, crate::now()])?;
                self.db.insert("INSERT INTO content_versions (doc_id, body, note, created_at) VALUES (?1,?2,'Created',?3)", rusqlite::params![id, body, crate::now()])?;
                self.get_doc(id)
            }
        }
    }
    pub fn doc_version(&self, version_id: i64) -> Result<Value> { Ok(Value::Object(self.db.row("SELECT * FROM content_versions WHERE id=?1", [version_id])?.ok_or_else(|| not_found("version"))?)) }
    pub fn delete_doc(&self, id: i64) -> Result<Value> { self.db.exec("DELETE FROM content_docs WHERE id=?1", [id])?; Ok(json!({"ok": true})) }
}

fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }

/// Minimal Markdown → HTML for publishing drafts (headings, paragraphs, lists, bold/italic, links, code).
pub fn markdown_to_html(md: &str) -> String {
    let inline = |s: &str| -> String {
        let s = escape(s);
        let s = regex::Regex::new(r"\*\*(.+?)\*\*").unwrap().replace_all(&s, "<strong>$1</strong>").to_string();
        let s = regex::Regex::new(r"\*(.+?)\*").unwrap().replace_all(&s, "<em>$1</em>").to_string();
        let s = regex::Regex::new(r"`([^`]+)`").unwrap().replace_all(&s, "<code>$1</code>").to_string();
        regex::Regex::new(r"\[([^\]]+)\]\((https?://[^)\s]+)\)").unwrap().replace_all(&s, "<a href=\"$2\">$1</a>").to_string()
    };
    let mut out = String::new(); let mut list: Option<&str> = None; let mut para: Vec<String> = Vec::new(); let mut code = false;
    let flush = |out: &mut String, para: &mut Vec<String>| { if !para.is_empty() { out.push_str(&format!("<p>{}</p>\n", para.join(" "))); para.clear(); } };
    for line in md.lines() {
        let l = line.trim_end();
        if l.trim_start().starts_with("```") { flush(&mut out, &mut para); if code { out.push_str("</code></pre>\n"); } else { out.push_str("<pre><code>"); } code = !code; continue; }
        if code { out.push_str(&escape(l)); out.push('\n'); continue; }
        let t = l.trim();
        let is_ul = t.starts_with("- ") || t.starts_with("* ");
        let is_ol = regex::Regex::new(r"^\d+\.\s").unwrap().is_match(t);
        if list.is_some() && !(is_ul || is_ol) { out.push_str(&format!("</{}>\n", list.take().unwrap())); }
        if t.is_empty() { flush(&mut out, &mut para); continue; }
        let lvl = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&lvl) && t.chars().nth(lvl) == Some(' ') { flush(&mut out, &mut para); out.push_str(&format!("<h{lvl}>{}</h{lvl}>\n", inline(t[lvl..].trim()))); continue; }
        if is_ul || is_ol {
            flush(&mut out, &mut para);
            let tag = if is_ul { "ul" } else { "ol" };
            if list != Some(tag) { if let Some(o) = list.take() { out.push_str(&format!("</{o}>\n")); } out.push_str(&format!("<{tag}>\n")); list = Some(tag); }
            let item = if is_ul { &t[2..] } else { t.splitn(2, ". ").nth(1).unwrap_or("") };
            out.push_str(&format!("<li>{}</li>\n", inline(item)));
            continue;
        }
        if let Some(q) = t.strip_prefix("> ") { flush(&mut out, &mut para); out.push_str(&format!("<blockquote>{}</blockquote>\n", inline(q))); continue; }
        para.push(inline(t));
    }
    flush(&mut out, &mut para);
    if let Some(o) = list { out.push_str(&format!("</{o}>\n")); }
    if code { out.push_str("</code></pre>\n"); }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn md() {
        let h = super::markdown_to_html("# Title\n\nHello **world** [x](https://a.test)\n\n- a\n- b\n\n1. one\n2. two");
        assert!(h.contains("<h1>Title</h1>") && h.contains("<strong>world</strong>") && h.contains("<ul>") && h.contains("<ol>") && h.contains("href=\"https://a.test\""));
        let e = super::entities("Nimbus Notes is great. Nimbus Notes syncs. The Team uses Evernote and Evernote.");
        assert!(e.iter().any(|(n, _)| n == "Nimbus Notes"));
    }
}
