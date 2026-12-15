// What crosses the outermost border: the AI agent, the small AI model, the password hasher.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{ChatId, ConversationId, Reader, ReaderId, Reused, Settings};

/// An instruction to the AI agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentCommand {
    /// Answer this question in this chat. The first question of a chat wakes the agent.
    Ask {
        chat: ChatId,
        conversation: ConversationId,
        /// The conversation has earlier questions the agent should take up from.
        continues: bool,
        /// Whose chat it is; a reader who is not the owner does not see every work.
        reader: Reader,
        settings: Settings,
        question: String,
        /// Reuse nothing kept from before.
        fresh: bool,
    },
    Stop { chat: ChatId },
    /// Rest until the next question; the conversation is taken up again from what was kept.
    Sleep { chat: ChatId },
    /// Forget a conversation entirely.
    Forget { conversation: ConversationId },
}

/// A report from the AI agent, stamped with the time outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentEvent {
    pub chat: ChatId,
    pub now_ms: u64,
    pub report: AgentReport,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentReport {
    /// Some words of the answer, as they are written.
    Words(String),
    /// A finished paragraph or more of the agent's own words.
    Said(String),
    /// A lookup in the library has begun.
    LookupBegun { lookup: u64, command: String },
    /// The lookup's result.
    LookupDone { lookup: u64, output: String },
    /// The agent has finished this question, or failed.
    Finished { cost_micros: Option<u64>, model_ms: Option<u64>, steps: u32, reused: Reused, error: Option<String> },
}

/// What a piece of writing from the small AI model is for. It decides how the cost is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WritingKind {
    ShortVersion,
    ChapterSummary,
    Explanation,
    Introduction,
    FindPassage,
}

/// A piece of writing wanted from a small AI model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WritingRequest {
    pub id: u64,
    pub now: u64,
    /// The reader it is for; none when the owner has it written ahead of time.
    pub reader: Option<ReaderId>,
    pub kind: WritingKind,
    pub instructions: String,
    /// The passages to write from.
    pub passages: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WritingResult {
    pub id: u64,
    pub result: Result<Written, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub text: String,
    pub cost_micros: u64,
    /// Which model wrote it.
    pub model: String,
}

/// A note that a small AI model wrote something for a reader, and what it cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageReport {
    pub at: u64,
    pub reader: Option<ReaderId>,
    pub kind: WritingKind,
    pub cost_micros: u64,
}

/// A password to be hashed, or a password and a stored hash to be compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasherRequest {
    pub id: u64,
    pub op: HasherOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HasherOp {
    Hash { password: String, salt: Vec<u8> },
    Verify { password: String, hash: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasherAnswer {
    pub id: u64,
    pub result: HasherResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HasherResult {
    Hash(String),
    Matches(bool),
}
