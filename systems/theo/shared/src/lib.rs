#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

// Message types shared by the parts of Theo.
//
// One file per box, so that parts written at the same time do not collide:
//   conversation.rs  words every part of conversations uses (a chat, a conversation, a turn)
//   outside.rs       what crosses the outermost border to the AI agent, the small model, the hasher
//   answering.rs, saved.rs, links.rs, short_versions.rs, feedback.rs   the parts of conversations
//   bible_reader.rs, browsing.rs, readers.rs                           the other three boxes
//   library.rs       the library: reference data, and what a part may look up in it
//   reader_wording.rs  the original's fixed wording about a reader, which the settings choose among
//   stored.rs        how a part's state is kept as bytes and brought back (written by the tool)
//
// Conventions (the same as in systems/readers):
// - Every request from outside carries `id`, which the reply repeats so the two can be matched,
//   and `now`, the time in seconds, stamped on it outside. No part reads a clock.
// - A request that needs randomness carries `random` bytes made outside.
// - Who the reader is has been decided outside, and is carried as `Reader`.
// - Money is in millionths of a dollar (`cost_micros`), time taken in milliseconds.

use alloc::string::String;

mod answering;
mod bible_reader;
mod browsing;
mod conversation;
mod feedback;
mod library;
mod links;
mod outside;
mod people;
mod readers;
mod readers_text;
/// The fixed wording a reader's settings choose among (copied from the original; see the file).
pub mod reader_wording;
mod saved;
mod short_versions;
pub mod stored;
pub use answering::*;
pub use bible_reader::*;
pub use browsing::*;
pub use conversation::*;
pub use feedback::*;
pub use library::*;
pub use links::*;
pub use outside::*;
pub use people::*;
pub use readers::*;
pub use readers_text::*;
pub use saved::*;
pub use short_versions::*;
pub use stored::Stored;

pub const DAY: u64 = 86_400;

pub type ReaderId = u64;

/// Who is asking. Decided outside, from the sign-in token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader {
    pub id: ReaderId,
    /// The one person who runs this copy of Theo, and may see every work.
    pub owner: bool,
}
crate::stored!(struct Reader { id, owner });

/// The reply to any request from outside. `Err` is the sentence the person is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub id: u64,
    pub result: Result<Answer, String>,
}

/// What a successful reply carries: one variant per box, each defined in that box's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Done,
    Asking(AskAnswer),
    Saved(SavedAnswer),
    Link(LinkAnswer),
    Summary(SummaryAnswer),
    Feedback(FeedbackAnswer),
    Study(StudyAnswer),
    Browse(BrowseAnswer),
    /// A limit the owner sets, as the part that keeps and enforces it says it stands.
    Limit(LimitValue),
}
crate::stored!(enum Answer { Done, Asking(a), Saved(a), Link(a), Summary(a), Feedback(a), Study(a), Browse(a), Limit(a) });
