//! Excel export of a crawl (Summary, Findings, Pages sheets).
use crate::{crawl::PageRecord, findings::Finding};
use anyhow::Result;
use rust_xlsxwriter::{Color, Format, FormatBorder, Workbook};
use serde_json::{Map, Value};

pub fn crawl_xlsx(site: &Map<String, Value>, crawl: &Value, pages: &[PageRecord], f: &[Finding]) -> Result<Vec<u8>> {
    let mut wb = Workbook::new();
    let head = Format::new().set_bold().set_background_color(Color::RGB(0x5B5BF7)).set_font_color(Color::White).set_border_bottom(FormatBorder::Thin);
    let bold = Format::new().set_bold();
    let s = wb.add_worksheet().set_name("Summary")?;
    s.write_with_format(0, 0, "HEO audit", &bold)?;
    let rows: Vec<(&str, String)> = vec![
        ("Site", site["url"].as_str().unwrap_or("").into()), ("Crawl", crawl["id"].to_string()), ("Started", crawl["started_at"].as_str().unwrap_or("").into()),
        ("Pages", pages.len().to_string()), ("HEO health score (not a Google metric)", crawl["score"].to_string()), ("Findings", f.len().to_string()),
    ];
    for (i, (k, v)) in rows.iter().enumerate() { s.write(i as u32 + 2, 0, *k)?; s.write(i as u32 + 2, 1, v.as_str())?; }
    for (i, sev) in ["critical", "high", "medium", "low", "info"].iter().enumerate() {
        s.write(i as u32 + 10, 0, *sev)?; s.write(i as u32 + 10, 1, f.iter().filter(|x| x.severity == *sev).count() as f64)?;
    }
    s.set_column_width(0, 40)?; s.set_column_width(1, 60)?;
    let w = wb.add_worksheet().set_name("Findings")?;
    let cols = ["Severity", "Category", "Code", "Title", "URL", "Evidence", "Fix", "Example", "Impact", "Verify"];
    for (c, t) in cols.iter().enumerate() { w.write_with_format(0, c as u16, *t, &head)?; }
    for (r, x) in f.iter().enumerate() {
        let r = r as u32 + 1;
        for (c, v) in [&x.severity, &x.category, &x.code, &x.title, &x.url, &x.evidence, &x.fix, &x.example, &x.impact, &x.verify].iter().enumerate() { w.write(r, c as u16, v.as_str())?; }
    }
    w.autofilter(0, 0, f.len() as u32, cols.len() as u16 - 1)?; w.set_freeze_panes(1, 0)?;
    for (c, wd) in [10, 12, 22, 34, 60, 50, 60, 40, 30, 40].iter().enumerate() { w.set_column_width(c as u16, *wd)?; }
    let p = wb.add_worksheet().set_name("Pages")?;
    let pc = ["URL", "Status", "Depth", "Indexable", "Title", "Meta description", "H1", "Words", "Inlinks", "Internal links", "External links", "Images", "Images without alt", "Canonical", "Load ms", "Bytes", "Schema types", "In sitemap"];
    for (c, t) in pc.iter().enumerate() { p.write_with_format(0, c as u16, *t, &head)?; }
    for (r, x) in pages.iter().enumerate() {
        let r = r as u32 + 1;
        p.write(r, 0, x.url.as_str())?; p.write(r, 1, x.status as f64)?; p.write(r, 2, x.depth as f64)?; p.write(r, 3, x.indexable)?;
        p.write(r, 4, x.title.as_deref().unwrap_or(""))?; p.write(r, 5, x.meta_description.as_deref().unwrap_or(""))?; p.write(r, 6, x.h1.join(" | "))?;
        p.write(r, 7, x.word_count as f64)?; p.write(r, 8, x.inlinks as f64)?; p.write(r, 9, x.outlinks_internal as f64)?; p.write(r, 10, x.outlinks_external as f64)?;
        p.write(r, 11, x.images as f64)?; p.write(r, 12, x.images_missing_alt as f64)?; p.write(r, 13, x.canonical.as_deref().unwrap_or(""))?;
        p.write(r, 14, x.load_ms as f64)?; p.write(r, 15, x.bytes as f64)?; p.write(r, 16, x.schema_types.join(", "))?; p.write(r, 17, x.in_sitemap)?;
    }
    p.autofilter(0, 0, pages.len() as u32, pc.len() as u16 - 1)?; p.set_freeze_panes(1, 1)?; p.set_column_width(0, 60)?; p.set_column_width(4, 40)?; p.set_column_width(5, 50)?;
    Ok(wb.save_to_buffer()?)
}
