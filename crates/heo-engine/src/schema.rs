//! Structured data: generate JSON-LD for common types and validate required/recommended properties.
use serde::Serialize;
use serde_json::{json, Map, Value};

#[derive(Serialize, Clone)]
pub struct TypeSpec { #[serde(rename = "type")] pub ty: &'static str, pub required: Vec<&'static str>, pub recommended: Vec<&'static str> }

pub fn types() -> Vec<TypeSpec> {
    vec![
        TypeSpec { ty: "Organization", required: vec!["name", "url"], recommended: vec!["logo", "sameAs", "description", "email", "telephone", "address"] },
        TypeSpec { ty: "LocalBusiness", required: vec!["name", "address"], recommended: vec!["url", "telephone", "openingHours", "geo", "priceRange", "image", "sameAs"] },
        TypeSpec { ty: "WebSite", required: vec!["name", "url"], recommended: vec!["description", "inLanguage", "publisher"] },
        TypeSpec { ty: "Article", required: vec!["headline"], recommended: vec!["author", "datePublished", "dateModified", "image", "publisher", "description"] },
        TypeSpec { ty: "BlogPosting", required: vec!["headline"], recommended: vec!["author", "datePublished", "dateModified", "image", "publisher"] },
        TypeSpec { ty: "Product", required: vec!["name"], recommended: vec!["image", "description", "brand", "sku", "offers", "aggregateRating", "review"] },
        TypeSpec { ty: "FAQPage", required: vec!["mainEntity"], recommended: vec![] },
        TypeSpec { ty: "HowTo", required: vec!["name", "step"], recommended: vec!["description", "totalTime", "supply", "tool", "image"] },
        TypeSpec { ty: "BreadcrumbList", required: vec!["itemListElement"], recommended: vec![] },
        TypeSpec { ty: "Person", required: vec!["name"], recommended: vec!["url", "jobTitle", "sameAs", "image", "worksFor"] },
        TypeSpec { ty: "Event", required: vec!["name", "startDate", "location"], recommended: vec!["endDate", "description", "image", "offers", "organizer"] },
        TypeSpec { ty: "SoftwareApplication", required: vec!["name"], recommended: vec!["operatingSystem", "applicationCategory", "offers", "aggregateRating"] },
    ]
}

/// Fields: plain strings; list-like fields accept newline/comma separated text or JSON arrays.
/// For FAQPage pass "questions" as [{"q":..,"a":..}]; for HowTo pass "steps" as [string] and for BreadcrumbList "items" as [{"name":..,"url":..}].
pub fn generate(ty: &str, fields: &Map<String, Value>) -> (Value, Vec<String>) {
    let mut o = Map::new();
    o.insert("@context".into(), json!("https://schema.org"));
    o.insert("@type".into(), json!(ty));
    let split = |v: &Value| -> Vec<String> {
        match v { Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
                  Value::String(s) => s.split(['\n', ',']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(), _ => vec![] }
    };
    for (k, v) in fields {
        if v.is_null() || v.as_str().map(|s| s.trim().is_empty()).unwrap_or(false) { continue; }
        match (ty, k.as_str()) {
            ("FAQPage", "questions") => {
                let items: Vec<Value> = v.as_array().cloned().unwrap_or_default().iter().map(|q| json!({"@type":"Question","name": q["q"], "acceptedAnswer": {"@type":"Answer","text": q["a"]}})).collect();
                o.insert("mainEntity".into(), Value::Array(items));
            }
            ("HowTo", "steps") => { o.insert("step".into(), Value::Array(split(v).into_iter().map(|s| json!({"@type":"HowToStep","text": s})).collect())); }
            ("BreadcrumbList", "items") => {
                let items: Vec<Value> = v.as_array().cloned().unwrap_or_default().iter().enumerate().map(|(i, it)| json!({"@type":"ListItem","position": i + 1, "name": it["name"], "item": it["url"]})).collect();
                o.insert("itemListElement".into(), Value::Array(items));
            }
            (_, "sameAs") => { o.insert("sameAs".into(), json!(split(v))); }
            (_, "author") if ty.contains("Article") || ty == "BlogPosting" => { o.insert("author".into(), json!({"@type":"Person","name": v})); }
            (_, "publisher") => { o.insert("publisher".into(), json!({"@type":"Organization","name": v})); }
            (_, "brand") => { o.insert("brand".into(), json!({"@type":"Brand","name": v})); }
            (_, "address") if v.is_string() => { o.insert("address".into(), json!({"@type":"PostalAddress","streetAddress": v})); }
            (_, "price") => {
                let cur = fields.get("priceCurrency").cloned().unwrap_or(json!("USD"));
                o.insert("offers".into(), json!({"@type":"Offer","price": v, "priceCurrency": cur, "availability":"https://schema.org/InStock"}));
            }
            (_, "priceCurrency") => {}
            _ => { o.insert(k.clone(), v.clone()); }
        }
    }
    let out = Value::Object(o);
    let (errs, warns) = check(&out);
    let mut all = errs; all.extend(warns);
    (out, all)
}

pub fn check(item: &Value) -> (Vec<String>, Vec<String>) {
    let ty = match &item["@type"] { Value::String(s) => s.clone(), Value::Array(a) => a.first().and_then(|x| x.as_str()).unwrap_or("").to_string(), _ => String::new() };
    let mut errors = Vec::new(); let mut warnings = Vec::new();
    if ty.is_empty() { errors.push("Missing @type".into()); return (errors, warnings); }
    let Some(spec) = types().into_iter().find(|t| t.ty == ty) else { return (errors, warnings) };
    for r in &spec.required { if item.get(*r).map(|v| v.is_null() || v.as_str() == Some("")).unwrap_or(true) { errors.push(format!("{ty}: missing required property \"{r}\"")); } }
    for r in &spec.recommended { if item.get(*r).is_none() { warnings.push(format!("{ty}: recommended property \"{r}\" not set")); } }
    if ty == "FAQPage" {
        if let Some(a) = item["mainEntity"].as_array() {
            for (i, q) in a.iter().enumerate() {
                if q["name"].as_str().unwrap_or("").is_empty() { errors.push(format!("FAQPage question {} has no name", i + 1)); }
                if q["acceptedAnswer"]["text"].as_str().unwrap_or("").is_empty() { errors.push(format!("FAQPage question {} has no acceptedAnswer.text", i + 1)); }
            }
        }
    }
    (errors, warnings)
}

pub fn script_tag(v: &Value) -> String {
    format!("<script type=\"application/ld+json\">\n{}\n</script>", serde_json::to_string_pretty(v).unwrap_or_default().replace("</", "<\\/"))
}
