#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use shared::{Answer, BibleOp, BrowseAnswer, BrowseLine, Library, NameKind, Reader, Reference, Reply, Sight};

// The text of Scripture for the Bible reader. Finding things is the library's work; what is
// here is which lookup a request means, whose eyes it is made for, and what is said when
// nothing is found.

/// The longest thing typed into the reader's box that is read at all.
const LONGEST_TYPED: usize = 200;

/// Remembers nothing.
#[derive(Default)]
pub struct State;

pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(request) = msg;
    let result = answer(&request.op, &request.reader, library).map(Answer::Browse);
    (state, alloc::vec![Out::RequestsReply(Reply { id: request.id, result })])
}

fn answer(op: &BibleOp, reader: &Reader, library: &dyn Library) -> Result<BrowseAnswer, String> {
    match op {
        BibleOp::BookNames => Ok(lines(library.book_names(), |(name, book)| line(name, book, String::new()))),
        BibleOp::Outline { bible } => {
            let books = library.bible_outline(bible);
            if books.is_empty() {
                return Err(format!("Unknown version: {bible}"));
            }
            // One line a book; its detail is the number of verses in each chapter, in order.
            Ok(lines(books, |(book, chapters)| {
                let counts: Vec<String> = chapters.iter().map(|n| n.to_string()).collect();
                line(book.clone(), book, counts.join(" "))
            }))
        }
        BibleOp::Chapter { reference, bible } => {
            let named = passage(reference, library)?;
            // The whole of the chapter the reference starts in, whatever verses it names.
            let chapter = named.from.0;
            let title = format!("{} {}", named.book, chapter);
            let whole = Reference { book: named.book, from: (chapter, 0), to: (chapter, 0), written: title.clone() };
            let verses = library.verses(&whole, bible);
            if verses.is_empty() {
                return Err(format!("{title} isn't in this Bible"));
            }
            Ok(lines(verses, |v| line(v.reference, title.clone(), v.text)))
        }
        BibleOp::Understand { typed, bible: _ } => {
            let text: String = typed.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST_TYPED).collect();
            if text.is_empty() {
                return Err("Type a reference, such as John 3:16".to_string());
            }
            match library.understand(&text) {
                Some(reference) => Ok(BrowseAnswer::GoTo(reference.written)),
                None => Err(not_a_reference(&text)),
            }
        }
        BibleOp::WrittenOn { reference } => {
            let on = passage(reference, library)?;
            // Only what this reader may see; and only where it is, never its text.
            let found = library.written_on(&on, Sight::of(reader.owner));
            Ok(lines(found, |w| line(w.place, w.citation, w.on)))
        }
        BibleOp::NamesIn { reference } => {
            let on = passage(reference, library)?;
            let named = library.names_in(&on).into_iter().filter(|n| n.kind != NameKind::Event);
            Ok(lines(named, |n| {
                let kind = if n.kind == NameKind::Person { "person" } else { "place" };
                line(n.name, n.title, kind.to_string())
            }))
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

fn line(place: String, title: String, detail: String) -> BrowseLine {
    BrowseLine { place, title, detail }
}

fn lines<T>(found: impl IntoIterator<Item = T>, show: impl FnMut(T) -> BrowseLine) -> BrowseAnswer {
    BrowseAnswer::Lines(found.into_iter().map(show).collect())
}
