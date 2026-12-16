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
    /// Give it at once if it is kept. If not, have it written (or join the writing already
    /// under way) and say which writing that is, so that it can be followed.
    Get { book: String, chapter: u32 },
    /// What a writing has so far, after the first `after` characters, which the asker has.
    Follow { writing: u64, after: u32 },
    /// The owner only.
    Withdraw { book: String, chapter: u32, withdrawn: bool },
    /// The owner only: drop it, so the next reader to ask has it written again.
    Forget { book: String, chapter: u32 },
    /// The owner only: the daily limit, with its words.
    DailyLimit,
    /// The owner only.
    SetDailyLimit(i64),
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
    /// An empty question means "what do these verses mean?". A kept explanation is given at
    /// once; otherwise one is set writing (or the same one under way is joined) and the reply
    /// says which writing to follow.
    Explain { verses: String, question: String, settings: Settings },
    /// What a writing has so far, after the first `after` characters, which the asker has.
    Follow { writing: u64, after: u32 },
    /// The owner only: the daily limit, with its words.
    DailyLimit,
    /// The owner only.
    SetDailyLimit(i64),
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
    /// The owner only: the daily limit, with its words.
    DailyLimit,
    /// The owner only.
    SetDailyLimit(i64),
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
    /// A book's introduction, with the book as the Bible names it and as a title has it ("Psalms").
    Introduction { book: String, title: String, aid: StudyAid },
    /// It is being written: the number to follow the writing by.
    Writing(u64),
    /// What a writing has so far.
    SoFar(SoFar),
}
crate::stored!(enum StudyAnswer { Aid(a), Standing(a), Passage(a), Introductions(a), Introduction { book, title, aid }, Writing(a), SoFar(a) });

/// A study aid as it is being written: the words since the asker last looked, and how it ended
/// if it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoFar {
    /// What has been written after the characters the asker already has.
    pub more: String,
    /// Nothing more will come.
    pub ended: bool,
    /// Why it could not be written, if it could not.
    pub error: Option<String>,
    /// What it is written from. Given with the end, as the reader lists them.
    pub sources: Vec<AidSource>,
}
crate::stored!(struct SoFar { more, ended, error, sources });

/// What kind of text a study aid drew on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Commentary,
    Introduction,
    Dictionary,
    /// A commentary's division of a book into sections.
    Outline,
}
crate::stored!(enum SourceKind { Commentary, Introduction, Dictionary, Outline });

/// One text a study aid was written from, as the reader lists it under the aid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AidSource {
    pub place: String,
    /// The writer in full: "John Calvin".
    pub author: String,
    /// How a note names the writer: "Calvin", "JFB".
    pub name: String,
    /// The work's title.
    pub work: String,
    /// The passage it is on, as written; empty for an introduction's sources.
    pub on: String,
    /// Its own heading; empty for a summary's or an explanation's sources.
    pub heading: String,
    pub kind: SourceKind,
}
crate::stored!(struct AidSource { place, author, name, work, on, heading, kind });

/// How a note names a commentator: "Calvin", "Henry", "JFB", "G. A. Smith".
pub fn short_name(author: &str) -> String {
    if author.contains("Jamieson") {
        return "JFB".into();
    }
    if author.starts_with("George Adam Smith") {
        return "G. A. Smith".into();
    }
    author.split_whitespace().last().unwrap_or("").into()
}

/// The commentary sections a summary or an explanation is written from, as the reader lists
/// them, from the library's list of what is on a passage.
pub fn commentary_sources(listed: &[crate::OnPassage]) -> Vec<AidSource> {
    listed.iter().map(|l| AidSource { place: l.place.clone(), author: l.author.clone(), name: short_name(&l.author), work: l.title.clone(), on: l.span.clone(), heading: String::new(), kind: SourceKind::Commentary }).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudyAid {
    pub text: String,
    /// The texts it was written from, as the reader lists them.
    pub sources: Vec<AidSource>,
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

/// What the commentaries say, for the model: each work's sections together under one heading
/// that names its writer, and cut to its share of `total` words (never less than `least`), so
/// that a long commentary cannot crowd out the rest. `listed` says which sections; `texts` holds
/// their words.
pub fn commentary_for_a_model(listed: &[crate::OnPassage], texts: &[crate::WrittenOn], total: usize, least: usize) -> String {
    let mut works: Vec<&str> = Vec::new();
    for l in listed {
        if !works.contains(&l.work.as_str()) {
            works.push(&l.work);
        }
    }
    let share = least.max(total / works.len().max(1));
    let mut blocks: Vec<String> = Vec::new();
    for work in works {
        let mut sections = listed.iter().filter(|l| l.work == work).peekable();
        let Some(first) = sections.peek().copied() else { continue };
        let (mut spans, mut words): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
        for l in sections {
            if !spans.contains(&l.span.as_str()) {
                spans.push(&l.span);
            }
            if words.len() < share {
                words.extend(texts.iter().filter(|t| t.place == l.place).flat_map(|t| t.text.split_whitespace()));
            }
        }
        if words.len() >= share {
            words.truncate(share);
            words.push("[…]");
        }
        blocks.push(alloc::format!("## {}: {}, {} (on {})\n{}", short_name(&first.author), first.author, first.title, spans.join(", "), words.join(" ")));
    }
    blocks.join("\n\n")
}
