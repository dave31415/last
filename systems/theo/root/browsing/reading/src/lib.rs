#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod bible;
mod names;
mod ports;
mod works;
pub use bible::not_a_reference;
pub use ports::{In, Out};

use alloc::vec;
use alloc::vec::Vec;

use shared::{Answer, BrowseAnswer, BrowseLine, Library, Marks, Reader, Reply};

// Looking around the library. The library finds; it is never told who is asking, and hands back
// everything it has, each thing marked with who its work may go to. Which of them this reader is
// shown is decided here, by `Seen`, and nowhere else in this part.

/// This part remembers nothing: every answer is read from the library afresh.
#[derive(Default)]
pub struct State;
shared::stored!(struct State;);

/// What one reader may be shown.
pub(crate) struct Seen<'a> {
    reader: &'a Reader,
    /// The works kept from this reader, by where they are in the library.
    hidden: Vec<alloc::string::String>,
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
    let reply = |id, result: Result<BrowseAnswer, alloc::string::String>| Reply { id, result: result.map(Answer::Browse) };
    let out = match msg {
        In::WorksRequests(r) => Out::WorksRequestsReply(reply(r.id, works::answer(r.op, &Seen::by(&r.reader, library), library))),
        In::BibleRequests(r) => Out::BibleRequestsReply(reply(r.id, bible::answer(r.op, &Seen::by(&r.reader, library), library))),
        In::NamesRequests(r) => Out::NamesRequestsReply(reply(r.id, names::answer(r.op, &Seen::by(&r.reader, library), library))),
    };
    (state, vec![out])
}

pub(crate) fn line(place: impl Into<alloc::string::String>, title: impl Into<alloc::string::String>, detail: impl Into<alloc::string::String>) -> BrowseLine {
    BrowseLine { place: place.into(), title: title.into(), detail: detail.into() }
}
