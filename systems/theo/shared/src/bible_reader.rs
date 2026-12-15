// bible_reader: chapter_summaries, verse_explanations, book_introductions, passage_finder, writing.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{Reader, Settings};

/// A request about the summary of the commentaries on a chapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterSummaryRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: ChapterSummaryOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChapterSummaryOp {
    /// Is there one: kept, being written, withdrawn, or none yet?
    Look { book: String, chapter: u32 },
    /// Give it, having it written first if there is none.
    Get { book: String, chapter: u32 },
    /// The owner only.
    Withdraw { book: String, chapter: u32, withdrawn: bool },
    /// The owner only: drop it, so the next reader to ask has it written again.
    Forget { book: String, chapter: u32 },
    /// The owner only.
    SetDailyLimit(u32),
}

/// Verses to explain, optionally with the reader's short question about them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplanationRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: ExplanationOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplanationOp {
    /// An empty question means "what do these verses mean?".
    Explain { verses: String, question: String, settings: Settings },
    /// The owner only.
    SetDailyLimit(u32),
}

/// A request about the introduction to a book of the Bible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntroductionRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: IntroductionOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntroductionOp {
    Read { book: String },
    /// The owner only.
    Write { book: String },
    /// The owner only.
    Withdraw { book: String, withdrawn: bool },
    /// The owner only: every introduction, with its problems.
    List,
}

/// A reader's description of a passage, to be turned into a reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindPassageRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: FindPassageOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindPassageOp {
    Find { description: String },
    /// The owner only.
    SetDailyLimit(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudyAnswer {
    /// A summary, explanation or introduction.
    Aid(StudyAid),
    /// Where a chapter's summary stands.
    Standing(Standing),
    /// The passage a description means.
    Passage(String),
    Introductions(Vec<IntroductionLine>),
}
crate::stored!(enum StudyAnswer { Aid(a), Standing(a), Passage(a), Introductions(a) });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudyAid {
    pub text: String,
    /// The works it was written from, as the reader lists them.
    pub sources: Vec<String>,
    pub written: u64,
    pub model: String,
}
crate::stored!(struct StudyAid { text, sources, written, model });

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    Kept(StudyAid),
    BeingWritten,
    Withdrawn,
    NoneYet,
}
crate::stored!(enum Standing { Kept(a), BeingWritten, Withdrawn, NoneYet });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntroductionLine {
    pub book: String,
    pub written: u64,
    pub withdrawn: bool,
    /// What is wrong with it: a missing part, or a passage not in the book.
    pub problems: Vec<String>,
}
crate::stored!(struct IntroductionLine { book, written, withdrawn, problems });
