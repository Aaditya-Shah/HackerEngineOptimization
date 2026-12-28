//! Local SEO: business locations, NAP (name, address, phone) consistency across the site, LocalBusiness
//! JSON-LD per location and a location-page audit. Everything is measured from the live pages; HEO does
//! not read Google Business Profile (that API needs Google's approval per business).
use crate::app::{bad, App};
use anyhow::Result;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

static PHONE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?:\+\d{1,3}[\s.-]?)?(?:\(\d{2,4}\)[\s.-]?)?\d{2,4}[\s.-]\d{2,4}(?:[\s.-]\d{2,4})?").unwrap());

const FIELDS: &[&str] = &["name", "business_type", "street", "city", "region", "postal_code", "country", "phone", "page_url", "price_range"];

pub fn digits(s: &str) -> String { s.chars().filter(|c| c.is_ascii_digit()).collect() }
/// Two phone numbers match when their last 9 digits match (ignores country code and trunk prefix).
pub fn same_phone(a: &str, b: &str) -> bool {
    let (a, b) = (digits(a), digits(b));
    if a.len() < 7 || b.len() < 7 { return false; }
    let n = a.len().min(b.len()).min(9);
    a[a.len() - n..] == b[b.len() - n..]
}
fn norm(s: &str) -> String { s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ") }
fn contains_norm(hay: &str, needle: &str) -> bool { let n = norm(needle); !n.is_empty() && norm(hay).contains(&n) }

fn is_local_type(t: &str) -> bool {
    const T: &[&str] = &["LocalBusiness", "Organization", "Store", "Restaurant", "Dentist", "Physician", "MedicalBusiness", "LegalService", "Attorney", "AutoRepair", "AutomotiveBusiness",
        "HomeAndConstructionBusiness", "Plumber", "Electrician", "HVACBusiness", "RealEstateAgent", "FinancialService", "AccountingService", "BeautySalon", "HairSalon", "HealthAndBeautyBusiness",
        "ExerciseGym", "SportsActivityLocation", "LodgingBusiness", "Hotel", "FoodEstablishment", "CafeOrCoffeeShop", "Bakery", "ProfessionalService", "ChildCare", "EducationalOrganization",
        "VeterinaryCare", "Pharmacy", "TravelAgency", "EmploymentAgency", "InsuranceAgency", "MovingCompany", "Locksmith", "RoofingContractor", "GeneralContractor", "HousePainter"];
    T.contains(&t)
}

/// Flatten JSON-LD (arrays and @graph) and keep the business-like nodes.
fn business_nodes(jsonld: &[Value]) -> Vec<Value> {
    fn walk(v: &Value, out: &mut Vec<Value>) {
        match v {
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => {
                if let Some(g) = o.get("@graph") { walk(g, out); }
                let types: Vec<String> = match o.get("@type") { Some(Value::String(s)) => vec![s.clone()], Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(), _ => vec![] };
                if types.iter().any(|t| is_local_type(t)) && (o.contains_key("address") || o.contains_key("telephone")) { out.push(v.clone()); }
            }
            _ => {}
        }
    }
    let mut out = vec![];
    jsonld.iter().for_each(|v| walk(v, &mut out));
    out
}

fn addr_text(a: &Value) -> String {
    match a {
        Value::String(s) => s.clone(),
        Value::Object(o) => ["streetAddress", "addressLocality", "addressRegion", "postalCode", "addressCountry"].iter().filter_map(|k| o.get(*k)).map(|v| v.as_str().map(String::from).unwrap_or_else(|| v["name"].as_str().unwrap_or("").to_string())).collect::<Vec<_>>().join(", "),
        Value::Array(a) => a.first().map(addr_text).unwrap_or_default(),
        _ => String::new(),
    }
}

struct PageScan { url: String, status: u16, text: String, tel_links: Vec<String>, text_phones: Vec<String>, businesses: Vec<Value>, has_map: bool, has_hours_text: bool }

impl App {
    fn loc_row(&self, r: Map<String, Value>) -> Value {
        let mut v = Value::Object(r);
        v["hours"] = serde_json::from_str(v["hours"].as_str().unwrap_or("[]")).unwrap_or(json!([]));
        v
    }

    pub fn list_locations(&self, site_id: i64) -> Result<Value> {
        let rows = self.db.rows("SELECT * FROM locations WHERE site_id=?1 ORDER BY id", [site_id])?;
        Ok(Value::Array(rows.into_iter().map(|r| self.loc_row(r)).collect()))
    }

    pub fn location(&self, id: i64) -> Result<Value> {
        let r = self.db.row("SELECT * FROM locations WHERE id=?1", [id])?.ok_or_else(|| crate::app::ApiError(404, "location not found".into()))?;
        Ok(self.loc_row(r))
    }

    fn check_hours(h: &Value) -> Result<Value> {
        let arr = match h { Value::Null => return Ok(json!([])), Value::Array(a) => a.clone(), _ => return Err(bad("hours must be a list like [{\"days\":\"Mo-Fr\",\"opens\":\"09:00\",\"closes\":\"17:00\"}]")) };
        let time = Regex::new(r"^\d{2}:\d{2}$").unwrap();
        for x in &arr {
            if x["days"].as_str().unwrap_or("").is_empty() || !time.is_match(x["opens"].as_str().unwrap_or("")) || !time.is_match(x["closes"].as_str().unwrap_or("")) {
                return Err(bad("each opening-hours row needs days (e.g. Mo-Fr), opens and closes as HH:MM"));
            }
        }
        Ok(Value::Array(arr))
    }

    pub fn add_location(&self, b: &Value) -> Result<Value> {
        let site_id = b["site_id"].as_i64().ok_or_else(|| bad("site_id is required"))?;
        self.site(site_id)?;
        let name = b["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| bad("name is required"))?;
        let s = |k: &str| b[k].as_str().unwrap_or("").trim().to_string();
        if let Some(u) = b["page_url"].as_str().filter(|s| !s.is_empty()) { url::Url::parse(u).map_err(|_| bad("page_url must be a full URL"))?; }
        let hours = Self::check_hours(&b["hours"])?;
        let id = self.db.insert("INSERT INTO locations (site_id, name, business_type, street, city, region, postal_code, country, phone, page_url, lat, lng, hours, price_range, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?15)",
            rusqlite::params![site_id, name, b["business_type"].as_str().filter(|s| !s.is_empty()).unwrap_or("LocalBusiness"), s("street"), s("city"), s("region"), s("postal_code"), s("country"), s("phone"), s("page_url"), b["lat"].as_f64(), b["lng"].as_f64(), hours.to_string(), s("price_range"), crate::now()])?;
        self.location(id)
    }

    pub fn update_location(&self, id: i64, b: &Value) -> Result<Value> {
        let cur = self.location(id)?;
        let mut m = cur.clone();
        for k in FIELDS { if let Some(v) = b[*k].as_str() { m[*k] = json!(v.trim()); } }
        for k in ["lat", "lng"] { if !b[k].is_null() { m[k] = b[k].clone(); } }
        if !b["hours"].is_null() { m["hours"] = Self::check_hours(&b["hours"])?; }
        if m["name"].as_str().unwrap_or("").is_empty() { return Err(bad("name can't be empty")); }
        self.db.exec("UPDATE locations SET name=?2, business_type=?3, street=?4, city=?5, region=?6, postal_code=?7, country=?8, phone=?9, page_url=?10, lat=?11, lng=?12, hours=?13, price_range=?14, updated_at=?15 WHERE id=?1",
            rusqlite::params![id, m["name"].as_str(), m["business_type"].as_str(), m["street"].as_str(), m["city"].as_str(), m["region"].as_str(), m["postal_code"].as_str(), m["country"].as_str(), m["phone"].as_str(), m["page_url"].as_str(), m["lat"].as_f64(), m["lng"].as_f64(), m["hours"].to_string(), m["price_range"].as_str(), crate::now()])?;
        self.location(id)
    }

    pub fn delete_location(&self, id: i64) -> Result<Value> {
        let n = self.db.exec("DELETE FROM locations WHERE id=?1", [id])?;
        Ok(json!({"deleted": n}))
    }

    /// LocalBusiness JSON-LD built only from the fields the user entered.
    pub fn location_schema(&self, id: i64) -> Result<Value> {
        let l = self.location(id)?;
        let site = self.site(l["site_id"].as_i64().unwrap_or(0))?;
        let mut o = json!({"@context": "https://schema.org", "@type": l["business_type"], "name": l["name"]});
        let url = l["page_url"].as_str().filter(|s| !s.is_empty()).unwrap_or(site["url"].as_str().unwrap_or(""));
        if !url.is_empty() { o["url"] = json!(url); o["@id"] = json!(format!("{}#business", url.trim_end_matches('#'))); }
        if !l["phone"].as_str().unwrap_or("").is_empty() { o["telephone"] = l["phone"].clone(); }
        let mut addr = json!({"@type": "PostalAddress"});
        for (k, s) in [("street", "streetAddress"), ("city", "addressLocality"), ("region", "addressRegion"), ("postal_code", "postalCode"), ("country", "addressCountry")] {
            if let Some(v) = l[k].as_str().filter(|v| !v.is_empty()) { addr[s] = json!(v); }
        }
        if addr.as_object().map(|a| a.len() > 1).unwrap_or(false) { o["address"] = addr; }
        if let (Some(lat), Some(lng)) = (l["lat"].as_f64(), l["lng"].as_f64()) { o["geo"] = json!({"@type": "GeoCoordinates", "latitude": lat, "longitude": lng}); }
        let hours: Vec<Value> = l["hours"].as_array().cloned().unwrap_or_default();
        if !hours.is_empty() {
            o["openingHoursSpecification"] = Value::Array(hours.iter().map(|h| json!({"@type": "OpeningHoursSpecification", "dayOfWeek": expand_days(h["days"].as_str().unwrap_or("")), "opens": h["opens"], "closes": h["closes"]})).collect());
        }
        if !l["price_range"].as_str().unwrap_or("").is_empty() { o["priceRange"] = l["price_range"].clone(); }
        let missing: Vec<&str> = [("phone", "telephone"), ("street", "street address"), ("city", "city"), ("postal_code", "postal code"), ("country", "country")].iter().filter(|(k, _)| l[*k].as_str().unwrap_or("").is_empty()).map(|(_, n)| *n).collect();
        let html = format!("<script type=\"application/ld+json\">\n{}\n</script>", serde_json::to_string_pretty(&o).unwrap_or_default());
        Ok(json!({"location_id": id, "jsonld": o, "html": html, "missing_recommended": missing, "note": "Paste into the location page's <head>. Every value comes from what you entered for this location."}))
    }

    async fn scan_page(&self, client: &reqwest::Client, u: &str) -> Option<PageScan> {
        let pu = url::Url::parse(u).ok()?;
        let f = crate::net::fetch(client, &pu, self.allow_private(), 4 * 1024 * 1024).await.ok()?;
        let html = String::from_utf8_lossy(&f.body).to_string();
        let pd = crate::html::parse(&html, &f.final_url);
        let doc = scraper::Html::parse_document(&html);
        let tel_sel = scraper::Selector::parse("a[href^='tel:']").unwrap();
        let tel_links: Vec<String> = doc.select(&tel_sel).filter_map(|a| a.value().attr("href")).map(|h| h.trim_start_matches("tel:").to_string()).collect();
        let text_phones: Vec<String> = PHONE_RE.find_iter(&pd.text).map(|m| m.as_str().trim().to_string()).filter(|p| { let d = digits(p).len(); (9..=15).contains(&d) }).collect::<BTreeSet<_>>().into_iter().collect();
        let low = html.to_lowercase();
        let has_map = ["google.com/maps", "maps.google.", "goo.gl/maps", "maps.app.goo.gl", "maps.apple.com", "openstreetmap.org", "bing.com/maps", "mapbox.com"].iter().any(|m| low.contains(m));
        let tl = pd.text.to_lowercase();
        let has_hours_text = ["opening hours", "hours:", "open monday", "mon-fri", "monday - friday", "monday to friday", "business hours", "we're open", "we are open"].iter().any(|k| tl.contains(k)) || Regex::new(r"\b\d{1,2}(:\d{2})?\s?(am|pm)\s?[-–]\s?\d{1,2}(:\d{2})?\s?(am|pm)\b").unwrap().is_match(&tl);
        Some(PageScan { url: f.final_url.to_string(), status: f.status, text: pd.text, tel_links, text_phones, businesses: business_nodes(&pd.jsonld), has_map, has_hours_text })
    }

    /// Location-page checks plus NAP consistency across the location pages, home page and up to 30 crawled pages.
    pub async fn local_audit(&self, site_id: i64, max_pages: usize) -> Result<Value> {
        let site = self.site(site_id)?;
        let locs: Vec<Value> = self.list_locations(site_id)?.as_array().cloned().unwrap_or_default();
        if locs.is_empty() { return Err(bad("add at least one location first (name, address, phone)")); }
        let client = crate::net::client(&self.ua(), 15);
        let mut urls: Vec<String> = vec![site["url"].as_str().unwrap_or("").to_string()];
        for l in &locs { if let Some(u) = l["page_url"].as_str().filter(|s| !s.is_empty()) { urls.push(u.to_string()); } }
        if let Some(cid) = self.db.opt_i64("SELECT id FROM crawls WHERE site_id=?1 AND status IN ('done','cancelled') ORDER BY id DESC LIMIT 1", [site_id])? {
            let mut crawled: Vec<String> = self.db.rows("SELECT url FROM pages WHERE crawl_id=?1 AND status=200 ORDER BY depth, id LIMIT 400", [cid])?.iter().filter_map(|r| r["url"].as_str().map(String::from)).collect();
            crawled.sort_by_key(|u| { let l = u.to_lowercase(); if ["contact", "location", "store", "office", "find-us", "visit", "about"].iter().any(|k| l.contains(k)) { 0 } else { 1 } });
            urls.extend(crawled);
        }
        let mut seen = BTreeSet::new();
        urls.retain(|u| !u.is_empty() && seen.insert(u.trim_end_matches('/').to_string()));
        urls.truncate(max_pages.clamp(1, 60) + locs.len() + 1);
        let mut scans: BTreeMap<String, PageScan> = BTreeMap::new();
        for chunk in urls.chunks(6) {
            let res = futures::future::join_all(chunk.iter().map(|u| self.scan_page(&client, u))).await;
            for (u, s) in chunk.iter().zip(res) { if let Some(s) = s { scans.insert(u.clone(), s); } }
        }

        // Per-location page checks.
        let mut per_loc = vec![];
        let (mut passed, mut total) = (0usize, 0usize);
        for l in &locs {
            let mut checks: Vec<Value> = vec![];
            let mut add = |id: &str, label: &str, ok: Option<bool>, detail: String| { if let Some(o) = ok { total += 1; if o { passed += 1; } } checks.push(json!({"id": id, "label": label, "ok": ok, "detail": detail})); };
            let page = l["page_url"].as_str().filter(|s| !s.is_empty());
            let Some(pu) = page else {
                add("page_set", "Location has its own page", Some(false), "No page URL entered. A page per location helps local rankings and gives the schema a home.".into());
                per_loc.push(json!({"location": l, "checks": checks})); continue;
            };
            let Some(s) = scans.get(pu) else { add("page_ok", "Location page loads", Some(false), format!("Could not fetch {pu}")); per_loc.push(json!({"location": l, "checks": checks})); continue; };
            add("page_ok", "Location page loads", Some(s.status == 200), format!("HTTP {}", s.status));
            add("name", "Business name on the page", Some(contains_norm(&s.text, l["name"].as_str().unwrap_or(""))), l["name"].as_str().unwrap_or("").to_string());
            let phone = l["phone"].as_str().unwrap_or("");
            if phone.is_empty() { add("phone", "Phone number on the page", None, "No phone entered for this location".into()); }
            else {
                let on_page = s.tel_links.iter().chain(s.text_phones.iter()).any(|p| same_phone(p, phone)) || digits(&s.text.replace(' ', "")).contains(&digits(phone)[digits(phone).len().saturating_sub(9)..]);
                add("phone", "Phone number on the page", Some(on_page), phone.to_string());
                add("tel_link", "Phone is a tap-to-call link", Some(s.tel_links.iter().any(|p| same_phone(p, phone))), if s.tel_links.is_empty() { "No tel: link found".into() } else { s.tel_links.join(", ") });
            }
            for (k, label) in [("street", "Street address on the page"), ("city", "City on the page"), ("postal_code", "Postal code on the page")] {
                let v = l[k].as_str().unwrap_or("");
                if v.is_empty() { add(k, label, None, "Not entered".into()); } else { add(k, label, Some(contains_norm(&s.text, v)), v.to_string()); }
            }
            let biz = s.businesses.iter().find(|b| { let t = b["telephone"].as_str().unwrap_or(""); (!phone.is_empty() && same_phone(t, phone)) || contains_norm(b["name"].as_str().unwrap_or(""), l["name"].as_str().unwrap_or("")) }).or(s.businesses.first());
            add("schema", "LocalBusiness structured data", Some(biz.is_some()), biz.map(|b| format!("@type {}", b["@type"])).unwrap_or_else(|| "None found. Use the generated JSON-LD for this location.".into()));
            if let Some(b) = biz {
                let t = b["telephone"].as_str().unwrap_or("");
                if !phone.is_empty() { add("schema_phone", "Schema phone matches", Some(!t.is_empty() && same_phone(t, phone)), if t.is_empty() { "Schema has no telephone".into() } else { format!("schema: {t}") }); }
                let at = addr_text(&b["address"]);
                let street = l["street"].as_str().unwrap_or("");
                if !street.is_empty() { add("schema_address", "Schema address matches", Some(contains_norm(&at, street)), if at.is_empty() { "Schema has no address".into() } else { format!("schema: {at}") }); }
                add("schema_hours", "Opening hours in schema", Some(!b["openingHoursSpecification"].is_null() || !b["openingHours"].is_null()), String::new());
            }
            add("map", "Map or directions link", Some(s.has_map), if s.has_map { "Found".into() } else { "No map embed or map link found".into() });
            add("hours", "Opening hours shown", Some(s.has_hours_text), if s.has_hours_text { "Found".into() } else { "No opening hours found in the page text".into() });
            per_loc.push(json!({"location": l, "page": s.url, "checks": checks}));
        }

        // NAP consistency: phones and business schema found anywhere that match no location.
        let mut unknown_phones: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut schema_conflicts = vec![];
        let mut phone_pages: BTreeMap<i64, usize> = BTreeMap::new();
        for (u, s) in &scans {
            for p in s.tel_links.iter().chain(s.text_phones.iter()) {
                match locs.iter().find(|l| same_phone(p, l["phone"].as_str().unwrap_or(""))) {
                    Some(l) => { *phone_pages.entry(l["id"].as_i64().unwrap_or(0)).or_default() += 1; }
                    None => { if s.tel_links.contains(p) || p.starts_with('+') || p.contains('(') { unknown_phones.entry(digits(p)).or_default().insert(u.clone()); } }
                }
            }
            for b in &s.businesses {
                let t = b["telephone"].as_str().unwrap_or("");
                if !t.is_empty() && !locs.iter().any(|l| same_phone(t, l["phone"].as_str().unwrap_or(""))) {
                    schema_conflicts.push(json!({"url": u, "name": b["name"], "telephone": t, "address": addr_text(&b["address"])}));
                }
            }
        }
        let unknown: Vec<Value> = unknown_phones.iter().map(|(p, pages)| json!({"phone_digits": p, "pages": pages.iter().take(10).collect::<Vec<_>>(), "page_count": pages.len()})).collect();
        let nap_ok = unknown.is_empty() && schema_conflicts.is_empty();
        total += 1; if nap_ok { passed += 1; }
        let score = if total == 0 { 0 } else { (passed * 100 / total) as i64 };
        Ok(json!({
            "site_id": site_id, "score": score, "checks_passed": passed, "checks_total": total, "pages_scanned": scans.len(),
            "locations": per_loc,
            "nap": {"consistent": nap_ok, "unknown_phones": unknown, "schema_conflicts": schema_conflicts,
                    "pages_showing_location_phone": locs.iter().map(|l| json!({"location_id": l["id"], "name": l["name"], "pages": phone_pages.get(&l["id"].as_i64().unwrap_or(0)).copied().unwrap_or(0)})).collect::<Vec<_>>()},
            "score_note": "Share of checks passed on the pages HEO fetched. A heuristic for finding gaps, not a ranking prediction.",
            "not_covered": "Google Business Profile, citations on directory sites and review counts are not read; Google's Business Profile API needs per-business approval.",
            "scanned_at": crate::now(),
        }))
    }
}

/// "Mo-Fr" / "Sa" / "Mo,We" to schema.org day names.
fn expand_days(s: &str) -> Vec<String> {
    const D: [(&str, &str); 7] = [("mo", "Monday"), ("tu", "Tuesday"), ("we", "Wednesday"), ("th", "Thursday"), ("fr", "Friday"), ("sa", "Saturday"), ("su", "Sunday")];
    let idx = |t: &str| D.iter().position(|(k, n)| t.to_lowercase().starts_with(k) || n.eq_ignore_ascii_case(t));
    let mut out = vec![];
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some((a, b)) = part.split_once('-') {
            if let (Some(i), Some(j)) = (idx(a.trim()), idx(b.trim())) { let mut k = i; loop { out.push(D[k].1.to_string()); if k == j { break; } k = (k + 1) % 7; } }
        } else if let Some(i) = idx(part) { out.push(D[i].1.to_string()); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phones_and_days() {
        assert!(same_phone("+1 (555) 010-2030", "555-010-2030"));
        assert!(!same_phone("555-010-2030", "555-010-2031"));
        assert_eq!(expand_days("Mo-Fr"), vec!["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"]);
        assert_eq!(expand_days("Sa,Su"), vec!["Saturday", "Sunday"]);
        let n = business_nodes(&[json!({"@graph":[{"@type":"Dentist","name":"X","telephone":"1"},{"@type":"WebPage"}]})]);
        assert_eq!(n.len(), 1);
    }
}
