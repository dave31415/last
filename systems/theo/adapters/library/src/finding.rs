// The reader's own search of the library, by words. Ported from the original's
// `theo/search.py` (which hits, and how each is shown) and the search of `st/index/query.py`
// (how the index is asked), rule for rule.
//
//   plain words        the passages with most of the meaningful words, the best first
//   "quoted phrases"   those words in that order; inside one work, paragraph by paragraph
//   a Bible reference  the passages on that text first, then those that write the reference
//
// Plain words are searched for by meaning as well, when the library has its vectors (`meaning`):
// the two lists are joined as the original's `hybrid_search` joins them, each looking 30 deep in
// every work. Without the vectors, plain words are searched for by words alone, as in the original.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;
use rusqlite::types::Value;
use shared::{SearchHit, SearchWithin};

use crate::bible::{self, Ref};
use crate::catalog::Catalog;
use crate::excerpt::{self, Excerpt, Query};
use crate::index::{self, Node};
use crate::meaning::{self, Meaning, Near, Only};
use crate::{cite, scripture};

/// How deep each list of a search by words and meaning looks in a work (`hybrid_search`'s `depth`).
const DEPTH: usize = 30;

/// One passage found, before it is made ready to show.
struct Found {
    node: String,
    work: String,
    path: String,
    page: Option<String>,
    snippet: String,
    citation: String,
    piece: Option<i64>,
}

/// Where a search looks: the conditions on a passage (`n`), and their values.
struct Where {
    conditions: Vec<String>,
    values: Vec<Value>,
}

impl Where {
    fn new(works: Option<&[String]>, within: Option<&str>, shelf: Option<&str>, leave_out: &[String]) -> Where {
        let (mut conditions, mut values): (Vec<String>, Vec<Value>) = (Vec::new(), Vec::new());
        let marks = |n: usize| vec!["?"; n].join(",");
        if !leave_out.is_empty() {
            conditions.push(format!("n.work_id NOT IN ({})", marks(leave_out.len())));
            values.extend(leave_out.iter().cloned().map(Value::Text));
        }
        if let (Some(shelf), None, None) = (shelf, works, within) {
            conditions.push("n.work_id IN (SELECT id FROM works WHERE category = ? OR category LIKE ?)".into());
            values.extend([Value::Text(shelf.to_string()), Value::Text(format!("{shelf}/%"))]);
        }
        if let Some(works) = works {
            conditions.push(format!("n.work_id IN ({})", marks(works.len())));
            values.extend(works.iter().cloned().map(Value::Text));
        }
        if let Some(place) = within {
            // The division or anything under it: every id under 'a.b' sorts between 'a.b.' and 'a.b/'.
            conditions.push("(n.id = ? OR (n.id > ? AND n.id < ?))".into());
            values.extend([Value::Text(place.to_string()), Value::Text(format!("{place}.")), Value::Text(format!("{place}/"))]);
        }
        conditions.push("n.kind = 'body'".into());
        Where { conditions, values }
    }
}

fn path_of(db: &Connection, node: &str) -> String {
    index::ancestors(db, node).iter().map(|r| r.heading.as_str()).collect::<Vec<_>>().join(" › ")
}

fn page_of(page: String) -> Option<String> {
    Some(page).filter(|p| !p.is_empty())
}

/// The query as Bible references, or None if it is not one ("1 John 5:1", "Ps 70").
fn as_references(q: &str) -> Option<Vec<Ref>> {
    if !q.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    bible::parse(q.trim())
}

fn roman(mut n: u32) -> String {
    let mut out = String::new();
    for (v, r) in [(100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while n >= v {
            out.push_str(r);
            n -= v;
        }
    }
    out
}

/// What to ask the index for a reference as the books write it: "Romans 5:12", "Rom. 5:12",
/// "Rom. v. 12".
fn reference_words(refs: &[Ref]) -> String {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_]+").unwrap());
    let mut phrases = BTreeSet::new();
    for r in refs {
        let shown = bible::display(r.book);
        let abbreviations = bible::BOOKS.iter().find(|(name, _)| *name == r.book).map(|(_, a)| a.to_vec()).unwrap_or_default();
        for name in [shown.as_str(), r.book].into_iter().chain(abbreviations) {
            let lowered = name.to_lowercase();
            let words: Vec<&str> = WORD.find_iter(&lowered).map(|m| m.as_str()).collect();
            for chapter in [r.ch1.to_string(), roman(r.ch1)] {
                let mut all: Vec<String> = words.iter().map(|w| w.to_string()).collect();
                all.push(chapter);
                all.extend(r.v1.map(|v| v.to_string()));
                phrases.insert(all.join(" "));
            }
        }
    }
    format!("text : ({})", phrases.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(" OR "))
}

/// The passages on a text: commentary sections and chapters, and sermons preached on it.
fn on_the_text(db: &Connection, catalog: &Catalog, refs: &[Ref], place: &Where) -> Vec<Found> {
    let passages: Vec<(u32, u32, u32)> = refs.iter().filter_map(|r| bible::ord(r.book).map(|o| (o, r.span().0, r.span().1))).collect();
    let sql = format!("SELECT n.id, n.page_start FROM nodes n WHERE n.id=?{}", place.conditions.iter().map(|c| format!(" AND {c}")).collect::<String>());
    let mut out = Vec::new();
    for row in scripture::on(db, &passages) {
        let values: Vec<Value> = std::iter::once(Value::Text(row.node.clone())).chain(place.values.iter().cloned()).collect();
        let Some(page) = index::one(db, &sql, rusqlite::params_from_iter(values), |r| index::text(r, "page_start")) else { continue };
        let what = if row.kind == "sermon" { "on this text" } else { "commentary on" };
        out.push(Found { path: path_of(db, &row.node), page: page_of(page), snippet: format!("{what}: {}", row.span), citation: cite::cite(db, catalog, &row.node, None), node: row.node, work: row.work, piece: None });
    }
    out
}

/// The best-matching piece of each passage whose text matches, the best first, leaving out
/// `skip`: (piece, passage, work, page).
fn matching(db: &Connection, matches: &str, place: &Where, skip: &BTreeSet<String>) -> Vec<(i64, String, String, String)> {
    let sql = format!(
        "SELECT c.id AS chunk, c.node_id, n.work_id, c.page, bm25(chunks_fts, 2.0, 1.0) AS score \
         FROM chunks_fts JOIN chunks c ON c.id = chunks_fts.rowid JOIN nodes n ON n.id = c.node_id \
         WHERE {} ORDER BY score LIMIT 2000",
        std::iter::once("chunks_fts MATCH ?").chain(place.conditions.iter().map(String::as_str)).collect::<Vec<_>>().join(" AND ")
    );
    let values: Vec<Value> = std::iter::once(Value::Text(matches.to_string())).chain(place.values.iter().cloned()).collect();
    let rows = index::all(db, &sql, rusqlite::params_from_iter(values), |r| Ok((index::number(r, "chunk")?, index::text(r, "node_id")?, index::text(r, "work_id")?, index::text(r, "page")?)));
    let mut seen = BTreeSet::new();
    rows.into_iter().filter(|(_, node, _, _)| !skip.contains(node) && seen.insert(node.clone())).collect()
}

/// A passage found by words, at its best-matching piece.
fn matched(db: &Connection, catalog: &Catalog, matches: &str, piece: i64, node: String, work: String, page: String) -> Found {
    let snippet = index::one(db, "SELECT snippet(chunks_fts, 1, '«', '»', ' … ', 24) AS s FROM chunks_fts WHERE chunks_fts MATCH ?1 AND rowid = ?2", rusqlite::params![matches, piece], |r| index::text(r, "s")).unwrap_or_default();
    Found { path: path_of(db, &node), citation: cite::cite(db, catalog, &node, Some(&page)), page: page_of(page), snippet: snippet.split_whitespace().collect::<Vec<_>>().join(" "), node, work, piece: Some(piece) }
}

/// A passage found by meaning alone, at its nearest piece; its excerpt is the piece's first 40 words.
fn nearest(db: &Connection, catalog: &Catalog, node: String, work: String, piece: i64) -> Found {
    let (text, page) = index::one(db, "SELECT text, page FROM chunks WHERE id=?", [piece], |r| Ok((index::text(r, "text")?, index::text(r, "page")?))).unwrap_or_default();
    let words: Vec<&str> = text.split_whitespace().collect();
    let snippet = format!("{}{}", words[..words.len().min(40)].join(" "), if words.len() > 40 { " …" } else { "" });
    Found { path: path_of(db, &node), citation: cite::cite(db, catalog, &node, Some(&page)), page: page_of(page), snippet, node, work, piece: Some(piece) }
}

/// The works a search by meaning may look in, or None for all of them: as the search by words is
/// narrowed (these works, or a shelf when not inside one place), less the works left out.
fn works_for_meaning(db: &Connection, works: Option<&[String]>, inside: Option<&str>, shelf: Option<&str>, leave_out: &[String]) -> Option<Vec<String>> {
    let all = index::works(db).into_iter().filter(|w| !leave_out.contains(&w.id));
    if let Some(works) = works {
        return Some(all.filter(|w| works.contains(&w.id)).map(|w| w.id).collect());
    }
    if let (Some(shelf), None) = (shelf, inside) {
        let under = format!("{shelf}/");
        return Some(all.filter(|w| w.category == shelf || w.category.starts_with(&under)).map(|w| w.id).collect());
    }
    (!leave_out.is_empty()).then(|| all.map(|w| w.id).collect())
}

/// Search by words and meaning (`hybrid_search`): the passages with the query's meaningful words
/// (`keywords`) and the passages nearest its meaning, fused.
#[allow(clippy::too_many_arguments)]
fn by_words_and_meaning(db: &Connection, catalog: &Catalog, meaning: &Meaning, q: &str, keywords: &str, place: &Where, works: Option<Vec<String>>, inside: Option<&str>, per_work: u32, most_works: u32) -> Result<Vec<Found>, String> {
    if works.as_ref().is_some_and(|w| w.is_empty()) {
        return Ok(Vec::new());
    }
    let matches = crate::fts_words(keywords);
    let mut per: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_words = Vec::new();
    if as_references(keywords).is_none() {
        for row in matching(db, &matches, place, &BTreeSet::new()) {
            let n = per.entry(row.2.clone()).or_default();
            if *n < DEPTH {
                *n += 1;
                by_words.push(row);
            }
        }
    }
    let near: Vec<Near> = meaning.nearest(q, &Only { works: works.as_deref(), within: inside, body: true }, DEPTH)?;
    let listed: Vec<(String, String)> = by_words.iter().map(|(_, node, work, _)| (node.clone(), work.clone())).collect();
    Ok(meaning::fuse(&listed, &near, per_work as usize, Some(most_works as usize)).into_iter().map(|(node, work, from, _)| match from {
        meaning::From::Words(i) => {
            let (piece, _, _, page) = by_words[i].clone();
            matched(db, catalog, &matches, piece, node, work, page)
        }
        meaning::From::Meaning(piece) => nearest(db, catalog, node, work, piece),
    }).collect())
}

/// Search by words. Words that are a Bible reference first list the passages preached on or
/// headed by that text, then the passages that write the reference.
fn by_words(db: &Connection, catalog: &Catalog, q: &str, place: &Where, per_work: u32) -> Vec<Found> {
    let refs = as_references(q);
    let matches = refs.as_deref().map(reference_words).unwrap_or_else(|| crate::fts_words(q));
    let mut per: BTreeMap<String, u32> = BTreeMap::new();
    let mut room = |work: &str| {
        let n = per.entry(work.to_string()).or_insert(0);
        *n += 1;
        *n <= per_work
    };
    let on_text: Vec<Found> = refs.as_deref().map(|refs| on_the_text(db, catalog, refs, place)).unwrap_or_default().into_iter().filter(|h| room(&h.work)).collect();
    let seen: BTreeSet<String> = on_text.iter().map(|h| h.node.clone()).collect();
    let mut hits = Vec::new();
    for (piece, node, work, page) in matching(db, &matches, place, &seen) {
        if !room(&work) {
            continue;
        }
        hits.push(matched(db, catalog, &matches, piece, node, work, page));
    }
    let spaced = q.replace(':', " ");
    if refs.is_some() && hits.is_empty() && on_text.is_empty() && spaced != q {
        // No source writes the reference exactly so: fall back to the words.
        hits = by_words(db, catalog, &spaced, place, per_work).into_iter().filter(|h| !seen.contains(&h.node)).collect();
    }
    on_text.into_iter().chain(hits).collect()
}

fn hit(db: &Connection, work: &str, node: String, path: &str, page: Option<String>, citation: String, cut: Excerpt, piece: Option<i64>) -> SearchHit {
    let w = index::work(db, work);
    SearchHit {
        work: w.as_ref().map_or_else(|| node.split('.').next().unwrap_or("").to_string(), |w| w.id.clone()),
        author: w.as_ref().map(|w| w.author.clone()).unwrap_or_default(),
        title: w.as_ref().map(|w| w.title.clone()).unwrap_or_default(),
        year: w.as_ref().and_then(|w| w.year_known),
        path: path.split(" › ").map(str::to_string).collect(),
        place: node, page, citation, excerpt: cut.text, marks: cut.marks, anchor: cut.anchor, piece: piece.map(|p| p as u32),
    }
}

/// Text as the original compares it when finding a phrase: page markers gone, curly quotation
/// marks and dashes plain, lower case, single spaces.
pub fn normalise(s: &str) -> String {
    let plain: String = index::strip_markers(s).chars().map(|c| match c { '’' | '‘' => '\'', '“' | '”' => '"', '—' | '–' => '-', c => c }).collect();
    plain.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

static PARAGRAPHS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n\s*\n").unwrap());
static PAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<!-- p\.(\S+?) -->").unwrap());

/// Paragraphs inside a division or a whole work that hold the query: quoted phrases exactly,
/// other words as the beginnings of words. The first `limit`, as (passage, page, excerpt).
fn paragraphs_with(db: &Connection, q: &str, within: &str, leave_out: &[String], limit: usize, window: usize) -> Vec<(String, Option<String>, String)> {
    static PHRASE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]+)""#).unwrap());
    static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"]*""#).unwrap());
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_']+").unwrap());
    let phrases: Vec<String> = PHRASE.captures_iter(q).map(|m| normalise(&m[1])).collect();
    let rest: String = QUOTED.replace_all(q, " ").chars().map(|c| match c { '’' | '‘' => '\'', '“' | '”' => '"', '—' | '–' => '-', c => c }).collect::<String>().to_lowercase();
    let words: Vec<String> = WORD.find_iter(&rest).map(|m| m.as_str().to_string()).filter(|w| w.chars().count() > 1).collect();
    if phrases.is_empty() && words.is_empty() {
        return Vec::new();
    }
    // A word matches where it begins a word of the paragraph.
    let begins = |n: &str, w: &str| n.match_indices(w).any(|(at, _)| !n[..at].chars().next_back().is_some_and(excerpt::is_word));
    let rows: Vec<Node> = index::all(db, "SELECT * FROM nodes WHERE (id = ?1 OR (id > ?2 AND id < ?3)) ORDER BY seq", [within.to_string(), format!("{within}."), format!("{within}/")], index::Node::read);
    let mut out = Vec::new();
    for r in rows.into_iter().filter(|r| !leave_out.contains(&r.work)) {
        let mut page = page_of(r.page_start.clone());
        for para in PARAGRAPHS.split(&r.text) {
            let start_page = page.clone();
            if let Some(last) = PAGE.captures_iter(para).last() {
                page = Some(last[1].to_string());
            }
            let n = normalise(para);
            if n.is_empty() || !phrases.iter().all(|p| n.contains(p.as_str())) || !words.iter().all(|w| begins(&n, w)) {
                continue;
            }
            if out.len() >= limit {
                return out;
            }
            let stripped = index::strip_markers(para);
            let all: Vec<&str> = stripped.split_whitespace().collect();
            let cut = if all.len() > 2 * window {
                // A window round the first match.
                let key = phrases.first().or(words.first()).map(String::as_str).unwrap_or("");
                let at = n.find(key).map_or(0, |at| n[..at].split_whitespace().count());
                let lo = at.saturating_sub(window);
                format!("{}{} …", if lo > 0 { "… " } else { "" }, all[lo..(lo + 2 * window).min(all.len())].join(" "))
            } else {
                all.join(" ")
            };
            out.push((r.id.clone(), start_page, cut));
        }
    }
    out
}

/// Exact phrases inside one work or division, paragraph by paragraph.
fn found_inside(db: &Connection, catalog: &Catalog, q: &str, query: &Query, within: &str, leave_out: &[String], per_work: u32) -> Vec<SearchHit> {
    let work = within.split('.').next().unwrap_or("");
    paragraphs_with(db, &excerpt::balanced(q), within, leave_out, per_work as usize, 20).into_iter().map(|(node, page, text)| {
        let cut = excerpt::excerpt(&text, query, 60);
        // The first of the passage's pieces that holds these words, so that it opens there.
        let want = excerpt::plain(&cut.anchor);
        let piece = index::all(db, "SELECT id, text FROM chunks WHERE node_id=? ORDER BY ord", [node.as_str()], |r| Ok((index::number(r, "id")?, index::text(r, "text")?))).into_iter().find(|(_, text)| !want.is_empty() && excerpt::plain(text).contains(&want)).map(|(id, _)| id);
        let citation = cite::cite(db, catalog, &node, page.as_deref());
        hit(db, work, node.clone(), &path_of(db, &node), page, citation, cut, piece)
    }).collect()
}

/// The reader's search. `leave_out` names works to pass over. At most `per_work` hits from one
/// work and hits from at most `most_works` works, the best first; and whether a quoted phrase
/// was searched for exactly.
pub fn search(db: &Connection, catalog: &Catalog, meaning: Option<&Meaning>, q: &str, within: &SearchWithin, leave_out: &[String], per_work: u32, most_works: u32) -> (bool, Vec<SearchHit>) {
    let query = excerpt::parse(q);
    let exact = query.exact();
    let (mut works, mut inside, mut shelf): (Option<Vec<String>>, Option<&str>, Option<&str>) = (None, None, None);
    match within {
        SearchWithin::Everywhere => {}
        SearchWithin::Shelf(s) => shelf = Some(s),
        SearchWithin::Work(w) => works = Some(vec![w.clone()]),
        SearchWithin::Place(p) => inside = Some(p),
        SearchWithin::Author(author) => {
            let theirs: Vec<String> = index::works(db).into_iter().filter(|w| w.author == *author && !leave_out.contains(&w.id)).map(|w| w.id).collect();
            if theirs.is_empty() {
                return (exact, Vec::new());
            }
            works = Some(theirs);
        }
    }
    if let (Some(place), true) = (inside, exact) {
        return (true, found_inside(db, catalog, q, &query, place, leave_out, per_work));
    }
    let place = Where::new(works.as_deref(), inside, shelf, leave_out);
    let is_reference = q.chars().any(|c| c.is_ascii_digit()) && bible::parse(q.trim()).is_some();
    let found = if is_reference {
        by_words(db, catalog, q, &place, per_work)
    } else if exact {
        by_words(db, catalog, &excerpt::fts(&query), &place, per_work)
    } else if query.words.is_empty() {
        return (false, Vec::new());
    } else {
        let keywords = excerpt::keywords(&query);
        let found = meaning.map(|m| by_words_and_meaning(db, catalog, m, q, &keywords, &place, works_for_meaning(db, works.as_deref(), inside, shelf, leave_out), inside, per_work, most_works));
        match found {
            Some(Ok(found)) => found,
            Some(Err(why)) => {
                eprintln!("library: search by meaning failed, so this one is by words: {why}");
                by_words(db, catalog, &keywords, &place, per_work)
            }
            None => by_words(db, catalog, &keywords, &place, per_work),
        }
    };
    // Best first: the works in the order of their best hit.
    let mut keep: Vec<String> = Vec::new();
    for h in &found {
        if !keep.contains(&h.work) {
            keep.push(h.work.clone());
        }
    }
    keep.truncate(most_works as usize);
    let hits = found.into_iter().filter(|h| keep.contains(&h.work)).map(|h| {
        let cut = match h.piece.and_then(|p| index::one(db, "SELECT text FROM chunks WHERE id=?", [p], |r| index::text(r, "text"))) {
            Some(text) => excerpt::excerpt(&text, &query, excerpt::WORDS),
            None => Excerpt { text: h.snippet, marks: Vec::new(), anchor: String::new() },
        };
        hit(db, &h.work, h.node, &h.path, h.page, h.citation, cut, h.piece)
    }).collect();
    (exact, hits)
}

/// The opening words of one of a passage's pieces, for showing a long passage from there.
pub fn piece_start(db: &Connection, node: &str, piece: u32) -> Option<String> {
    let (of, text) = index::one(db, "SELECT node_id, text FROM chunks WHERE id=?", [piece], |r| Ok((index::text(r, "node_id")?, index::text(r, "text")?)))?;
    (of == node).then(|| text.split("\n\n").next().unwrap_or("").chars().take(80).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_is_asked_for_as_the_books_write_it() {
        let refs = bible::parse("Rom 5:12").unwrap();
        let asked = reference_words(&refs);
        assert!(asked.starts_with("text : (") && asked.contains("\"rom 5 12\"") && asked.contains("\"romans v 12\"") && asked.contains("\"romans 5 12\""), "{asked}");
    }

    #[test]
    fn text_is_compared_plainly() {
        assert_eq!(normalise("The  “Chief End” <!-- p.12 --> of Man’s life — so"), "the \"chief end\" of man's life - so");
    }
}
