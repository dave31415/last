#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod glossary;
mod listing;
mod ports;
pub use ports::{In, Out};

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use shared::{quoted, Answer, BrowseAnswer, Library, Marks, Reader, Reply, ShelfName, WorksOp};

// The books on the shelves. The library finds; it is never told who is asking, and hands back
// everything it has, each thing marked with who its work may go to. Which of them this reader
// is shown is decided here, by `Seen`, and nowhere else in this part.

/// This part remembers nothing: every answer is read from the library afresh.
#[derive(Default)]
pub struct State;
shared::stored!(struct State;);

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

fn answer(op: WorksOp, seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    match op {
        WorksOp::Shelves => Ok(BrowseAnswer::Shelves(library.shelves().into_iter().map(|s| ShelfName { id: s.id, name: s.wording }).collect())),
        WorksOp::Library => Ok(BrowseAnswer::Library(listing::listing(seen, library))),
        // A work this reader may not see is the same to them as one that does not exist.
        WorksOp::Passage { place, piece } => match library.page(&place, piece) {
            Some(found) if seen.may_see(&found.marks, &found.work) => Ok(BrowseAnswer::Passage(found.page)),
            _ => Err(format!("No such passage: {place}")),
        },
        WorksOp::GlossaryTerms => Ok(BrowseAnswer::Glossary { terms: glossary::terms(seen, library), groups: library.glossary_groups() }),
        WorksOp::GlossaryEntry { term } => {
            let found = glossary::terms(seen, library).into_iter().find(|t| t.id == term);
            found.map(BrowseAnswer::Term).ok_or_else(|| format!("No glossary term {}", quoted(&term)))
        }
    }
}
