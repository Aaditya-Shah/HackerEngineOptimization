//! Crawl comparison: what got fixed, what is new, which pages appeared, disappeared or changed status.
use crate::app::{bad, App};
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

impl App {
    pub fn compare_crawls(&self, a: i64, b: i64) -> Result<Value> {
        let ca = self.get_crawl(a)?; let cb = self.get_crawl(b)?;
        if ca["site_id"] != cb["site_id"] { return Err(bad("both crawls must belong to the same site")); }
        let fa = crate::audit::load_findings(self, a)?; let fb = crate::audit::load_findings(self, b)?;
        let key = |f: &crate::findings::Finding| format!("{}|{}", f.code, f.url);
        let ka: HashSet<String> = fa.iter().map(key).collect(); let kb: HashSet<String> = fb.iter().map(key).collect();
        let fixed: Vec<&crate::findings::Finding> = fa.iter().filter(|f| !kb.contains(&key(f))).collect();
        let new: Vec<&crate::findings::Finding> = fb.iter().filter(|f| !ka.contains(&key(f))).collect();
        let pa: HashMap<String, u16> = crate::crawl::load_pages(self, a)?.into_iter().map(|p| (p.url, p.status)).collect();
        let pb: HashMap<String, u16> = crate::crawl::load_pages(self, b)?.into_iter().map(|p| (p.url, p.status)).collect();
        let added: Vec<&String> = pb.keys().filter(|u| !pa.contains_key(*u)).collect();
        let removed: Vec<&String> = pa.keys().filter(|u| !pb.contains_key(*u)).collect();
        let changed: Vec<Value> = pb.iter().filter_map(|(u, s)| pa.get(u).filter(|o| *o != s).map(|o| json!({"url": u, "before": o, "after": s}))).collect();
        let by_sev = |v: &[&crate::findings::Finding]| { let mut m = json!({"critical":0,"high":0,"medium":0,"low":0,"info":0}); for f in v { m[&f.severity] = json!(m[&f.severity].as_i64().unwrap_or(0) + 1); } m };
        Ok(json!({
            "before": {"id": a, "score": ca["score"], "pages": pa.len(), "findings": fa.len(), "finished_at": ca["finished_at"]},
            "after": {"id": b, "score": cb["score"], "pages": pb.len(), "findings": fb.len(), "finished_at": cb["finished_at"]},
            "score_change": match (ca["score"].as_i64(), cb["score"].as_i64()) { (Some(x), Some(y)) => json!(y - x), _ => Value::Null },
            "fixed": fixed, "fixed_by_severity": by_sev(&fixed), "new": new, "new_by_severity": by_sev(&new),
            "pages_added": added, "pages_removed": removed, "status_changed": changed,
        }))
    }
}
