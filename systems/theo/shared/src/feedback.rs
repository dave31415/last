// feedback.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{ConversationId, Reader, ReaderId};

/// A message for the owner, a note on one answer, or a request to see feedback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    /// The reader's name and username, as the owner will see them.
    pub name: String,
    pub username: String,
    pub op: FeedbackOp,
}

/// What an entry is about. A note on an answer is always `Answer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackKind {
    Suggestion,
    Feature,
    Problem,
    Content,
    Other,
    Answer,
}
crate::stored!(enum FeedbackKind { Suggestion, Feature, Problem, Content, Other, Answer });

/// The answer a reader was looking at, copied as they saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerSeen {
    pub conversation: Option<ConversationId>,
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackOp {
    /// A general message. `kind` is never `Answer` here; treat `Answer` as `Other`.
    /// `about`: the answer the reader had open when they wrote, if any.
    Message { kind: FeedbackKind, text: String, about: Option<AnswerSeen> },
    /// A note on one answer: how useful it was, 1 (not useful) to 5 (very useful), a comment, or
    /// both. A rating outside 1 to 5 counts as no rating.
    Note { about: AnswerSeen, rating: Option<u8>, text: String },
    /// Everything this reader sent, newest first.
    Mine,
    /// This reader's own notes on one question, oldest first; within one conversation if named.
    OnAnswer { question: String, conversation: Option<ConversationId> },
    /// The owner only: everyone's entries of the last `days` days (none: 365), newest first;
    /// `open_only` leaves out those already dealt with.
    All { days: Option<u32>, open_only: bool },
    /// The owner only.
    MarkDealtWith { entry: u64, dealt_with: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackAnswer {
    /// The entry's number.
    Kept(u64),
    Entries(Vec<FeedbackEntry>),
}
crate::stored!(enum FeedbackAnswer { Kept(a), Entries(a) });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackEntry {
    pub entry: u64,
    pub at: u64,
    pub reader: ReaderId,
    pub name: String,
    pub username: String,
    pub kind: FeedbackKind,
    pub conversation: Option<ConversationId>,
    pub question: String,
    pub answer: String,
    pub rating: Option<u8>,
    pub text: String,
    pub dealt_with: bool,
}
crate::stored!(struct FeedbackEntry {
    entry, at, reader, name, username, kind, conversation, question, answer, rating, text, dealt_with,
});
