// The text of Scripture for the Bible reader, and what the library has on a passage.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use shared::{BibleChapter, BibleOp, BrowseAnswer, ChapterVerse, CitedWork, Library, Reference, WrittenKind};

use crate::{line, Seen};

/// The longest thing typed into the reader's box that is read at all.
const LONGEST_TYPED: usize = 200;
/// How many of the places where one work cites a passage are shown: never fewer, never more.
const FEWEST_PLACES: u32 = 1;
const MOST_PLACES: u32 = 50;

pub(crate) fn answer(op: BibleOp, seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    match op {
        BibleOp::BookNames => Ok(BrowseAnswer::Lines(library.book_names().into_iter().map(|(name, book)| line(name, book, "")).collect())),
        BibleOp::Outline { bible } => {
            let books = library.bible_outline(&bible);
            if books.is_empty() {
                return Err(format!("Unknown version: {bible}"));
            }
            // One line a book; its detail is the number of verses in each chapter, in order.
            Ok(BrowseAnswer::Lines(books.into_iter().map(|(book, chapters)| {
                let counts: Vec<String> = chapters.iter().map(|n| n.to_string()).collect();
                line(book.clone(), book, counts.join(" "))
            }).collect()))
        }
        BibleOp::Chapter { reference, bible } => {
            let named = passage(&reference, library)?;
            // The whole of the chapter the reference starts in, whatever verses it names.
            let title = format!("{} {}", named.book, named.from.0);
            let whole = Reference { book: named.book, from: (named.from.0, 0), to: (named.from.0, 0), written: title.clone() };
            let found = library.verses(&whole, &bible);
            if found.is_empty() {
                return Err(format!("{title} isn't in this Bible"));
            }
            // The verses the reference names are marked; a reference to a whole chapter names none.
            let chapter = whole.from.0;
            let asked = (named.from.0 * 1000 + named.from.1, named.to.0 * 1000 + named.to.1);
            let is_named = |verse: u32| named.from.1 != 0 && (asked.0..=asked.1).contains(&(chapter * 1000 + verse));
            let mut verses: Vec<ChapterVerse> = found.into_iter().map(|v| ChapterVerse { number: v.verse, named: is_named(v.verse), text: v.text, from: None }).collect();
            // A verse this Bible leaves out is shown from the Bible that has it, and says so.
            if let Some(other) = library.fills_gaps_from(&bible) {
                for v in library.verses(&whole, &other) {
                    if !verses.iter().any(|have| have.number == v.verse) {
                        verses.push(ChapterVerse { number: v.verse, named: is_named(v.verse), text: v.text, from: Some(other.clone()) });
                    }
                }
                verses.sort_by_key(|v| v.number);
            }
            let (previous, next) = neighbours(&library.bible_outline(&bible), &whole.book, chapter);
            Ok(BrowseAnswer::Chapter(BibleChapter { reference: named.written, book: whole.book, chapter, verses, previous, next }))
        }
        BibleOp::Understand { typed, bible: _ } => {
            let text: String = typed.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST_TYPED).collect();
            if text.is_empty() {
                return Err("Type a reference, such as John 3:16".to_string());
            }
            library.understand(&text).map(|r| BrowseAnswer::GoTo(r.written)).ok_or_else(|| not_a_reference(&text))
        }
        BibleOp::WrittenOn { reference } => {
            let on = passage(&reference, library)?;
            // Commentary and sermons from works this reader may see; where each is, never its text.
            let found = library.written_on(&on).into_iter().filter(|w| matches!(w.kind, WrittenKind::Commentary | WrittenKind::Sermon) && seen.may_see(&w.marks, &w.work));
            Ok(BrowseAnswer::Lines(found.map(|w| line(w.place, w.citation, w.on)).collect()))
        }
        BibleOp::CitedBy { reference, kind, shelves, per_work } => {
            let (proofs, prose) = match kind.as_str() {
                "proof" => (true, false),
                "text" => (false, true),
                "all" => (true, true),
                _ => return Err("kind is proof, text or all".to_string()),
            };
            let on = passage(&reference, library)?;
            // A shelf asked for takes the shelves under it with it: "standards" has "standards/church_order".
            let on_shelf = |w: &CitedWork| shelves.is_empty() || shelves.iter().any(|s| w.shelf == *s || w.shelf.strip_prefix(s.as_str()).is_some_and(|rest| rest.starts_with('/')));
            let found = library.cited_by(&on, proofs, prose, per_work.clamp(FEWEST_PLACES, MOST_PLACES)).into_iter();
            Ok(BrowseAnswer::Cited(found.filter(|w| seen.may_see(&w.marks, &w.work) && on_shelf(w)).collect()))
        }
    }
}

/// The chapters before and after one, in a Bible's own order of books and chapters: the last
/// chapter of the book before, the first of the book after. None at either end.
fn neighbours(books: &[(String, Vec<u32>)], book: &str, chapter: u32) -> (Option<String>, Option<String>) {
    let Some(at) = books.iter().position(|(name, _)| name == book) else { return (None, None) };
    let named = |i: usize, c: u32| format!("{} {c}", books[i].0);
    let previous = if chapter > 1 {
        Some(named(at, chapter - 1))
    } else {
        at.checked_sub(1).filter(|i| !books[*i].1.is_empty()).map(|i| named(i, books[i].1.len() as u32))
    };
    let next = if (chapter as usize) < books[at].1.len() {
        Some(named(at, chapter + 1))
    } else {
        (at + 1 < books.len()).then(|| named(at + 1, 1))
    };
    (previous, next)
}

/// What the reader is told when what they typed is not a reference. It was not looked for by
/// description here: the passage finder does that, and the browser may send it there next.
pub fn not_a_reference(typed: &str) -> String {
    format!("\u{201c}{typed}\u{201d} isn't a Bible reference. The passage finder can look for it by description.")
}

/// A reference that came with a request, or the refusal when it names no real passage.
fn passage(reference: &str, library: &dyn Library) -> Result<Reference, String> {
    library.understand(reference.trim()).ok_or_else(|| format!("Not a Bible reference: \u{201c}{}\u{201d}", reference.trim()))
}
