#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

use alloc::string::String;

// How a part's state is kept as bytes and brought back. The tool writes stored.rs.
pub mod stored;
pub use stored::Stored;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label(pub String);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberRequest;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number(pub u32);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeRequest;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Time(pub u64);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// The wording at the top, for the kinds of document that carry it.
    pub heading: String,
    pub kind: String,
    pub label: String,
    pub number: u32,
    pub time: u64,
    /// How many documents had been numbered when this one was asked for.
    pub earlier: u32,
}

/// What a document maker remembers while it waits for its number and the time.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub label: Option<String>,
    pub number: Option<u32>,
    pub earlier: Option<u32>,
}
stored!(struct Draft { label, number, earlier });

/// Reference data: the fixed wording printed at the top of every document. A part that says it
/// reads the letterhead is handed one of these with each message. It can only be looked at.
pub trait Letterhead {
    fn heading(&self) -> &str;
}

/// A view: how many numbers the counter has given out. The counter publishes it; a part that is
/// granted it is handed it with each message, as it stood when the current outside message arrived.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Issued(pub u32);
