// The text of Scripture for the Bible reader, and what the library has on a passage.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use shared::{BibleOp, BrowseAnswer, Library, NameKind, Reference, WrittenKind};

use crate::{line, Seen};

/// The longest thing typed into the reader's box that is read at all.
const LONGEST_TYPED: usize = 200;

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
            let verses = library.verses(&whole, &bible);
            if verses.is_empty() {
                return Err(format!("{title} isn't in this Bible"));
            }
            Ok(BrowseAnswer::Lines(verses.into_iter().map(|v| line(v.reference, title.clone(), v.text)).collect()))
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
        BibleOp::NamesIn { reference } => {
            let on = passage(&reference, library)?;
            let named = library.names_in(&on).into_iter().filter(|n| n.kind != NameKind::Event);
            Ok(BrowseAnswer::Lines(named.map(|n| line(n.name, n.title, if n.kind == NameKind::Person { "person" } else { "place" })).collect()))
        }
    }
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
