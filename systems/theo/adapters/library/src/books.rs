// The books as the AI agent's tool reads them: the works, a work's outline, a passage in parts,
// a glossary term; and how plain words are put to the index. What the pages read is in
// `listing`, `page` and `finding`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;
use shared::{LibraryLine, Marks, PassageText, Work};

use crate::catalog::Catalog;
use crate::index::{self, Node};
use crate::{bible, cite};

/// A long passage is shown in parts of about this many words, broken between paragraphs.
pub const PART_WORDS: usize = 1500;

fn plain() -> Marks {
    Marks::default()
}

fn thousands(n: i64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// What a commentary covers, in a few words.
fn covers(books: &BTreeSet<u32>) -> String {
    let name = |o: &u32| bible::book_at(*o).map(bible::display).unwrap_or_default();
    let (Some(first), Some(last)) = (books.first(), books.last()) else { return String::new() };
    match books.len() {
        66 => "the whole Bible".to_string(),
        39 if *last == 39 => "the Old Testament".to_string(),
        27 if *first == 40 => "the New Testament".to_string(),
        1..=3 => books.iter().map(name).collect::<Vec<_>>().join(", "),
        n if (*last - *first + 1) as usize == n => format!("{} to {}", name(first), name(last)),
        n => format!("{n} books of the Bible"),
    }
}

pub fn works(db: &Connection, catalog: &Catalog) -> Vec<Work> {
    let mut covered: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for (work, book) in index::all(db, "SELECT DISTINCT work_id, book_ord FROM passages WHERE kind='commentary'", [], |r| Ok((index::text(r, "work_id")?, index::number(r, "book_ord")? as u32))) {
        covered.entry(work).or_default().insert(book);
    }
    let sermons: BTreeMap<String, i64> = index::all(db, "SELECT work_id, COUNT(*) AS n FROM nodes WHERE level='Sermon' GROUP BY work_id", [], |r| Ok((index::text(r, "work_id")?, index::number(r, "n")?))).into_iter().collect();
    let mut rows = index::works(db);
    rows.sort_by_key(|w| catalog.rank(&w.category)); // stable: by year within a shelf
    rows.into_iter().map(|w| {
        let covers = match (covered.get(&w.id), sermons.get(&w.id)) {
            (Some(books), _) => covers(books),
            (None, Some(n)) => format!("{} sermons", thousands(*n)),
            (None, None) => String::new(),
        };
        Work { marks: catalog.marks(&w.id), place: w.id, shelf: w.category, title: w.title, author: w.author, covers }
    }).collect()
}

/// The divisions of a work (its first two levels), or of one division (those just under it).
pub fn outline(db: &Connection, catalog: &Catalog, place: &str) -> Vec<LibraryLine> {
    let nodes: Vec<Node> = match index::work(db, place) {
        Some(_) => index::all(db, "SELECT * FROM nodes WHERE work_id=? AND depth<=2 AND kind='body' ORDER BY seq", [place], |r| read_node(r)),
        None => index::children(db, place),
    };
    nodes.into_iter().map(|n| LibraryLine {
        marks: catalog.marks(&n.work),
        detail: format!("level {}; {} words", n.depth, thousands(n.words)),
        place: n.id,
        title: n.heading,
    }).collect()
}

fn read_node(r: &rusqlite::Row) -> rusqlite::Result<Node> {
    Ok(Node {
        id: index::text(r, "id")?,
        work: index::text(r, "work_id")?,
        parent: index::text(r, "parent_id")?,
        depth: index::number(r, "depth")?,
        level: index::text(r, "level")?,
        number: index::text(r, "number")?,
        title: index::text(r, "title")?,
        heading: index::text(r, "heading")?,
        text: String::new(),
        words: index::number(r, "total_words")?,
        page_start: index::text(r, "page_start")?,
        page_end: index::text(r, "page_end")?,
    })
}

/// A text cut into parts of about PART_WORDS words, between paragraphs.
pub fn parts(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let (mut now, mut words) = (String::new(), 0usize);
    for para in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        let n = para.split_whitespace().count();
        if words > 0 && words + n > PART_WORDS {
            out.push(std::mem::take(&mut now));
            words = 0;
        }
        if !now.is_empty() {
            now.push_str("\n\n");
        }
        now.push_str(para);
        words += n;
    }
    if !now.is_empty() || out.is_empty() {
        out.push(now);
    }
    out
}

/// What a division says: its own words, or, for one that only holds others, their headings.
fn text_of(db: &Connection, node: &Node) -> String {
    let own = index::strip_markers(&node.text);
    if !own.trim().is_empty() {
        return own;
    }
    index::children(db, &node.id).iter().map(|c| format!("- {}", c.heading)).collect::<Vec<_>>().join("\n")
}

pub fn passage(db: &Connection, catalog: &Catalog, place: &str, part: Option<u32>) -> Option<PassageText> {
    let node = index::node(db, place)?;
    let cut = parts(&text_of(db, &node));
    let part = part.unwrap_or(1).clamp(1, cut.len() as u32);
    Some(PassageText {
        citation: cite::cite(db, catalog, place, None),
        text: cut[part as usize - 1].clone(),
        marks: catalog.marks(&node.work),
        parts: cut.len() as u32,
        part,
        place: node.id,
        title: node.heading,
        work: node.work,
    })
}

pub fn glossary_terms(db: &Connection) -> Vec<LibraryLine> {
    index::all(db, "SELECT id, term, grp FROM glossary ORDER BY lower(term)", [], |r| Ok(LibraryLine { place: index::text(r, "id")?, title: index::text(r, "term")?, detail: index::text(r, "grp")?, marks: plain() }))
}

/// One term's definitions: where each is, how it is cited, and the author's exact words.
pub fn glossary_entry(db: &Connection, catalog: &Catalog, term: &str) -> Vec<LibraryLine> {
    let want = term.trim().to_lowercase();
    let terms = index::all(db, "SELECT id, term, aka FROM glossary", [], |r| Ok((index::text(r, "id")?, index::text(r, "term")?, index::text(r, "aka")?)));
    let Some((id, _, _)) = terms.into_iter().find(|(id, shown, aka)| {
        let others: Vec<String> = serde_json::from_str(aka).unwrap_or_default();
        *id == want || shown.to_lowercase() == want || others.iter().any(|o| o.to_lowercase() == want)
    }) else { return Vec::new() };
    let defs = index::all(db, "SELECT node_id, quote, page FROM glossary_defs WHERE term_id=? ORDER BY ord", [id.as_str()], |r| Ok((index::text(r, "node_id")?, index::text(r, "quote")?, index::text(r, "page")?)));
    defs.into_iter().map(|(node, quote, page)| {
        let work = index::node(db, &node).map(|n| n.work).unwrap_or_default();
        LibraryLine { title: cite::cite(db, catalog, &node, Some(&page)), marks: catalog.marks(&work), place: node, detail: quote }
    }).collect()
}

// ------------------------------------------------------------------------------ search

/// Plain words are OR'd (the ranking puts passages with more of them first); quoted phrases
/// and the index's own search words pass through.
pub fn fts_query(q: &str) -> String {
    static SYNTAX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""|\b(AND|OR|NOT|NEAR)\b|\*"#).unwrap());
    static TERM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\w’']+").unwrap());
    if SYNTAX.is_match(q) {
        return q.to_string();
    }
    let terms: Vec<String> = TERM.find_iter(q).map(|m| m.as_str()).filter(|t| t.chars().count() > 1).map(|t| format!("\"{t}\"")).collect();
    if terms.is_empty() { "\"\"".to_string() } else { terms.join(" OR ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_between_paragraphs() {
        let para = "word ".repeat(700);
        let text = format!("{para}\n\n{para}\n\n{para}");
        let cut = parts(&text);
        assert_eq!(cut.len(), 2);
        assert_eq!(cut[0].split_whitespace().count(), 1400);
        assert_eq!(parts("").len(), 1);
    }

    #[test]
    fn plain_words_are_any_of_them() {
        assert_eq!(fts_query("justification by faith"), "\"justification\" OR \"by\" OR \"faith\"");
        assert_eq!(fts_query("\"effectual calling\""), "\"effectual calling\"");
    }
}
