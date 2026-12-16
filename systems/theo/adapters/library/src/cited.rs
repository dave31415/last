// Where the library cites a passage: the proof texts under each paragraph of the confessions,
// and the references in the prose of the other works. Ported from the original's
// `st/index/citations.py` (reading) and `st/index/query.py` (`cited_listing`).

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;
use shared::{CitedPlace, CitedWork, ProofFound, Reference, StandardCiting};

use crate::bible::{self, Ref};
use crate::catalog::Catalog;
use crate::cite;
use crate::index::{self, number, text};

/// How many characters either side of a reference are shown.
const SNIPPET_CHARS: usize = 110;

struct Row {
    node: String,
    work: String,
    proof: bool,
    book: u32,
    start: u32,
    stop: u32,
    marker: Option<String>,
    clause: Option<String>,
    pos: usize,
    seq: i64,
    author: String,
    title: String,
    year: Option<i64>,
    category: String,
}

/// The words around a place in a passage's text, within its paragraph, in plain text. The place
/// is counted in characters.
pub fn snippet(text: &str, pos: usize) -> String {
    static PAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<!-- p\.\S+? -->").unwrap());
    static MARKER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\^[^\]\s]+\]").unwrap());
    let chars: Vec<char> = text.chars().collect();
    let pos = pos.min(chars.len());
    let breaks = |at: usize| chars.get(at) == Some(&'\n') && chars.get(at + 1) == Some(&'\n');
    let start = (0..pos.saturating_sub(1)).rev().find(|&i| breaks(i)).unwrap_or(0);
    let end = (pos..chars.len()).find(|&i| breaks(i)).unwrap_or(chars.len());
    let (a, b) = (start.max(pos.saturating_sub(SNIPPET_CHARS)), end.min(pos + SNIPPET_CHARS));
    let mut words: String = chars[a..b.max(a)].iter().collect();
    if a > start {
        words = format!("…{}", words.split_once(' ').map(|(_, rest)| rest).unwrap_or(&words));
    }
    if b < end {
        words = format!("{}…", words.rsplit_once(' ').map(|(before, _)| before).unwrap_or(&words));
    }
    let words = PAGE.replace_all(&words, "").to_string();
    // A footnote's marker goes; the label that begins a footnote's own line ("[^a]:") stays.
    let mut plain = String::new();
    let mut from = 0;
    for m in MARKER.find_iter(&words) {
        if !words[m.end()..].starts_with(':') {
            plain.push_str(&words[from..m.start()]);
            from = m.end();
        }
    }
    plain.push_str(&words[from..]);
    plain.replace('*', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The works that cite any verse of a passage (a whole chapter: any verse in it), in the order
/// of the shelves, the most citing first within a shelf. In each, its first `per_work` places:
/// those that cite the passage most often, then those that cite fewest other verses (more
/// nearly about it), with the proof text's clause or the words around the reference.
pub fn cited_by(db: &Connection, catalog: &Catalog, reference: &Reference, proofs: bool, prose: bool, per_work: u32) -> Vec<CitedWork> {
    let Some(book) = bible::from_display(&reference.book) else { return Vec::new() };
    let Some(ord) = bible::ord(book) else { return Vec::new() };
    let lo = reference.from.0 * 1000 + reference.from.1;
    let hi = reference.to.0 * 1000 + if reference.to.1 == 0 { 999 } else { reference.to.1 };
    let kinds = match (proofs, prose) {
        (true, true) => "'proof','text'",
        (true, false) => "'proof'",
        (false, true) => "'text'",
        (false, false) => return Vec::new(),
    };
    let sql = format!("SELECT c.*, n.seq, w.author, w.title, w.year, w.category FROM citations c JOIN nodes n ON n.id = c.node_id JOIN works w ON w.id = c.work_id WHERE c.book_ord=?1 AND c.start<=?2 AND c.stop>=?3 AND c.kind IN ({kinds}) ORDER BY c.work_id, n.seq, c.pos");
    let rows = index::all(db, &sql, [ord, hi, lo], |r| {
        Ok(Row {
            node: text(r, "node_id")?, work: text(r, "work_id")?, proof: text(r, "kind")? == "proof", book: number(r, "book_ord")? as u32, start: number(r, "start")? as u32, stop: number(r, "stop")? as u32,
            marker: r.get("marker")?, clause: r.get("clause")?, pos: number(r, "pos")?.max(0) as usize, seq: number(r, "seq")?, author: text(r, "author")?, title: text(r, "title")?, year: r.get("year")?, category: text(r, "category")?,
        })
    });
    // Each place once, as it first cites the passage, and how many times it does.
    let mut times: BTreeMap<String, u32> = BTreeMap::new();
    let mut works: Vec<(String, Vec<Row>)> = Vec::new();
    for r in rows {
        let n = times.entry(r.node.clone()).or_insert(0);
        *n += 1;
        if *n == 1 {
            match works.last_mut().filter(|(work, _)| *work == r.work) {
                Some((_, places)) => places.push(r),
                None => works.push((r.work.clone(), vec![r])),
            }
        }
    }
    // How many verses each place cites in all: one that cites forty is citing in passing.
    let total = |node: &str| index::one(db, "SELECT count(*) AS n FROM citations WHERE node_id=?", [node], |r| number(r, "n")).unwrap_or(0);
    works.sort_by_key(|(_, places)| (catalog.rank(&places[0].category), std::cmp::Reverse(places.len()), places[0].year.unwrap_or(0)));
    works.into_iter().map(|(work, places)| {
        let (author, title, year, shelf) = (places[0].author.clone(), places[0].title.clone(), places[0].year.map(|y| y as i32), places[0].category.clone());
        let mut ranked: Vec<(i64, Row)> = places.into_iter().map(|r| (total(&r.node), r)).collect();
        ranked.sort_by_key(|(total, r)| (std::cmp::Reverse(times[&r.node]), *total, r.seq));
        let more = ranked.len().saturating_sub(per_work as usize) as u32;
        let shown = ranked.into_iter().take(per_work as usize).map(|(total, r)| {
            let words = if r.proof { r.clause.clone().unwrap_or_default() } else { snippet(&index::node(db, &r.node).map(|n| n.text).unwrap_or_default(), r.pos) };
            let span = Ref { book, ch1: r.start / 1000, v1: Some(r.start % 1000), ch2: r.stop / 1000, v2: Some(r.stop % 1000) }.to_string();
            let _ = r.book;
            CitedPlace { citation: cite::cite(db, catalog, &r.node, None), times: times[&r.node], cites: total.max(0) as u32, place: r.node, proof: r.proof, marker: r.marker, span, words }
        }).collect();
        CitedWork { marks: catalog.marks(&work), work, author, title, year, shelf, places: shown, more }
    }).collect()
}

/// The order the standards that cite a passage are listed in: the Westminster Standards, the
/// Three Forms of Unity, the Baptist and the Congregational confessions, then the rest.
const GROUPS: [(&str, &[&str]); 4] = [("Westminster Standards", &["wcf", "wlc", "wsc"]), ("Three Forms of Unity", &["belgic", "hc", "dort"]), ("Baptist", &["lbcf"]), ("Congregational", &["savoy"])];
const OTHER_STANDARDS: &str = "Other confessions";

/// The sections of the standards that give a verse of any of some passages as a proof text,
/// one entry a section. A text that stands in for another work (the 1647 Confession for the
/// modern edition) is listed where that work would be, under its group.
pub fn standards_citing(db: &Connection, catalog: &Catalog, references: &[Reference]) -> Vec<StandardCiting> {
    let sql = "SELECT c.node_id, c.work_id, c.book_ord, c.start, c.stop, c.marker, c.clause, n.seq, w.year FROM citations c JOIN nodes n ON n.id = c.node_id JOIN works w ON w.id = c.work_id \
               WHERE c.book_ord=?1 AND c.start<=?2 AND c.stop>=?3 AND c.kind = 'proof' ORDER BY c.work_id, n.seq, c.pos";
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<((usize, usize, i64, String, i64), StandardCiting)> = Vec::new();
    for reference in references {
        let Some((ord, lo, hi)) = crate::scripture::span(reference) else { continue };
        for (place, work, book, start, stop, marker, clause, seq, year) in index::all(db, sql, [ord, hi, lo], |r| Ok((text(r, "node_id")?, text(r, "work_id")?, number(r, "book_ord")? as u32, number(r, "start")? as u32, number(r, "stop")? as u32, r.get::<_, Option<String>>("marker")?, r.get::<_, Option<String>>("clause")?, number(r, "seq")?, number(r, "year")?))) {
            if seen.contains(&place) {
                continue;
            }
            seen.push(place.clone());
            let instead = catalog.works.get(&work).map(|e| e.alternative_to.clone()).filter(|a| !a.is_empty());
            let stands_as = instead.as_deref().unwrap_or(&work);
            let group = GROUPS.iter().enumerate().find_map(|(g, (name, works))| works.iter().position(|w| *w == stands_as).map(|i| (g, i, *name)));
            let (g, i, name) = group.unwrap_or((GROUPS.len(), 0, OTHER_STANDARDS));
            let Some(book) = bible::book_at(book) else { continue };
            let span = Ref { book, ch1: start / 1000, v1: Some(start % 1000), ch2: stop / 1000, v2: Some(stop % 1000) }.to_string();
            out.push(((g, i, year, work.clone(), seq), StandardCiting { citation: cite::cite(db, catalog, &place, None), marks: catalog.marks(&work), group: name.to_string(), place, work, marker, clause, span }));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out.into_iter().map(|(_, entry)| entry).collect()
}

/// The proof texts of a division of the standards and of the divisions under it (a chapter's
/// sections), footnote by footnote in the order they come; with the work. None when there is
/// neither such a division nor such a work.
pub fn proofs_under(db: &Connection, place: &str) -> Option<(String, Vec<ProofFound>)> {
    let work = match index::node(db, place) {
        Some(n) => n.work,
        None => index::work(db, place)?.id,
    };
    let sql = "SELECT c.node_id, c.marker, c.clause, c.book_ord, c.start, c.stop FROM citations c JOIN nodes n ON n.id = c.node_id \
               WHERE c.kind = 'proof' AND (c.node_id = ?1 OR (c.node_id > ?2 AND c.node_id < ?3)) ORDER BY n.seq, c.pos";
    let mut out: Vec<ProofFound> = Vec::new();
    for (node, marker, clause, book, start, stop) in index::all(db, sql, [place.to_string(), format!("{place}."), format!("{place}/")], |r| Ok((text(r, "node_id")?, r.get::<_, Option<String>>("marker")?, r.get::<_, Option<String>>("clause")?, number(r, "book_ord")? as u32, number(r, "start")? as u32, number(r, "stop")? as u32))) {
        let Some(book) = bible::book_at(book) else { continue };
        let cited = crate::scripture::reference(&Ref { book, ch1: start / 1000, v1: Some(start % 1000), ch2: stop / 1000, v2: Some(stop % 1000) });
        match out.iter_mut().find(|f| f.place == node && f.marker == marker) {
            Some(footnote) => footnote.texts.push(cited),
            None => out.push(ProofFound { place: node, marker, clause, texts: vec![cited] }),
        }
    }
    Some((work, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_around_a_reference_stay_within_its_paragraph() {
        let text = "An earlier paragraph.\n\nAs the apostle says (Rom. 8:28), all things work[^3] together *for good*. <!-- p.12 -->\n\nA later paragraph.";
        let pos = text.chars().position(|c| c == 'R').unwrap();
        assert_eq!(snippet(text, pos), "As the apostle says (Rom. 8:28), all things work together for good.");
        let long = format!("{} Rom. 8:28 {}", "before ".repeat(40), "after ".repeat(40));
        let found = snippet(&long, long.find("Rom").unwrap());
        assert!(found.starts_with("…before") && found.ends_with("after…") && found.contains("Rom. 8:28"), "{found}");
    }
}
