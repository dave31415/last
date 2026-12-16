// saved: record, search, export.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{ChatId, Conversation, ConversationId, Reader, ReaderId, Settings};

/// A request about a reader's saved conversations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: SavedOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedOp {
    List,
    Open { conversation: ConversationId },
    /// Continue it in a new chat, named from `random`.
    Continue { conversation: ConversationId, random: Vec<u8>, settings: Settings },
    Delete { conversation: ConversationId },
    /// The owner only: the books that answers wished the library had.
    WishedBooks,
}

/// A word or phrase to find in a reader's own saved conversations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub words: String,
    pub questions_only: bool,
    /// Only conversations started at or after this time.
    pub from: Option<u64>,
    /// Only conversations started before this time.
    pub to: Option<u64>,
}
crate::stored!(struct SearchRequest { id, now, reader, words, questions_only, from, to });

/// A request for a document of one answer or of a whole conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub conversation: ConversationId,
    /// The answer to this question (its latest asking), or, when none is named, the last answer.
    pub question: Option<String>,
    /// The whole conversation that answer is in.
    pub whole: bool,
    /// Use that answer's go-deeper version, if it has one.
    pub extended: bool,
    pub form: DocumentForm,
    /// The site's address as the owner set it (`https://theo.example`), for the document's byline;
    /// empty when none is set. Brought by the door from the owner's settings, as the original's
    /// export reads it from them.
    pub site: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentForm {
    /// Text to download.
    Markdown,
    /// The pieces of a page for the browser to print.
    Print,
}
crate::stored!(enum DocumentForm { Markdown, Print });

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedAnswer {
    List(Vec<ConversationLine>),
    Conversation(Conversation),
    /// The chat opened to continue a conversation.
    Chat(ChatId),
    Found(Vec<SearchMatch>),
    Document { filename: String, text: String },
    WishedBooks(Vec<String>),
}
crate::stored!(enum SavedAnswer {
    List(a), Conversation(a), Chat(a), Found(a), Document { filename, text }, WishedBooks(a),
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationLine {
    pub id: ConversationId,
    pub title: String,
    pub started: u64,
}
crate::stored!(struct ConversationLine { id, title, started });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub conversation: ConversationId,
    pub title: String,
    pub started: u64,
    /// Which question (from 0) the conversation should open at.
    pub turn: u32,
    pub question: String,
    /// A few words around the match, with the match marked.
    pub snippet: String,
    /// The words that matched, in small letters, each once and in order: those marked in the
    /// snippet and those found in the question.
    pub marks: Vec<String>,
}
crate::stored!(struct SearchMatch { conversation, title, started, turn, question, snippet, marks });

/// A request for questions and answers on behalf of a named reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnsRequest {
    pub id: u64,
    pub reader: Reader,
    pub wanted: TurnsWanted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnsWanted {
    /// One conversation, up to and including question `up_to` (from 0), or all of it.
    One { conversation: ConversationId, up_to: Option<u32> },
    /// Every conversation of this reader.
    All,
}

/// The conversations asked for, or a refusal if one is not that reader's or is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnsReply {
    pub id: u64,
    pub result: Result<Vec<Conversation>, String>,
}

/// The news that a conversation was deleted. It carries none of its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationRemoved {
    pub conversation: ConversationId,
    /// When it was deleted.
    pub at: u64,
}

/// A short version of one answer, to be kept with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortVersion {
    pub reader: ReaderId,
    pub conversation: ConversationId,
    pub question: String,
    pub text: String,
    /// Citations in the short version that the original did not have.
    pub unknown_citations: Vec<String>,
}
crate::stored!(struct ShortVersion { reader, conversation, question, text, unknown_citations });
