// public_links.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{ConversationId, Reader, Turn};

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
    /// Show what a page of this conversation, up to question `up_to` (from 0), would hold.
    Preview { conversation: ConversationId, up_to: u32, version: Version },
    /// Publish it. `random` becomes the link's key.
    Make { conversation: ConversationId, up_to: u32, version: Version, random: Vec<u8> },
    Mine,
    TakeDown { key: String },
    /// The owner only: put a page among the front page's examples, or take it out.
    SetExample { key: String, shown: bool },
    /// The front page's examples; needs no reader.
    Examples,
    /// A visitor opens a page.
    Page { key: String },
    /// A visitor's picture asks for something the page names.
    Picture { key: String, wanted: PictureData },
}

/// Which version of the last answer a page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    Regular,
    Extended,
    Short,
}
crate::stored!(enum Version { Regular, Extended, Short });

/// What a map, family tree or timeline on a public page may ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureData {
    Places(Vec<String>),
    Family(String),
    Events(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkAnswer {
    Preview(PublicPage),
    /// The link's key.
    Made(String),
    Links(Vec<LinkLine>),
    Page(PublicPage),
    /// What a picture asked for, ready to draw.
    Picture(String),
}
crate::stored!(enum LinkAnswer { Preview(a), Made(a), Links(a), Page(a), Picture(a) });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicPage {
    pub title: String,
    pub made: u64,
    pub version: Version,
    /// Empty when the conversation was deleted.
    pub turns: Vec<Turn>,
    pub deleted: bool,
}
crate::stored!(struct PublicPage { title, made, version, turns, deleted });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkLine {
    pub key: String,
    pub title: String,
    pub made: u64,
    pub example: bool,
    pub deleted: bool,
}
crate::stored!(struct LinkLine { key, title, made, example, deleted });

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
    pub deleted: bool,
}
crate::stored!(struct OwnerLink { key, title, questions, last, made, views, maker, name, example, deleted });
