// Words every part of conversations uses.

use alloc::string::String;
use alloc::vec::Vec;

use crate::ReaderId;

/// A chat open in a browser. Made from random bytes when the chat is opened.
pub type ChatId = String;

/// A conversation, kept after its chats are closed. It takes the name of the chat that began it.
pub type ConversationId = String;

/// The reader's answer settings in words, as shown under each answer: (name, value) pairs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settings(pub Vec<(String, String)>);

/// What a question put to the agent is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskKind {
    /// An ordinary question.
    Answer,
    /// A more thorough answer to a question already answered.
    Deeper,
    /// An earlier question asked again only to rebuild a chat, before a fresh answer.
    Restore,
    /// A question answered again without reusing anything kept from before.
    Fresh,
}

/// How an answer ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Finished,
    /// The reader pressed stop.
    Stopped,
    /// It ended without any words.
    Empty,
    Failed(String),
}

/// How much of an answer came from answers kept before, which cost nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reused {
    None,
    Some,
    All,
}

/// One lookup the agent made, as the reader sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lookup {
    /// A plain label: "Searching for ...", "Reading Calvin on Romans 8".
    pub label: String,
    /// What was asked for, for the details view.
    pub detail: String,
}

/// A passage of the library an answer read or cited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassageRead {
    /// Where it is in the library.
    pub place: String,
    /// Its short citation.
    pub citation: String,
}

/// Where the time of one answer went.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Timing {
    pub total_ms: u64,
    /// Waking the agent.
    pub start_ms: u64,
    pub model_ms: Option<u64>,
    pub lookups_ms: u64,
    pub steps: u32,
    pub lookups: u32,
}

/// One answer that has ended, with everything needed to show it again later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishedAnswer {
    pub reader: ReaderId,
    pub conversation: ConversationId,
    pub asked_at: u64,
    pub kind: AskKind,
    /// The question as the reader asked it. For a go-deeper answer, the question it goes deeper on.
    pub question: String,
    /// The answer with its sources linked to the passages.
    pub answer: String,
    pub lookups: Vec<Lookup>,
    pub read: Vec<PassageRead>,
    pub settings: Settings,
    pub timing: Timing,
    pub cost_micros: Option<u64>,
    pub reused: Reused,
    pub outcome: Outcome,
}

/// One question of a saved conversation with everything kept about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub question: String,
    pub asked_at: u64,
    pub answer: String,
    /// The go-deeper answer, if one was asked for.
    pub extended: Option<String>,
    /// The short version, if one was written and kept.
    pub short: Option<String>,
    pub lookups: Vec<Lookup>,
    pub read: Vec<PassageRead>,
    pub settings: Settings,
    pub timing: Option<Timing>,
    pub cost_micros: Option<u64>,
    pub outcome: Outcome,
}

/// A saved conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub id: ConversationId,
    pub title: String,
    pub started: u64,
    pub turns: Vec<Turn>,
}

/// A name for a new chat or link, from random bytes made outside: 32 lowercase hex characters.
/// None if fewer than 16 bytes were given.
pub fn name_from(random: &[u8]) -> Option<String> {
    if random.len() < 16 {
        return None;
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(32);
    for b in &random[..16] {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 15) as usize] as char);
    }
    Some(out)
}
