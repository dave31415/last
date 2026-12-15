// Citations and Sources lines, in each work's citation style. Ported from the original's
// `st/cite.py`:
//
//   classic        the six systematics: 'Hodge, ST III Pt III ch. XVII § 2, p. 118'
//   confessional   'WCF 11.1', 'WSC Q. 33', 'HC Q. 1 (LD 1)'
//   sermon         'Spurgeon, MTP 17, No. 979 II, pdf p. 7'
//   divisions      every division, numbered ones by number, the rest by title
//
// Whatever the style, a commentary's section on a Bible passage is cited by the passage:
// 'Calvin on Romans 8:28'.

use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;

use crate::catalog::Catalog;
use crate::index::{self, Node, WorkRow};

pub fn surname(author: &str) -> String {
    author.split(" and ").next().unwrap_or("").split(',').next().unwrap_or("").split_whitespace().last().unwrap_or("").to_string()
}

/// The name a work is cited by: the catalog's, else the author's surname.
pub fn name(catalog: &Catalog, w: &WorkRow) -> String {
    let given = catalog.works.get(&w.id).map(|e| e.cite_name.clone()).unwrap_or_default();
    if !given.is_empty() {
        return given;
    }
    let s = surname(&w.author);
    if s.is_empty() { w.id.clone() } else { s }
}

pub fn cite(db: &Connection, catalog: &Catalog, node_id: &str, page: Option<&str>) -> String {
    let anc = index::ancestors(db, node_id);
    let Some(last) = anc.last() else { return node_id.to_string() };
    let Some(w) = index::work(db, &anc[0].work) else { return node_id.to_string() };
    let style = catalog.style(&w.id, &w.category);
    if style == "confessional" {
        return confessional(&w, &anc);
    }
    if style == "sermon" {
        return sermon(&w, &anc, page);
    }
    let pg = page.filter(|p| !p.is_empty()).unwrap_or(&last.page_start);
    let paged = !catalog.unpaged(&w.id) && !pg.is_empty();
    if let Some(passage) = passage(db, &w, &anc, node_id) {
        let pgs = if paged { format!(", p. {pg}") } else { String::new() };
        return format!("{} on {passage}{pgs}", name(catalog, &w));
    }
    let parts = if style == "classic" { classic_parts(&anc) } else { division_parts(&anc) };
    let pgs = if paged { format!(", {}p. {pg}", if catalog.pdf_paged(&w.id) { "pdf " } else { "" }) } else { String::new() };
    let abbr = catalog.works.get(&w.id).filter(|e| e.cite_style == "classic").map(|e| e.cite_abbr.clone()).filter(|a| !a.is_empty()).unwrap_or_else(|| w.short.clone());
    format!("{}, {abbr} {}{pgs}", name(catalog, &w), parts.join(" ")).replace("  ", " ").replace(" ,", ",")
}

/// One readable line for a Sources list: author, book, the path of headings, pages.
pub fn source_line(db: &Connection, catalog: &Catalog, node_id: &str) -> Option<String> {
    let anc = index::ancestors(db, node_id);
    let n = anc.last()?;
    let w = index::work(db, &anc[0].work)?;
    let path = anc.iter().map(|r| r.heading.as_str()).collect::<Vec<_>>().join(" › ");
    let style = catalog.style(&w.id, &w.category);
    if style == "confessional" {
        return Some(format!("*{}* — {path} ({})", w.title, cite(db, catalog, node_id, None)));
    }
    if style == "sermon" {
        return Some(sermon_source(&w, &anc));
    }
    let mut pages = String::new();
    if !catalog.unpaged(&w.id) && !n.page_start.is_empty() {
        let pdf = if catalog.pdf_paged(&w.id) { "pdf " } else { "" };
        pages = page_range(pdf, &n.page_start, &n.page_end);
    }
    Some(format!("{}, *{}* — {path}{pages}", w.author, w.title))
}

fn page_range(pdf: &str, a: &str, b: &str) -> String {
    if !b.is_empty() && b != a { format!(" ({pdf}pp. {a}–{b})") } else { format!(" ({pdf}p. {a})") }
}

/// The Bible passage a commentary section is on, if the node is one.
fn passage(db: &Connection, w: &WorkRow, anc: &[Node], node_id: &str) -> Option<String> {
    if let Some(r) = anc.iter().rev().find(|r| r.level == "Passage") {
        return Some(r.title.clone());
    }
    if w.category != "commentaries" {
        return None;
    }
    // A section headed by its passage without the importer's mark: 'Daniel 9:24'.
    index::one(db, "SELECT span FROM passages WHERE node_id=? AND kind='commentary'", [node_id], |r| index::text(r, "span")).filter(|span| span.contains(':'))
}

fn classic_parts(anc: &[Node]) -> Vec<String> {
    let mut parts = Vec::new();
    for r in anc {
        let (num, lvl) = (r.number.as_str(), r.level.as_str());
        if lvl == "Volume" {
            parts.push(num.replace("Volume ", ""));
        } else if matches!(lvl, "Chapter" | "Part" | "Section") && !num.is_empty() {
            parts.push(num.replace("Chapter ", "ch. ").replace("Section ", "sec. ").replace("Part ", "Pt "));
        } else if lvl == "Part" {
            parts.push(format!("\"{}\"", r.title));
        } else if lvl == "§" {
            parts.push(num.to_string());
        } else if !num.is_empty() {
            parts.push(num.trim_end_matches('.').to_string());
        } else if matches!(lvl, "Division" | "Study aids" | "Glossary" | "Appendix") {
            parts.push(format!("\"{}\"", r.title));
        }
    }
    parts
}

fn division_parts(anc: &[Node]) -> Vec<String> {
    let mut parts = Vec::new();
    for r in anc {
        let num = r.number.replace("Chapter ", "ch. ").replace("Section ", "sec. ").replace("Part ", "Pt ").replace("Book ", "Bk ").replace("Lecture ", "Lect. ");
        if !num.is_empty() {
            parts.push(num);
        } else if !r.title.is_empty() && r.level != "Letter" {
            parts.push(format!("\"{}\"", r.title));
        }
    }
    parts
}

fn confessional(w: &WorkRow, anc: &[Node]) -> String {
    let n = &anc[anc.len() - 1];
    let mut label = n.number.replace("Chapter ", "ch. ").replace("Article ", "Art. ");
    if label.is_empty() {
        label = if w.short.is_empty() { n.title.clone() } else { format!("\"{}\"", n.title) };
    }
    if n.level != "Lord’s Day" {
        if let Some(ld) = anc.iter().find(|r| r.level == "Lord’s Day") {
            label.push_str(&format!(" ({})", ld.number.replace("Lord’s Day", "LD")));
        }
    }
    format!("{} {label}", w.short).trim().to_string()
}

fn volume_number(vol: Option<&Node>) -> u32 {
    vol.and_then(|v| v.number.split_whitespace().last()).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn level<'a>(anc: &'a [Node], level: &str) -> Option<&'a Node> {
    anc.iter().find(|r| r.level == level)
}

/// Volumes 1 to 6 are the New Park Street Pulpit, the rest the Metropolitan Tabernacle Pulpit.
fn sermon(w: &WorkRow, anc: &[Node], page: Option<&str>) -> String {
    let (vol, serm, div) = (level(anc, "Volume"), level(anc, "Sermon"), level(anc, "Division"));
    let vno = volume_number(vol);
    let mut out = if vol.is_some() { format!("{}, {} {vno}", surname(&w.author), if vno > 0 && vno <= 6 { "NPSP" } else { "MTP" }) } else { w.title.clone() };
    if let Some(s) = serm {
        out.push_str(&format!(", {}", s.number));
        if let Some(d) = div {
            out.push_str(&format!(" {}", d.number));
        }
    }
    let pg = page.filter(|p| !p.is_empty()).unwrap_or(&anc[anc.len() - 1].page_start);
    if !pg.is_empty() {
        out.push_str(&format!(", pdf p. {pg}"));
    }
    out
}

const SMALL: [&str; 21] = ["of", "the", "and", "in", "to", "a", "an", "or", "for", "on", "with", "by", "as", "at", "from", "into", "unto", "upon", "nor", "but", "is"];

/// '“BREAD ENOUGH AND TO SPARE”' -> '“Bread Enough and to Spare”'. Mixed case is left alone.
fn tidy_title(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.trim().trim_end_matches('.');
    if s.chars().any(|c| c.is_lowercase()) || !s.chars().any(|c| c.is_uppercase()) {
        return s.to_string();
    }
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z][A-Za-z’']*").unwrap());
    let mut first = true;
    WORD.replace_all(&s.to_lowercase(), |c: &regex::Captures| {
        let w = &c[0];
        let out = if !first && SMALL[..20].contains(&w) { w.to_string() } else { w[..1].to_uppercase() + &w[1..] };
        first = false;
        out
    }).into_owned()
}

/// A run of capitals of at least four letters, as old books set a heading inside a sentence:
/// 'Our third point is, THE REASON FOR…'.
fn caps_in(src: &str) -> Option<String> {
    static RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Z][A-Z’'\-]+(?:[\s,;—]+[A-Z][A-Z’'\-]*)*[?!]?").unwrap());
    for m in RUN.find_iter(src) {
        let mut run = m.as_str();
        // A capital that begins an ordinary word ("THE REASON Why") is not part of the run.
        if src[m.end()..].chars().next().is_some_and(|c| c.is_lowercase()) {
            run = match run.rfind(|c: char| c.is_whitespace()) {
                Some(at) => &run[..at],
                None => continue,
            };
        }
        if run.chars().filter(|c| !c.is_whitespace()).count() >= 4 {
            return Some(run.to_string());
        }
    }
    None
}

/// 'C. H. Spurgeon, *Metropolitan Tabernacle Pulpit* 17, No. 991, “The Fourfold Treasure”
/// (1 Corinthians 1:30-31), I: Our Spiritual Existence (pdf pp. 1–3)'.
fn sermon_source(w: &WorkRow, anc: &[Node]) -> String {
    let (vol, serm, div) = (level(anc, "Volume"), level(anc, "Sermon"), level(anc, "Division"));
    let vno = volume_number(vol);
    let book = if vno > 0 && vno <= 6 { "New Park Street Pulpit" } else { "Metropolitan Tabernacle Pulpit" };
    let mut out = if vol.is_some() { format!("{}, *{book}* {vno}", w.author) } else { format!("{}, *{}*", w.author, w.title) };
    if let Some(s) = serm {
        static TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)\s*(\([^()]*\d[^()]*\))?$").unwrap());
        let (title, on) = match TITLE.captures(&s.title) {
            Some(c) => (c[1].to_string(), c.get(2).map(|m| m.as_str().to_string())),
            None => (s.title.clone(), None),
        };
        out.push_str(&format!(", {}, “{}”", s.number, title.trim_matches(['“', '”'])));
        if let Some(on) = on {
            out.push_str(&format!(" {on}"));
        }
    }
    if let Some(d) = div {
        static NUMERAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*[IVXL]+\.\s*").unwrap());
        let opening: String = index::strip_markers(&d.text).chars().take(600).collect();
        let opening = NUMERAL.replace(&opening, "");
        let clean = |caps: String| tidy_title(caps.trim_matches([' ', ',', ';', '—']));
        let label = if let Some(caps) = caps_in(&d.title) {
            clean(caps)
        } else if !d.title.is_empty() && !d.title.ends_with('…') {
            d.title.clone()
        } else {
            caps_in(&opening).map(clean).unwrap_or_else(|| d.title.clone())
        };
        out.push_str(&format!(", {}: {label}", d.number));
    }
    let n = &anc[anc.len() - 1];
    if !n.page_start.is_empty() {
        out.push_str(&page_range("pdf ", &n.page_start, &n.page_end));
    }
    out
}
