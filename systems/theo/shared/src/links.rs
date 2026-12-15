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
