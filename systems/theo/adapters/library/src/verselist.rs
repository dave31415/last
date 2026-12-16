// The verses that name a person or a place, or tell an event: grouped by book with verses in a
// row joined ("13:1–3"; a run may cross a chapter, "13:52–14:2"), the span they cover, and the
// first few in full. Ported from the original's `st/index/verselist.py`, rule for rule.
//
// A verse is (the book's place in the canon, chapter, verse), as the index keeps it.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::Connection;
use shared::{BookVerses, QuotedVerse, Reference, VerseList};

use crate::bible::{self, Ref};
use crate::catalog::Catalog;
use crate::index::{self, number, text};

pub type V = (u32, u32, u32);
/// (book, chapter) -> the chapter's last verse.
pub type Lengths = BTreeMap<(u32, u32), u32>;

/// How many verses a page shows in full; the rest are listed as references.
const SHOWN: usize = 30;
/// The Bible whose chapters say where one ends and the next begins.
const COUNTED_IN: &str = "kjv";

/// The book's name as a heading: "Psalms", not "Psalm".
pub fn book_name(ord: u32) -> String {
    match bible::book_at(ord) {
        Some("Psalms") => "Psalms".to_string(),
        Some(book) => bible::display(book),
        None => String::new(),
    }
}

/// "Acts 16:12", "Psalm 23:1".
pub fn ref_text(v: V) -> String {
    format!("{} {}:{}", bible::book_at(v.0).map(bible::display).unwrap_or_default(), v.1, v.2)
}

/// The last verse of each chapter of these books.
pub fn lengths(db: &Connection, books: impl IntoIterator<Item = u32>) -> Lengths {
    let mut out = Lengths::new();
    for b in books.into_iter().collect::<BTreeSet<u32>>() {
        for (c, n) in index::all(db, "SELECT chapter, MAX(verse) AS last FROM verses WHERE version=?1 AND book_ord=?2 GROUP BY chapter", rusqlite::params![COUNTED_IN, b], |r| Ok((number(r, "chapter")? as u32, number(r, "last")? as u32))) {
            out.insert((b, c), n);
        }
    }
    out
}

/// Runs of verses in a row, as (first, last). The last verse of a chapter runs on into the
/// first of the next.
pub fn runs(verses: &[V], lengths: &Lengths) -> Vec<(V, V)> {
    let mut out: Vec<(V, V)> = Vec::new();
    for v in verses.iter().copied().collect::<BTreeSet<V>>() {
        if let Some((_, last)) = out.last_mut() {
            let (b, c, n) = *last;
            if v == (b, c, n + 1) || (v == (b, c + 1, 1) && lengths.get(&(b, c)) == Some(&n)) {
                *last = v;
                continue;
            }
        }
        out.push((v, v));
    }
    out
}

/// "13:1", "13:1–3" or "13:52–14:2" (without the book).
pub fn run_text(first: V, last: V) -> String {
    if first == last {
        format!("{}:{}", first.1, first.2)
    } else if first.1 == last.1 {
        format!("{}:{}–{}", first.1, first.2, last.2)
    } else {
        format!("{}:{}–{}:{}", first.1, first.2, last.1, last.2)
    }
}

/// The verses by book, in the order of the canon.
pub fn by_book(verses: &[V], lengths: &Lengths) -> Vec<BookVerses> {
    let mut books: BTreeMap<u32, BookVerses> = BTreeMap::new();
    for (first, last) in runs(verses, lengths) {
        books.entry(first.0).or_insert_with(|| BookVerses { book: book_name(first.0), runs: Vec::new(), count: 0 }).runs.push(run_text(first, last));
    }
    for v in verses.iter().collect::<BTreeSet<_>>() {
        if let Some(b) = books.get_mut(&v.0) {
            b.count += 1;
        }
    }
    books.into_values().collect()
}

/// The chapters the verses run from and to: "Acts 4 – Colossians 4", "Acts 4–13" or "Acts 16".
pub fn span(verses: &[V]) -> String {
    let (Some(a), Some(z)) = (verses.iter().min(), verses.iter().max()) else { return String::new() };
    if a.0 == z.0 {
        return format!("{} {}{}", book_name(a.0), a.1, if z.1 != a.1 { format!("–{}", z.1) } else { String::new() });
    }
    format!("{} {} – {} {}", book_name(a.0), a.1, book_name(z.0), z.1)
}

/// The verses' text in one Bible; empty where that Bible lacks one.
fn texts(db: &Connection, catalog: &Catalog, verses: &[V], named: &str) -> Vec<QuotedVerse> {
    let version = catalog.bible(named).unwrap_or_default();
    verses.iter().map(|&(b, c, n)| {
        let found = index::one(db, "SELECT text FROM verses WHERE version=?1 AND book_ord=?2 AND chapter=?3 AND verse=?4", rusqlite::params![version, b, c, n], |r| text(r, "text"));
        QuotedVerse { reference: ref_text((b, c, n)), book: book_name(b), text: found.unwrap_or_default() }
    }).collect()
}

/// A page's verses: how many and their span, every verse grouped by book, and the first few in
/// full. Not `listed` (God, Jesus, the Holy Spirit: most of the Bible), only the count and span.
pub fn listing(db: &Connection, catalog: &Catalog, verses: &[V], named: &str, listed: bool) -> VerseList {
    let verses: Vec<V> = verses.iter().copied().collect::<BTreeSet<V>>().into_iter().collect();
    let mut out = VerseList { count: verses.len() as u32, span: span(&verses), listed, groups: Vec::new(), shown: Vec::new() };
    if listed {
        out.groups = by_book(&verses, &lengths(db, verses.iter().map(|v| v.0)));
        out.shown = texts(db, catalog, &verses[..verses.len().min(SHOWN)], named);
    }
    out
}

/// The verses of one of the name tables for one name, in order.
pub fn verses_of(db: &Connection, table: &str, column: &str, id: &str) -> Vec<V> {
    let sql = format!("SELECT book_ord, chapter, verse FROM {table} WHERE {column}=? ORDER BY book_ord, chapter, verse");
    index::all(db, &sql, [id], |r| Ok((number(r, "book_ord")? as u32, number(r, "chapter")? as u32, number(r, "verse")? as u32)))
}

/// A passage as the name tables are asked for it: (book, chapter, first verse, last verse) for
/// each chapter it covers. No verse given means the whole chapter.
pub fn ranges(book: u32, ch1: u32, v1: Option<u32>, ch2: u32, v2: Option<u32>) -> Vec<(u32, u32, u32, u32)> {
    let (v1, v2) = (v1.filter(|v| *v != 0), v2.filter(|v| *v != 0));
    (ch1..=ch2).map(|ch| {
        let lo = if ch == ch1 { v1.unwrap_or(0) } else { 0 };
        let mut hi = if ch == ch2 { v2.unwrap_or(999) } else { 999 };
        if let (Some(v1), None, true) = (v1, v2, ch1 == ch2) {
            hi = v1;
        }
        (book, ch, lo, hi)
    }).collect()
}

pub fn ranges_of(reference: &Reference) -> Vec<(u32, u32, u32, u32)> {
    let Some(ord) = bible::from_display(&reference.book).and_then(bible::ord) else { return Vec::new() };
    ranges(ord, reference.from.0, Some(reference.from.1), reference.to.0, Some(reference.to.1))
}

pub fn ranges_of_ref(r: &Ref) -> Vec<(u32, u32, u32, u32)> {
    bible::ord(r.book).map(|ord| ranges(ord, r.ch1, r.v1, r.ch2, r.v2)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verses_in_a_row_are_joined_even_across_a_chapter() {
        let lengths: Lengths = [((44, 13), 52)].into_iter().collect();
        let acts = [(44, 13, 1), (44, 13, 2), (44, 13, 3), (44, 13, 52), (44, 14, 1), (44, 14, 2), (44, 16, 12), (51, 4, 10)];
        let books = by_book(&acts, &lengths);
        assert_eq!(books[0], BookVerses { book: "Acts".into(), runs: vec!["13:1–3".into(), "13:52–14:2".into(), "16:12".into()], count: 7 });
        assert_eq!(books[1].book, "Colossians");
        assert_eq!(span(&acts), "Acts 13 – Colossians 4");
        assert_eq!(span(&acts[..7]), "Acts 13–16");
        assert_eq!(span(&acts[6..7]), "Acts 16");
        // Without the chapter's length, the end of one chapter does not run into the next.
        assert_eq!(by_book(&acts[3..5], &Lengths::new())[0].runs, ["13:52", "14:1"]);
        assert_eq!((book_name(19), ref_text((19, 23, 1))), ("Psalms".to_string(), "Psalm 23:1".to_string()));
    }

    #[test]
    fn a_passage_is_asked_for_chapter_by_chapter() {
        assert_eq!(ranges(44, 16, None, 16, None), [(44, 16, 0, 999)]);
        assert_eq!(ranges(44, 16, Some(6), 16, Some(12)), [(44, 16, 6, 12)]);
        assert_eq!(ranges(44, 16, Some(6), 16, None), [(44, 16, 6, 6)]);
        assert_eq!(ranges(44, 15, Some(36), 17, Some(4)), [(44, 15, 36, 999), (44, 16, 0, 999), (44, 17, 0, 4)]);
    }
}
