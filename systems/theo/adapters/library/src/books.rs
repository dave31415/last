// The books: the shelves and the works on them, a work's outline, a passage, the glossary, and
// search by words.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;
use shared::{LibraryLine, Marks, PassageText, SearchHit, SearchWithin, Work};

use crate::catalog::Catalog;
use crate::index::{self, Node};
use crate::{bible, cite};

/// A long passage is shown in parts of about this many words, broken between paragraphs.
pub const PART_WORDS: usize = 1500;
/// The most hits one search gives, whatever was asked for.
const MOST_HITS: usize = 200;

fn plain() -> Marks {
    Marks::default()
}

pub fn shelves(catalog: &Catalog) -> Vec<LibraryLine> {
    catalog.categories.iter().map(|(id, name, shelf)| LibraryLine { place: id.clone(), title: name.clone(), detail: shelf.clone(), marks: plain() }).collect()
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

/// An excerpt with its matches marked «so», as the excerpt alone and where the matches are in
/// it: (start, length), counted in characters.
fn marked(snippet: &str) -> (String, Vec<(u32, u32)>) {
    let snippet = snippet.split_whitespace().collect::<Vec<_>>().join(" ");
    let (mut out, mut marks, mut open, mut count) = (String::new(), Vec::new(), None, 0u32);
    for c in snippet.chars() {
        match c {
            '«' => open = Some(count),
            '»' => {
                if let Some(start) = open.take() {
                    marks.push((start, count - start));
                }
            }
            _ => {
                out.push(c);
                count += 1;
            }
        }
    }
    (out, marks)
}

/// Which part of its passage a matched piece is in (counted from 1).
fn part_of(db: &Connection, node: &str, chunk: i64) -> u32 {
    let Some(piece) = index::one(db, "SELECT text FROM chunks WHERE id=?", [chunk], |r| index::text(r, "text")) else { return 1 };
    let Some(node) = index::node(db, node) else { return 1 };
    let start: String = index::strip_markers(&piece).trim().chars().take(60).collect();
    let start = start.split("\n\n").next().unwrap_or("").to_string();
    if start.is_empty() {
        return 1;
    }
    parts(&text_of(db, &node)).iter().position(|p| p.contains(&start)).map_or(1, |i| i as u32 + 1)
}

/// Search by words. `leave_out` names works to pass over. At most `per_work` hits from one
/// work and hits from at most `most_works` works, the best first.
pub fn search(db: &Connection, catalog: &Catalog, words: &str, within: &SearchWithin, leave_out: &[String], per_work: u32, most_works: u32) -> Vec<SearchHit> {
    let matching = fts_query(words);
    let mut wheres = vec!["chunks_fts MATCH ?1".to_string(), "n.kind = 'body'".to_string()];
    let mut args: Vec<String> = vec![matching.clone()];
    match within {
        SearchWithin::Everywhere => {}
        SearchWithin::Shelf(shelf) => {
            wheres.push("n.work_id IN (SELECT id FROM works WHERE category = ?2 OR category LIKE ?3)".to_string());
            args.extend([shelf.clone(), format!("{shelf}/%")]);
        }
        SearchWithin::Author(author) => {
            wheres.push("n.work_id IN (SELECT id FROM works WHERE lower(author) LIKE ?2)".to_string());
            args.push(format!("%{}%", author.to_lowercase()));
        }
        SearchWithin::Work(work) => {
            wheres.push("n.work_id = ?2".to_string());
            args.push(work.clone());
        }
        // The division or anything under it: every id under 'a.b' sorts between 'a.b.' and 'a.b/'.
        SearchWithin::Place(place) => {
            wheres.push("(n.id = ?2 OR (n.id > ?3 AND n.id < ?4))".to_string());
            args.extend([place.clone(), format!("{place}."), format!("{place}/")]);
        }
    }
    let sql = format!(
        "SELECT c.id AS chunk, c.node_id, n.work_id, c.page, bm25(chunks_fts, 2.0, 1.0) AS score \
         FROM chunks_fts JOIN chunks c ON c.id = chunks_fts.rowid JOIN nodes n ON n.id = c.node_id \
         WHERE {} ORDER BY score LIMIT 2000",
        wheres.join(" AND ")
    );
    let rows = index::all(db, &sql, rusqlite::params_from_iter(args.iter()), |r| Ok((index::number(r, "chunk")?, index::text(r, "node_id")?, index::text(r, "work_id")?, index::text(r, "page")?)));
    let (mut seen, mut per, mut out) = (BTreeSet::new(), BTreeMap::<String, u32>::new(), Vec::new());
    for (chunk, node, work, page) in rows {
        if leave_out.contains(&work) || !seen.insert(node.clone()) {
            continue; // rows come best first, so this is the best piece of its passage
        }
        if !per.contains_key(&work) && per.len() as u32 >= most_works {
            continue;
        }
        let n = per.entry(work.clone()).or_insert(0);
        if *n >= per_work {
            continue;
        }
        *n += 1;
        let snippet = index::one(db, "SELECT snippet(chunks_fts, 1, '«', '»', ' … ', 24) AS s FROM chunks_fts WHERE chunks_fts MATCH ?1 AND rowid = ?2", rusqlite::params![matching, chunk], |r| index::text(r, "s")).unwrap_or_default();
        let (excerpt, marks) = marked(&snippet);
        out.push(SearchHit { citation: cite::cite(db, catalog, &node, Some(&page)), part: part_of(db, &node, chunk), place: node, work, excerpt, marks });
        if out.len() >= MOST_HITS {
            break;
        }
    }
    out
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
    fn matches_are_found_in_the_excerpt() {
        let (excerpt, marks) = marked("the «grace» of  God … by «faith»");
        assert_eq!(excerpt, "the grace of God … by faith");
        assert_eq!(marks, vec![(4, 5), (22, 5)]);
    }

    #[test]
    fn plain_words_are_any_of_them() {
        assert_eq!(fts_query("justification by faith"), "\"justification\" OR \"by\" OR \"faith\"");
        assert_eq!(fts_query("\"effectual calling\""), "\"effectual calling\"");
    }
}
