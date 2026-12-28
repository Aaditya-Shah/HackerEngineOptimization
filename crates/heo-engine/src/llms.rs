//! llms.txt / llms-full.txt generation and validation (llmstxt.org format; v2.1 "Base URL:" accepted).
//! Only links HEO actually crawled are written. llms.txt is a proposed convention, not a ranking factor.
use crate::crawl::PageRecord;
use serde::Serialize;
use std::collections::BTreeMap;

pub fn generate(site_name: &str, summary: Option<&str>, pages: &[PageRecord]) -> String {
    let mut out = format!("# {}\n\n", site_name.trim());
    if let Some(s) = summary.filter(|s| !s.trim().is_empty()) { out.push_str(&format!("> {}\n\n", s.trim().replace('\n', " "))); }
    let mut sections: BTreeMap<String, Vec<&PageRecord>> = BTreeMap::new();
    for p in pages.iter().filter(|p| p.indexable) {
        let path = url::Url::parse(&p.final_url).map(|u| u.path().to_string()).unwrap_or_default();
        let seg = path.trim_matches('/').split('/').next().unwrap_or("").to_string();
        let key = if seg.is_empty() || p.depth == 0 { "Main pages".to_string() } else { title_case(&seg) };
        sections.entry(key).or_default().push(p);
    }
    let mut keys: Vec<String> = sections.keys().cloned().collect();
    keys.sort_by_key(|k| (k != "Main pages", k.clone()));
    for k in keys {
        let mut items = sections.remove(&k).unwrap_or_default();
        items.sort_by_key(|p| (p.depth, p.final_url.clone()));
        out.push_str(&format!("## {k}\n\n"));
        for p in items.iter().take(60) {
            let name = p.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| p.final_url.clone()).replace(['[', ']'], "");
            match p.meta_description.as_deref().filter(|d| !d.trim().is_empty()) {
                Some(d) => out.push_str(&format!("- [{}]({}): {}\n", name.trim(), p.final_url, d.trim().replace('\n', " "))),
                None => out.push_str(&format!("- [{}]({})\n", name.trim(), p.final_url)),
            }
        }
        out.push('\n');
    }
    out
}

fn title_case(s: &str) -> String {
    s.split(['-', '_']).filter(|w| !w.is_empty()).map(|w| { let mut c = w.chars(); match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() } }).collect::<Vec<_>>().join(" ")
}

#[derive(Serialize, Debug)]
pub struct Section { pub name: String, pub links: usize }

#[derive(Serialize, Debug)]
pub struct Validation { pub valid: bool, pub errors: Vec<String>, pub warnings: Vec<String>, pub sections: Vec<Section> }

pub fn validate(text: &str) -> Validation {
    let mut errors = Vec::new(); let mut warnings = Vec::new(); let mut sections: Vec<Section> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().position(|l| !l.trim().is_empty());
    match first {
        None => errors.push("File is empty".into()),
        Some(i) => if !lines[i].starts_with("# ") { errors.push(format!("Line {}: the file must start with an H1 title (\"# Name\")", i + 1)); },
    }
    if text.trim_start().starts_with('<') { errors.push("This looks like HTML, not Markdown (the server may be returning a page instead of the file)".into()); }
    let h1s = lines.iter().filter(|l| l.starts_with("# ")).count();
    if h1s > 1 { errors.push(format!("{h1s} H1 headings; only one is allowed")); }
    if !lines.iter().any(|l| l.starts_with("> ")) { warnings.push("No blockquote summary (\"> ...\") after the title".into()); }
    let link_re = regex::Regex::new(r"^\s*[-*]\s+\[([^\]]+)\]\(([^)\s]+)\)(:\s*.*)?$").unwrap();
    let has_base = lines.iter().any(|l| l.trim_start().to_lowercase().starts_with("base url:"));
    for (n, l) in lines.iter().enumerate() {
        if let Some(name) = l.strip_prefix("## ") {
            if name.trim().eq_ignore_ascii_case("optional") { warnings.push("\"Optional\" section is legacy in llms.txt v2.1; still accepted".into()); }
            sections.push(Section { name: name.trim().into(), links: 0 });
        } else if l.trim_start().starts_with("- ") || l.trim_start().starts_with("* ") {
            if let Some(c) = link_re.captures(l) {
                if let Some(s) = sections.last_mut() { s.links += 1; } else { warnings.push(format!("Line {}: link list before any H2 section", n + 1)); }
                let href = &c[2];
                if !(href.starts_with("http://") || href.starts_with("https://")) && !has_base { warnings.push(format!("Line {}: relative link {href} without a \"Base URL:\" line", n + 1)); }
            } else if !sections.is_empty() { warnings.push(format!("Line {}: list item is not a \"[name](url): notes\" link", n + 1)); }
        } else if l.starts_with("### ") || l.starts_with("#### ") {
            warnings.push(format!("Line {}: only H1 and H2 headings are part of the format", n + 1));
        }
    }
    if sections.is_empty() { warnings.push("No H2 sections with link lists".into()); }
    Validation { valid: errors.is_empty(), errors, warnings, sections }
}

#[cfg(test)]
mod tests {
    #[test]
    fn validate_ok() {
        let v = super::validate("# Site\n\n> Summary\n\n## Docs\n\n- [A](https://x.test/a): notes\n");
        assert!(v.valid); assert_eq!(v.sections[0].links, 1);
        assert!(!super::validate("<html>").valid);
    }
}
