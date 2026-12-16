#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod chapter;
mod on_passage;
mod ports;
pub use ports::{In, Out};

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use shared::{Answer, BibleBook, BibleOp, BrowseAnswer, Library, Marks, Reader, Reference, Reply};

// The text of Scripture for the Bible reader, and what the library has on a passage. The
// library finds; it is never told who is asking, and hands back everything it has, each thing
// marked with who its work may go to. Which of them this reader is shown is decided here, by
// `Seen`, and nowhere else in this part.

/// This part remembers nothing: every answer is read from the library afresh.
#[derive(Default)]
pub struct State;
shared::stored!(struct State;);

/// The longest thing typed into the reader's box that is read at all.
const LONGEST_TYPED: usize = 200;
/// The last book of the Old Testament, by its place among the sixty-six.
const LAST_OF_THE_OLD: u32 = 39;

/// What one reader may be shown.
pub(crate) struct Seen<'a> {
    reader: &'a Reader,
    /// The works kept from this reader, by where they are in the library.
    hidden: Vec<String>,
}

impl<'a> Seen<'a> {
    fn by(reader: &'a Reader, library: &dyn Library) -> Self {
        let hidden = library.works().into_iter().filter(|w| !w.marks.shown_to(reader)).map(|w| w.place).collect();
        Seen { reader, hidden }
    }
    /// May this reader be shown something marked so, from this work? Both must allow it: the
    /// marks it came with, and the work's own entry in the library.
    pub(crate) fn may_see(&self, marks: &Marks, work: &str) -> bool {
        marks.shown_to(self.reader) && !self.hidden.iter().any(|h| h == work)
    }
}

pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(r) = msg;
    let result = answer(r.op, &Seen::by(&r.reader, library), library).map(Answer::Browse);
    (state, vec![Out::RequestsReply(Reply { id: r.id, result })])
}

fn answer(op: BibleOp, seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    match op {
        BibleOp::BookNames => {
            let (aliases, full) = library.book_spellings();
            Ok(BrowseAnswer::BookNames { aliases, full })
        }
        BibleOp::Outline { bible } => {
            known(&bible, library)?;
            let books = library.bible_outline(&bible).into_iter().filter_map(|(name, verses)| {
                let number = library.book_number(&name)?;
                Some(BibleBook { name, number, old_testament: number <= LAST_OF_THE_OLD, verses })
            });
            Ok(BrowseAnswer::BibleOutline(books.collect()))
        }
        BibleOp::Chapter { reference, bible } => {
            known(&bible, library)?;
            chapter::chapter(&reference, &bible, library).map(BrowseAnswer::Chapter)
        }
        BibleOp::Understand { typed, bible: _ } => {
            let text: String = typed.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST_TYPED).collect();
            if text.is_empty() {
                return Err("Type a reference, such as John 3:16".to_string());
            }
            let (reference, guessed) = library.typed_reference(&text).ok_or_else(|| not_a_reference(&text))?;
            Ok(BrowseAnswer::Understood { reference, guessed })
        }
        BibleOp::WrittenOn { reference } => on_passage::written_on(&library.references(&reference)?, seen, library),
        BibleOp::Standards { reference } => on_passage::standards(&library.references(&reference)?, seen, library),
        BibleOp::CitedBy { reference, kind, shelves, per_work } => on_passage::cited_by(&passage(&reference, library)?, &kind, &shelves, per_work, seen, library),
        BibleOp::Proofs { place, bible } => {
            known(&bible, library)?;
            on_passage::proofs(&place, &bible, seen, library)
        }
    }
}

/// A Bible the library does not have is refused by name.
fn known(bible: &str, library: &dyn Library) -> Result<(), String> {
    if library.bibles().iter().any(|b| b.id == bible) { Ok(()) } else { Err(format!("Unknown version: {bible}")) }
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
