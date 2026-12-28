//! Answer Engine Optimization: question headings, direct answers, FAQ/HowTo schema, readability.
use crate::{findings::{make, Finding}, html::{self, PageData}};
use serde::Serialize;
use serde_json::json;

#[derive(Serialize, Clone, Debug)]
pub struct QA { pub question: String, pub answer: Option<String>, pub answer_words: usize }

#[derive(Serialize, Clone, Debug)]
pub struct Readability { pub flesch: f64, pub grade_label: String }

#[derive(Serialize, Clone, Debug)]
pub struct AeoReport {
    pub url: String, pub score: u8, pub questions: Vec<QA>, pub has_faq_schema: bool, pub has_howto_schema: bool,
    pub lists: usize, pub tables: usize, pub definitions: usize, pub readability: Readability,
    pub findings: Vec<Finding>, pub faq_jsonld: Option<serde_json::Value>,
}

const QWORDS: &[&str] = &["what", "why", "how", "when", "where", "who", "which", "can", "does", "do", "is", "are", "should", "will", "could", "would", "was", "were"];

pub fn is_question(s: &str) -> bool {
    let t = s.trim().to_lowercase();
    t.ends_with('?') || t.split_whitespace().next().map(|w| QWORDS.contains(&w)).unwrap_or(false)
}

fn first_paragraph(s: &str) -> String { s.lines().next().unwrap_or("").to_string() }

pub fn audit(url: &str, pd: &PageData) -> AeoReport {
    let types = html::jsonld_types(&pd.jsonld);
    let has_faq = types.iter().any(|t| t == "FAQPage" || t == "QAPage");
    let has_howto = types.iter().any(|t| t == "HowTo");
    let mut qs = Vec::new();
    for (h, body) in &pd.sections {
        if h.level >= 2 && is_question(&h.text) {
            let ans = first_paragraph(body);
            let words = ans.split_whitespace().count();
            qs.push(QA { question: h.text.clone(), answer: if words > 0 { Some(ans) } else { None }, answer_words: words });
        }
    }
    let def_re = regex::Regex::new(r"(?i)\b[A-Z][\w\s-]{1,40}\s(is|are|refers to|means)\s(a|an|the)\b").unwrap();
    let definitions = def_re.find_iter(&pd.text).count();
    let fl = html::flesch(&pd.text);
    let grade = match fl as i64 { x if x >= 70 => "easy", x if x >= 50 => "fairly easy", x if x >= 30 => "difficult", _ => "very difficult" };
    let mut f = Vec::new();
    if qs.is_empty() { f.push(make("aeo_no_questions", url, "No H2-H6 heading is phrased as a question")); }
    let off: Vec<String> = qs.iter().filter(|q| q.answer_words > 0 && !(25..=90).contains(&q.answer_words)).map(|q| format!("\"{}\" ({} words)", q.question, q.answer_words)).collect();
    if !off.is_empty() { f.push(make("aeo_answer_length", url, off.into_iter().take(5).collect::<Vec<_>>().join("; "))); }
    let answered: Vec<&QA> = qs.iter().filter(|q| q.answer.is_some()).collect();
    if answered.len() >= 2 && !has_faq { f.push(make("aeo_no_faq_schema", url, format!("{} question/answer pairs on the page, no FAQPage JSON-LD", answered.len()))); }
    if pd.word_count > 150 && fl < 40.0 { f.push(make("aeo_readability", url, format!("Flesch reading ease {fl:.0}"))); }
    let faq_jsonld = if answered.len() >= 2 {
        Some(json!({"@context":"https://schema.org","@type":"FAQPage","mainEntity": answered.iter().map(|q| json!({"@type":"Question","name": q.question, "acceptedAnswer": {"@type":"Answer","text": q.answer}})).collect::<Vec<_>>()}))
    } else { None };
    let mut score: i32 = 100;
    if qs.is_empty() { score -= 35; }
    if answered.len() >= 2 && !has_faq { score -= 10; }
    if !qs.is_empty() { let good = qs.iter().filter(|q| (25..=90).contains(&q.answer_words)).count(); score -= ((qs.len() - good) * 20 / qs.len().max(1)) as i32; }
    if pd.lists == 0 && pd.tables == 0 { score -= 10; }
    if fl < 40.0 { score -= 10; }
    if definitions == 0 { score -= 5; }
    AeoReport { url: url.into(), score: score.clamp(0, 100) as u8, questions: qs, has_faq_schema: has_faq, has_howto_schema: has_howto,
        lists: pd.lists, tables: pd.tables, definitions, readability: Readability { flesch: (fl * 10.0).round() / 10.0, grade_label: grade.into() }, findings: f, faq_jsonld }
}
