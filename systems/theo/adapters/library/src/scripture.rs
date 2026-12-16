// Scripture: the Bibles' text, what the commentaries and sermons have on a passage, and what
// the library says of a book as a whole. Ported from the original's `st/index/passages.py`,
// `st/index/scripture.py` and the verse queries of `st/index/query.py`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;
use shared::{OnPassage, Reference, Verse, VerseFound, WrittenKind, WrittenOn};

use crate::bible::{self, Ref};
use crate::catalog::Catalog;
use crate::index;
use crate::{cite, excerpt, fts_words};

/// No more than this much of one commentary section or sermon is handed over at once.
pub const MOST_TEXT: usize = 12_000;
/// The Bible a reference is checked against, to tell whether it names a real passage.
const CHECKED_AGAINST: &str = "kjv";

pub fn reference(r: &Ref) -> Reference {
    Reference { book: bible::display(r.book), from: (r.ch1, r.v1.unwrap_or(0)), to: (r.ch2, r.v2.unwrap_or(0)), written: r.to_string() }
}

/// The book and span of a reference handed back to the library: (book's place in the canon,
/// first, last), as chapter*1000 + verse.
pub(crate) fn span(reference: &Reference) -> Option<(u32, u32, u32)> {
    let ord = bible::ord(bible::from_display(&reference.book)?)?;
    let last = if reference.to.1 == 0 { 999 } else { reference.to.1 };
    Some((ord, reference.from.0 * 1000 + reference.from.1, reference.to.0 * 1000 + last))
}

/// What was typed, read forgivingly as a reference. None if it names no real passage: the
/// chapter it starts in must be in the Bible.
pub fn understand(db: &Connection, typed: &str) -> Option<Reference> {
    let first = bible::resolve(typed)?.into_iter().next()?;
    let ord = bible::ord(first.book)?;
    let real = index::one(db, "SELECT 1 AS yes FROM verses WHERE version=?1 AND book_ord=?2 AND chapter=?3 LIMIT 1", rusqlite::params![CHECKED_AGAINST, ord, first.ch1], |r| index::number(r, "yes"));
    real.map(|_| reference(&first))
}

/// The books of one Bible, each with the number of verses in each of its chapters (the highest
/// verse number, so that a verse the Bible leaves out still counts).
pub fn bible_outline(db: &Connection, catalog: &Catalog, named: &str) -> Vec<(String, Vec<u32>)> {
    let Some(version) = catalog.bible(named) else { return Vec::new() };
    let mut chapters: BTreeMap<u32, BTreeMap<u32, u32>> = BTreeMap::new();
    for (o, c, v) in index::all(db, "SELECT book_ord, chapter, MAX(verse) AS last FROM verses WHERE version=? GROUP BY book_ord, chapter", [version.as_str()], |r| Ok((index::number(r, "book_ord")? as u32, index::number(r, "chapter")? as u32, index::number(r, "last")? as u32))) {
        chapters.entry(o).or_default().insert(c, v);
    }
    chapters.into_iter().filter_map(|(o, chs)| {
        let book = bible::book_at(o)?;
        let last = *chs.keys().max()?;
        Some((bible::display(book), (1..=last).map(|c| chs.get(&c).copied().unwrap_or(0)).collect()))
    }).collect()
}

pub fn verses(db: &Connection, catalog: &Catalog, reference: &Reference, named: &str) -> Vec<Verse> {
    let (Some(version), Some((ord, lo, hi))) = (catalog.bible(named), span(reference)) else { return Vec::new() };
    let sql = "SELECT chapter, verse, text FROM verses WHERE version=?1 AND book_ord=?2 AND chapter*1000+verse BETWEEN ?3 AND ?4 ORDER BY chapter, verse";
    index::all(db, sql, rusqlite::params![version, ord, lo, hi], |r| {
        let (chapter, verse) = (index::number(r, "chapter")? as u32, index::number(r, "verse")? as u32);
        Ok(Verse { reference: format!("{} {chapter}:{verse}", reference.book), chapter, verse, text: index::text(r, "text")? })
    })
}

/// Bibles translated from the modern critical text and numbered like the KJV: where one lacks a
/// KJV verse, it is a verse the earliest manuscripts do not have (Acts 8:37, Matthew 17:21), not
/// a difference of numbering, so it can be shown from the KJV with a note. Not WEB or Geneva:
/// their gaps include verses numbered differently.
pub fn fills_gaps_from(catalog: &Catalog, named: &str) -> Option<String> {
    let version = catalog.bible(named)?;
    ["asv", "rv", "bsb"].contains(&version.as_str()).then(|| catalog.bibles.iter().find(|(id, _)| id == "kjv").map(|(_, label)| label.clone())).flatten()
}

/// Verses of one Bible by their words, the best first.
pub fn search_scripture(db: &Connection, catalog: &Catalog, words: &str, named: &str) -> Vec<Verse> {
    let Some(version) = catalog.bible(named) else { return Vec::new() };
    let sql = "SELECT v.book_ord, v.chapter, v.verse, v.text, bm25(verses_fts) AS score FROM verses_fts JOIN verses v ON v.id = verses_fts.rowid WHERE verses_fts MATCH ?1 AND v.version = ?2 ORDER BY score LIMIT 50";
    index::all(db, sql, rusqlite::params![fts_words(words), version], |r| {
        let book = bible::book_at(index::number(r, "book_ord")? as u32).map(bible::display).unwrap_or_default();
        let (chapter, verse) = (index::number(r, "chapter")? as u32, index::number(r, "verse")? as u32);
        Ok(Verse { reference: format!("{book} {chapter}:{verse}"), chapter, verse, text: index::text(r, "text")? })
    })
}

// ------------------------------------------------------------------- written on a passage

pub(crate) struct On {
    pub node: String,
    pub work: String,
    pub kind: String,
    start: u32,
    width: u32,
    pub span: String,
    year: i64,
    pub author: String,
    pub title: String,
}

/// Commentary sections and sermons on any of some passages, each given as (the book's place in
/// the canon, first, last). Within each work, sections that fit inside a passage asked for are
/// listed at their largest (for "Romans 8", Calvin's section on 8:28-30 and not each of its
/// verses); a section larger than what was asked is listed only if nothing more specific
/// matches (for "Romans 8:28", Calvin on 8:28 and not his whole chapter).
pub(crate) fn on(db: &Connection, passages: &[(u32, u32, u32)]) -> Vec<On> {
    let sql = "SELECT p.node_id, p.work_id, p.kind, p.start, p.stop, p.span, w.year, w.author, w.title FROM passages p JOIN works w ON w.id = p.work_id \
               WHERE p.book_ord=?1 AND p.start<=?2 AND p.stop>=?3 AND p.kind IN ('commentary', 'sermon')";
    let mut found: BTreeMap<String, (On, bool)> = BTreeMap::new();
    let mut met: Vec<String> = Vec::new(); // in the order the index gives them, which settles ties
    for &(ord, lo, hi) in passages {
        for (row, stop) in index::all(db, sql, rusqlite::params![ord, hi, lo], |r| {
            let (start, stop) = (index::number(r, "start")? as u32, index::number(r, "stop")? as u32);
            Ok((On { node: index::text(r, "node_id")?, work: index::text(r, "work_id")?, kind: index::text(r, "kind")?, start, width: stop.saturating_sub(start), span: index::text(r, "span")?, year: index::number(r, "year")?, author: index::text(r, "author")?, title: index::text(r, "title")? }, stop))
        }) {
            let inside = row.start >= lo && stop <= hi;
            let before = found.get(&row.node).is_some_and(|(_, was)| *was);
            if !found.contains_key(&row.node) {
                met.push(row.node.clone());
            }
            found.insert(row.node.clone(), (row, inside || before));
        }
    }
    let ids: BTreeSet<String> = found.keys().cloned().collect();
    let fits = |id: &str| found.get(id).is_some_and(|(_, inside)| *inside);
    let above = |id: &str| -> Vec<String> {
        let pieces: Vec<&str> = id.split('.').collect();
        (1..pieces.len()).map(|i| pieces[..i].join(".")).filter(|a| ids.contains(a)).collect()
    };
    let mut drop = BTreeSet::new();
    for (id, (_, inside)) in &found {
        let dropped = if *inside {
            above(id).iter().any(|a| fits(a)) // the section above it is listed
        } else {
            let under = format!("{id}.");
            ids.iter().any(|o| o.starts_with(&under)) // something more specific matched
        };
        if dropped {
            drop.insert(id.clone());
        }
    }
    let mut keep: Vec<On> = met.iter().filter(|id| !drop.contains(*id)).filter_map(|id| found.remove(id)).map(|(row, _)| row).collect();
    keep.sort_by(|a, b| (a.kind != "commentary", a.year, &a.work, a.start, a.width).cmp(&(b.kind != "commentary", b.year, &b.work, b.start, b.width)));
    keep
}

/// The commentary sections and sermons on any of some passages, as a list shows them: each
/// with its work's author and title, how it is cited and its size.
pub fn listed_on(db: &Connection, catalog: &Catalog, references: &[Reference]) -> Vec<OnPassage> {
    let passages: Vec<(u32, u32, u32)> = references.iter().filter_map(span).collect();
    on(db, &passages).into_iter().map(|row| OnPassage {
        citation: cite::cite(db, catalog, &row.node, None),
        words: index::node(db, &row.node).map_or(0, |n| n.words.max(0) as u32),
        marks: catalog.marks(&row.work),
        sermon: row.kind == "sermon",
        place: row.node, work: row.work, author: row.author, title: row.title, span: row.span,
    }).collect()
}

/// A reference as an author writes it, read strictly: every passage it names, or why it
/// cannot be read.
pub fn references(written: &str) -> Result<Vec<Reference>, String> {
    bible::parse_or_why(written).map(|refs| refs.iter().map(reference).collect())
}

/// What a person typed, read forgivingly: the reference as properly written (every passage it
/// names, joined by "; "), and whether the book's name had to be guessed.
pub fn typed_reference(typed: &str) -> Option<(String, bool)> {
    let (refs, guessed) = bible::resolve_typed(typed)?;
    Some((refs.iter().map(|r| r.to_string()).collect::<Vec<_>>().join("; "), guessed))
}

/// Verses of one Bible by their words, the best first, each cut round its best sentence.
pub fn find_verses(db: &Connection, catalog: &Catalog, words: &str, named: &str) -> (bool, Vec<VerseFound>) {
    let query = excerpt::parse(words);
    let Some(version) = catalog.bibles.iter().map(|(id, _)| id).find(|id| *id == named) else { return (query.exact(), Vec::new()) };
    if !query.exact() && query.words.is_empty() {
        return (false, Vec::new());
    }
    let matching = if query.exact() { excerpt::fts(&query) } else { excerpt::keywords(&query) };
    let sql = "SELECT v.book_ord, v.chapter, v.verse, v.text, bm25(verses_fts) AS score FROM verses_fts JOIN verses v ON v.id = verses_fts.rowid WHERE verses_fts MATCH ?1 AND v.version IN (?2) ORDER BY score LIMIT 50";
    let found = index::all(db, sql, rusqlite::params![fts_words(&matching), version], |r| {
        let book = bible::book_at(index::number(r, "book_ord")? as u32).map(bible::display).unwrap_or_default();
        let cut = excerpt::excerpt(&index::text(r, "text")?, &query, 80);
        Ok(VerseFound { reference: format!("{book} {}:{}", index::number(r, "chapter")?, index::number(r, "verse")?), excerpt: cut.text, marks: cut.marks })
    });
    (query.exact(), found)
}

/// Everything a division says, itself and all under it, in order; no more than MOST_TEXT.
fn whole_text(db: &Connection, node: &str) -> String {
    let texts = index::all(db, "SELECT text FROM nodes WHERE id = ?1 OR (id > ?2 AND id < ?3) ORDER BY seq", [node.to_string(), format!("{node}."), format!("{node}/")], |r| index::text(r, "text"));
    let mut out = String::new();
    for t in texts {
        let t = index::strip_markers(&t);
        let t = t.trim();
        if t.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(t);
        if out.len() > MOST_TEXT {
            break;
        }
    }
    if out.len() > MOST_TEXT {
        let mut cut = MOST_TEXT;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str(" …");
    }
    out
}

fn written(db: &Connection, catalog: &Catalog, node: &str, on: &str, kind: WrittenKind) -> Option<WrittenOn> {
    let n = index::node(db, node)?;
    let w = index::work(db, &n.work)?;
    Some(WrittenOn {
        place: node.to_string(),
        author: cite::name(catalog, &w),
        citation: cite::cite(db, catalog, node, None),
        on: on.to_string(),
        text: whole_text(db, node),
        kind,
        marks: catalog.marks(&w.id),
        work: w.id,
    })
}

pub fn written_on(db: &Connection, catalog: &Catalog, reference: &Reference) -> Vec<WrittenOn> {
    let Some(passage) = span(reference) else { return Vec::new() };
    on(db, &[passage]).into_iter().filter_map(|row| {
        let kind = if row.kind == "sermon" { WrittenKind::Sermon } else { WrittenKind::Commentary };
        written(db, catalog, &row.node, &row.span, kind)
    }).collect()
}

// ------------------------------------------------------------------- a book as a whole

/// The Bible book a heading or title names on its own: 'Romans', 'First Peter', 'Commentary on
/// Romans', 'Epistle to the Ephesians', 'Romans 8' (but not 'Chapter 8').
fn book_named(text: &str) -> Option<&'static str> {
    static ON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^.*?\bon\s+(?:the\s+)?").unwrap());
    static MOSES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bbook\s+of\s+moses\s+called\s+(\w+)").unwrap());
    static GOSPEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:the\s+)?gospel\s+according\s+to\s+(?:st\.?|saint)\s+").unwrap());
    static PAUL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^st\.?\s+paul'?s\s+").unwrap());
    static KIND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:the\s+)?(?:(first|second|third)\s+)?(?:general\s+)?(?:book|epistle|gospel)(?:\s+general)?\s+(?:of|to)\s+(?:the\s+)?(?:st\.?\s+)?").unwrap());
    static OF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(revelation|lamentations|acts)\s+of\s+.*$").unwrap());
    static NUMBERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+\d.*$").unwrap());
    let mut t = ON.replace(text.trim(), "").into_owned();
    if let Some(m) = MOSES.captures(&t) {
        t = m[1].to_string();
    }
    let t = GOSPEL.replace(&t, "");
    let t = PAUL.replace(&t, "");
    let t = KIND.replace(&t, |c: &regex::Captures| format!("{} ", c.get(1).map_or("", |m| m.as_str())));
    let t = OF.replace(t.trim(), "$1");
    let t = NUMBERS.replace(&t, "");
    let t = t.trim_matches([' ', '.', ':']);
    if t.is_empty() || t.chars().count() > 30 {
        return None;
    }
    bible::book_name(t)
}

fn has_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
}

/// The book's own heading above a node in a commentary, the highest if several name it.
fn book_head(db: &Connection, work: &str, node: &str, book: &str) -> Option<String> {
    let mut head = None;
    let mut parent = index::node(db, node)?.parent;
    while !parent.is_empty() && parent != work {
        let Some(row) = index::node(db, &parent) else { break };
        if !has_digit(&row.heading) && book_named(&row.heading) == Some(book) {
            head = Some(row.id.clone());
        }
        parent = row.parent;
    }
    head
}

/// The commentaries' introductions to a book: in each commentary on it, what comes before its
/// first chapter. In a work on many books, everything between the book's own heading and its
/// chapter 1; in a work on this book alone, the top-level parts before it headed Argument,
/// Introduction or Preface, but not a translator's or editor's, or one by another hand. Plus
/// the ones listed by hand.
fn book_intros(db: &Connection, catalog: &Catalog, book: &'static str) -> Vec<String> {
    static INTRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(argument|introduct(?:ion|ory)|preface|prefatory)\b").unwrap());
    static NOT_INTRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)translator|editor|dedicat|facsimile|title page|table of|contents|index|epigram|chapter").unwrap());
    static ANOTHERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:the\s+)?(.+?)'s?\s").unwrap());
    static OWN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(calvin|author)\b").unwrap());
    let Some(ord) = bible::ord(book) else { return Vec::new() };
    let mut first: Vec<(String, String, i64)> = Vec::new();
    for (work, node, seq) in index::all(db, "SELECT p.work_id, n.id, n.seq FROM passages p JOIN nodes n ON n.id = p.node_id WHERE p.book_ord=? AND p.kind='commentary' ORDER BY p.work_id, n.seq", [ord], |r| Ok((index::text(r, "work_id")?, index::text(r, "id")?, index::number(r, "seq")?))) {
        if first.last().is_none_or(|(w, _, _)| *w != work) {
            first.push((work, node, seq));
        }
    }
    let mut out: Vec<String> = Vec::new();
    for (work, node, seq) in first {
        let head = book_head(db, &work, &node, book);
        let books = index::one(db, "SELECT count(DISTINCT book_ord) AS n FROM passages WHERE work_id=? AND kind='commentary'", [work.as_str()], |r| index::number(r, "n")).unwrap_or(0);
        if head.is_none() && books > 4 {
            continue; // a work on many books, whose headings don't name this one
        }
        for (id, parent, heading, words) in index::all(db, "SELECT id, parent_id, heading, total_words FROM nodes WHERE work_id=?1 AND seq<?2 ORDER BY seq", rusqlite::params![work, seq], |r| Ok((index::text(r, "id")?, index::text(r, "parent_id")?, index::text(r, "heading")?, index::number(r, "total_words")?))) {
            if !(30..=10_000).contains(&words) || NOT_INTRO.is_match(&heading) {
                continue;
            }
            let anothers = ANOTHERS.captures(&heading).is_some_and(|m| !OWN.is_match(&m[1]));
            let listed = match &head {
                Some(head) => parent == *head,
                None => parent == work && INTRO.is_match(&heading) && !anothers,
            };
            if listed {
                out.push(id);
            }
        }
    }
    for node in catalog.book_intros.get(book).into_iter().flatten() {
        if !out.contains(node) && index::node(db, node).is_some() {
            out.push(node.clone());
        }
    }
    out
}

/// The Bible dictionaries' entries on a book (Smith's, then Easton's): "Romans, Epistle to
/// the", "Kings, First and Second Books of", "John, Gospel of" (not "John, First Epistle of");
/// else the one headed with the book's name alone.
fn dictionary_entries(db: &Connection, book: &'static str) -> Vec<String> {
    static BOOK_WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(books?|epistles?|gospel|prophecy|song|songs|lamentations)\b").unwrap());
    static PLURAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(books|epistles)\b").unwrap());
    let shown = bible::display(book);
    let (number, name) = match shown.split_once(' ') {
        Some((n @ ("1" | "2" | "3"), rest)) => (n.parse::<u32>().ok(), rest.to_string()),
        _ => (None, book.to_string()),
    };
    let keys: Vec<String> = match book {
        "Song of Solomon" => vec!["solomon".into(), "solomons".into()],
        "Revelation of John" => vec!["revelation".into()],
        _ => vec![name.split_whitespace().last().unwrap_or("").to_lowercase()],
    };
    let also: &[&str] = match book {
        "Acts" => &["of the apostles"],
        "Revelation of John" => &["of st. john"],
        "Lamentations" => &["of jeremiah"],
        _ => &[],
    };
    let mut out = Vec::new();
    for work in ["smith_dict", "easton"] {
        let (mut booky, mut plain) = (Vec::new(), Vec::new());
        for (id, heading) in index::all(db, "SELECT id, heading FROM nodes WHERE work_id=? AND depth=2 ORDER BY seq", [work], |r| Ok((index::text(r, "id")?, index::text(r, "heading")?))) {
            let h = heading.trim();
            let (first, rest) = if h.contains(',') { h.split_once(',').unwrap() } else { h.split_once(' ').unwrap_or((h, "")) };
            if !keys.contains(&first.to_lowercase()) {
                continue;
            }
            let rest = rest.trim();
            if h.to_lowercase() == name.to_lowercase() || h.to_lowercase() == book.to_lowercase() {
                plain.push(id);
                continue;
            }
            if rest.to_lowercase().contains("apocryph") || !(BOOK_WORDS.is_match(rest) || also.contains(&rest.to_lowercase().as_str())) {
                continue;
            }
            let lower = rest.to_lowercase();
            let said: Vec<u32> = [("first", 1), ("second", 2), ("third", 3)].into_iter().filter(|(w, _)| lower.split(|c: char| !c.is_alphabetic()).any(|x| x == *w)).map(|(_, n)| n).collect();
            if !said.is_empty() && !number.is_some_and(|n| said.contains(&n)) {
                continue;
            }
            if said.is_empty() && number.is_some() && !PLURAL.is_match(rest) {
                continue; // "John, Gospel of" isn't 1 John
            }
            booky.push(id);
        }
        if booky.is_empty() {
            out.extend(plain.into_iter().take(1));
        } else {
            out.extend(booky);
        }
    }
    out
}

/// Whether `abbr` could be the book's abbreviation: its letters in order, from the first.
fn abbreviates(abbr: &str, book: &str) -> bool {
    let name = match book.split_once(' ') {
        Some(("I" | "II" | "III" | "1" | "2" | "3", rest)) => rest,
        _ => book,
    }.to_lowercase();
    let a = abbr.to_lowercase();
    let mut letters = name.chars();
    a.chars().next() == name.chars().next() && a.chars().all(|c| letters.any(|n| n == c))
}

/// A commentator's own division of a book into sections, in order: (passage, its heading), from
/// the headings JFB puts at the start of each section ("Ro 1:1-17. Introduction.").
fn sections(db: &Connection, book: &'static str, work: &str) -> (Vec<(String, String)>, Option<String>) {
    static HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(?:[1-3] ?)?([A-Z][a-z]+)\.? (\d+:\d+(?:[-–]\d+(?::\d+)?)?)\.\s+(.{3,400}?)\s*$").unwrap());
    let Some(ord) = bible::ord(book) else { return (Vec::new(), None) };
    let first = index::one(db, "SELECT p.node_id FROM passages p JOIN nodes n ON n.id = p.node_id WHERE p.work_id=?1 AND p.book_ord=?2 AND p.kind='commentary' ORDER BY n.seq LIMIT 1", rusqlite::params![work, ord], |r| index::text(r, "node_id"));
    let Some(head) = first.and_then(|node| book_head(db, work, &node, book)) else { return (Vec::new(), None) };
    let mut out: Vec<(String, String)> = Vec::new();
    for text in index::all(db, "SELECT text FROM nodes WHERE id > ?1 AND id < ?2 ORDER BY seq", [format!("{head}."), format!("{head}/")], |r| index::text(r, "text")) {
        for m in HEAD.captures_iter(&text) {
            if !abbreviates(&m[1], book) {
                continue;
            }
            let Some(refs) = bible::parse(&format!("{} {}", bible::display(book), &m[2])) else { continue };
            let mut title = m[3].trim().to_string();
            if title.chars().count() > 100 {
                let cut: String = title.chars().take(100).collect();
                title = format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a));
            }
            if refs.len() == 1 && !out.iter().any(|(s, _)| *s == refs[0].to_string()) {
                out.push((refs[0].to_string(), title));
            }
        }
    }
    (out, Some(head))
}

/// What the library says about a Bible book as a whole: the commentaries' introductions to it,
/// the Bible dictionaries' entries on it, and JFB's division of it into sections.
pub fn introductions_to(db: &Connection, catalog: &Catalog, book: &str) -> Vec<WrittenOn> {
    let Some(book) = bible::from_display(book).or_else(|| bible::book_name(book)) else { return Vec::new() };
    let shown = bible::display(book);
    let mut out: Vec<WrittenOn> = Vec::new();
    out.extend(book_intros(db, catalog, book).iter().filter_map(|n| written(db, catalog, n, &shown, WrittenKind::Introduction)));
    out.extend(dictionary_entries(db, book).iter().filter_map(|n| written(db, catalog, n, &shown, WrittenKind::Dictionary)));
    let (found, head) = sections(db, book, "jfb");
    if let (Some(head), Some(w)) = (head, index::work(db, "jfb")) {
        for (passage, heading) in found {
            out.push(WrittenOn { place: head.clone(), work: w.id.clone(), author: cite::name(catalog, &w), citation: format!("{} on {passage}", cite::name(catalog, &w)), on: passage, text: heading, kind: WrittenKind::Section, marks: catalog.marks(&w.id) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_a_heading_names() {
        assert_eq!(book_named("Romans"), Some("Romans"));
        assert_eq!(book_named("First Peter"), Some("I Peter"));
        assert_eq!(book_named("Commentary on Romans"), Some("Romans"));
        assert_eq!(book_named("Epistle to the Ephesians"), Some("Ephesians"));
        assert_eq!(book_named("Romans 8"), Some("Romans"));
        assert_eq!(book_named("The First Book of Moses Called Genesis"), Some("Genesis"));
        assert_eq!(book_named("The Gospel According to St. Matthew"), Some("Matthew"));
        assert_eq!(book_named("Chapter 8"), None);
    }

    #[test]
    fn an_abbreviation_is_the_books_letters_in_order() {
        assert!(abbreviates("Ro", "Romans"));
        assert!(abbreviates("Php", "Philippians"));
        assert!(abbreviates("Co", "I Corinthians"));
        assert!(!abbreviates("Ga", "Romans"));
    }
}
