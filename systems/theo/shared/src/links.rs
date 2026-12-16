// public_links: pages (the links kept), showing (what a page says), lookups (what a visitor may look up).

use alloc::string::String;
use alloc::vec::Vec;

use crate::{BrowseAnswer, ConversationId, Reader};

/// A request about public links. A visitor's request names no reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Option<Reader>,
    pub op: LinkOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkOp {
    /// The questions a link to the answer to `question` (its latest asking) would hold.
    Preview { conversation: ConversationId, question: String },
    /// Publish the conversation up to the answer to `question` (its latest asking), or, without
    /// `earlier`, that one answer alone. `extended`: its go-deeper version, if it has one.
    /// The link's key is made from `random`.
    Make { conversation: ConversationId, question: String, earlier: bool, extended: bool, random: Vec<u8> },
    /// The reader's own links, newest first; those made from one conversation, if one is named.
    Mine { conversation: Option<ConversationId> },
    TakeDown { key: String },
    /// The owner only: put a page among the front page's examples, or take it out.
    SetExample { key: String, shown: bool },
    /// The front page's examples; needs no reader.
    Examples,
    /// A visitor opens a page. `draw`: its maps, family trees and timelines can be drawn where
    /// it is shown; otherwise each is a line of words.
    Page { key: String, draw: bool },
    /// One picture of a page (counted from 0 across the page), for the frame that draws it.
    Picture { key: String, number: u32 },
    /// A visitor's picture asks for something the page names.
    Look { key: String, wanted: PictureData },
}

/// What a map, family tree or timeline on a public page may ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureData {
    /// The places for a map: those named, and those a passage names ("" for none).
    Places { names: Vec<String>, passage: String },
    /// One person and their immediate family.
    Family(String),
    /// The events for a timeline: those named, those of some periods, those a passage covers.
    Events { names: Vec<String>, periods: Vec<String>, passage: String },
    /// One place in full: where it is thought to be, its verses, and its dictionary entries.
    Place(String),
    /// One event in full: its date, verses, people, places, and what it is told from.
    Event(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkAnswer {
    /// The questions a link would hold, the earlier ones first.
    Preview(Vec<String>),
    /// The link's key.
    Made(String),
    Links(Vec<LinkLine>),
    Page(PageShown),
    Picture(PagePicture),
}
crate::stored!(enum LinkAnswer { Preview(a), Made(a), Links(a), Page(a), Picture(a) });

/// One public link in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkLine {
    pub key: String,
    /// The page's first question; empty when its conversation was deleted.
    pub title: String,
    /// How many questions the page holds.
    pub questions: u32,
    /// The last of them: the answer the link was made under.
    pub last: String,
    pub made: u64,
    /// How many times the page has been opened.
    pub views: u64,
    pub conversation: ConversationId,
    /// Its place among the front page's examples, if the owner chose it.
    pub example: Option<u64>,
    /// When its conversation was deleted, if it was.
    pub deleted: Option<u64>,
}
crate::stored!(struct LinkLine { key, title, questions, last, made, views, conversation, example, deleted });

/// One question of a published page with the one answer published for it, as saved had them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicTurn {
    pub question: String,
    pub answer: String,
}
crate::stored!(struct PublicTurn { question, answer });

/// A published page as it is kept: what was published and when. It names no one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub key: String,
    pub made: u64,
    /// Empty when the conversation was deleted.
    pub turns: Vec<PublicTurn>,
    /// When the conversation was deleted, if it was.
    pub deleted: Option<u64>,
}

/// A kept page, and what of it to put into words for a visitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordingRequest {
    pub id: u64,
    pub page: Snapshot,
    pub wanted: Wording,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wording {
    /// The whole page. `draw`: pictures are kept apart to be drawn; otherwise each is a line of words.
    Page { draw: bool },
    /// One picture, counted from 0 across the page.
    Picture(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordingReply {
    pub id: u64,
    pub result: Result<LinkAnswer, String>,
}

/// Everything a public page says, in order, ready to be laid out. Nothing is on the page that is
/// not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageShown {
    pub key: String,
    /// The heading: the first question, or that the conversation was deleted.
    pub title: String,
    /// A sentence or two for a search engine or a link preview.
    pub description: String,
    /// Each question with its answer; none when the conversation was deleted.
    pub turns: Vec<ShownTurn>,
    /// What is said in place of the answers when the conversation was deleted; otherwise empty.
    pub notice: String,
    /// "Answered by Theo on 15 December 2026."
    pub when: String,
    /// What Theo is, at the foot of the page.
    pub about: String,
    /// Whose Theo is, at the foot of the page.
    pub owner_line: String,
    pub deleted: bool,
}
crate::stored!(struct PageShown { key, title, description, turns, notice, when, about, owner_line, deleted });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownTurn {
    pub question: String,
    /// The answer, in order: its words, and between them the pictures to draw.
    pub pieces: Vec<AnswerPiece>,
}
crate::stored!(struct ShownTurn { question, pieces });

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerPiece {
    /// Words, written as Markdown.
    Words(String),
    Picture(ShownPicture),
}
crate::stored!(enum AnswerPiece { Words(a), Picture(a) });

/// A picture's place on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPicture {
    /// Its number on the page, from 0: what `LinkOp::Picture` asks for.
    pub number: u32,
    pub kind: PictureKind,
    /// The line of words (Markdown) that says what it shows, for where it cannot be drawn.
    pub instead: String,
}
crate::stored!(struct ShownPicture { number, kind, instead });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKind {
    Map,
    Family,
    Timeline,
}
crate::stored!(enum PictureKind { Map, Family, Timeline });

/// One picture of a page, for the frame that draws it: its kind and what the answer wrote for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagePicture {
    pub kind: PictureKind,
    pub source: String,
}
crate::stored!(struct PagePicture { kind, source });

/// The answers of one public page, and what a picture on it asks to look up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookRequest {
    pub id: u64,
    pub answers: Vec<String>,
    pub wanted: PictureData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookReply {
    pub id: u64,
    pub result: Result<BrowseAnswer, String>,
}

/// A map, family tree or timeline as an answer writes it: its kind and its text.
pub type PictureBlock = (PictureKind, String);

/// An answer cut where its pictures are: the words between them (`Err`) and each picture (`Ok`),
/// in order. A picture opens with a line "```map", "```family" or "```timeline" and closes with
/// a line "```"; one that never closes is words.
pub fn pictures_and_words(answer: &str) -> Vec<Result<PictureBlock, String>> {
    let blank = |s: &str| s.chars().all(|c| c == ' ' || c == '\t');
    let kinds = [("map", PictureKind::Map), ("family", PictureKind::Family), ("timeline", PictureKind::Timeline)];
    let mut found: Vec<Result<PictureBlock, String>> = Vec::new();
    let mut words = String::new();
    // An open picture: its kind, its text so far, and its lines as written, in case it never closes.
    let mut open: Option<(PictureKind, String, String)> = None;
    let mut lines = answer.split('\n').peekable();
    while let Some(line) = lines.next() {
        let last = lines.peek().is_none();
        let fence = line.strip_prefix("```");
        match (open.take(), fence) {
            (Some((kind, text, _)), Some(rest)) if blank(rest) => {
                if !words.is_empty() {
                    found.push(Err(core::mem::take(&mut words)));
                }
                found.push(Ok((kind, text)));
                if last {
                    return found;
                }
                // The line's end stays with the words that follow, as the page had it.
                words.push('\n');
            }
            (Some((kind, mut text, mut raw)), _) => {
                text.push_str(line);
                raw.push_str(line);
                if !last {
                    text.push('\n');
                    raw.push('\n');
                }
                open = Some((kind, text, raw));
            }
            (None, Some(rest)) if !last && kinds.iter().any(|(k, _)| rest.strip_prefix(k).is_some_and(blank)) => {
                let kind = kinds.iter().find(|(k, _)| rest.strip_prefix(k).is_some_and(blank)).map(|(_, kind)| *kind).unwrap_or(PictureKind::Map);
                let mut raw = String::from(line);
                raw.push('\n');
                open = Some((kind, String::new(), raw));
            }
            (None, _) => {
                words.push_str(line);
                if !last {
                    words.push('\n');
                }
            }
        }
    }
    if let Some((_, _, raw)) = open {
        words.push_str(&raw);
    }
    if !words.is_empty() {
        found.push(Err(words));
    }
    found
}

/// Every picture in these answers, in order.
pub fn pictures_in<'a>(answers: impl Iterator<Item = &'a str>) -> Vec<PictureBlock> {
    answers.flat_map(|a| pictures_and_words(a).into_iter().filter_map(Result::ok)).collect()
}

/// The owner asks for every public link there is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllLinksRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
}

/// Every link, newest first, or a refusal for anyone but the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllLinksReply {
    pub id: u64,
    pub result: Result<Vec<OwnerLink>, String>,
}

/// One public link as the owner's list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerLink {
    pub key: String,
    /// The first question; empty once the conversation was deleted.
    pub title: String,
    /// How many questions the page holds, and the last of them.
    pub questions: u32,
    pub last: String,
    pub made: u64,
    /// How many times the page has been opened.
    pub views: u64,
    pub maker: crate::ReaderId,
    /// The maker's name. Public links keeps no names and leaves this empty; the overview, which
    /// asks readers, fills it in.
    pub name: Option<String>,
    /// Its place among the front page's examples, if it is one.
    pub example: Option<u64>,
    /// When its conversation was deleted, if it was.
    pub deleted: Option<u64>,
}
crate::stored!(struct OwnerLink { key, title, questions, last, made, views, maker, name, example, deleted });
