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
    /// The reader's name, as the owner will see it.
    pub name: String,
    pub op: FeedbackOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackOp {
    Message(String),
    /// A note on one answer. The question and answer are copied here as the reader saw them.
    Note { conversation: Option<ConversationId>, question: String, answer: String, good: Option<bool>, text: String },
    Mine,
    /// The owner only.
    All,
    /// The owner only.
    MarkDealtWith { entry: u64, dealt_with: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackAnswer {
    /// The entry's number.
    Kept(u64),
    Entries(Vec<FeedbackEntry>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackEntry {
    pub entry: u64,
    pub at: u64,
    pub reader: ReaderId,
    pub name: String,
    pub question: String,
    pub answer: String,
    pub good: Option<bool>,
    pub text: String,
    pub dealt_with: bool,
}
