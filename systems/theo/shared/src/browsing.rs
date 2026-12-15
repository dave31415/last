// browsing: works, bible, names, search.
//
// The replies here are deliberately loose (text and lists). Nearly all of browsing is reading
// the library, and how a part reads reference data is not designed yet. Tighten these when it is.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{Reader, ReaderId};

/// A request about the books in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorksRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: WorksOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorksOp {
    Shelves,
    /// Every work by shelf, with what it covers.
    Library,
    Outline { work: String },
    /// A passage for the side panel; `part` opens a long one at the place a search found.
    Passage { place: String, part: Option<u32> },
    GlossaryTerms,
    GlossaryEntry { term: String },
}

/// A request about the text of Scripture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibleRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: BibleOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BibleOp {
    /// Every name and abbreviation of a book that is understood.
    BookNames,
    /// The books, chapters and verse counts of one Bible.
    Outline { bible: String },
    /// The chapter a reference starts in.
    Chapter { reference: String, bible: String },
    /// What was typed, read forgivingly as a reference.
    Understand { typed: String, bible: String },
    /// The commentary and sermons on a passage.
    WrittenOn { reference: String },
    /// Everyone and everywhere a passage names, in the order they first appear.
    NamesIn { reference: String },
}

/// A request about a person, place or event the Bible names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamesRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: NamesOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamesOp {
    /// People and places whose names match.
    Search { words: String },
    Person { who: String, bible: String },
    /// One person and their immediate family, for a family tree.
    Family { who: String },
    Place { place: String, bible: String },
    /// The places for a map: those named, or those a passage names.
    PlacesFor { places: Vec<String>, reference: String },
    Event { event: String },
    /// The events for a timeline: those named, those of some periods, or those a passage covers.
    EventsFor { events: Vec<String>, periods: Vec<String>, reference: String, words: String },
}

/// Words to search the library for, and where to look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySearchRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: LibrarySearchOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibrarySearchOp {
    Search { words: String, within: SearchWithin, per_work: u32, most_works: u32 },
    /// Verses of one Bible by their words.
    Scripture { words: String, bible: String },
    /// The owner only: searches per reader in the last so many days.
    Counts { days: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchWithin {
    Everywhere,
    Shelf(String),
    Author(String),
    Work(String),
    /// One part of a work.
    Place(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowseAnswer {
    /// Text ready to show.
    Text(String),
    Lines(Vec<BrowseLine>),
    Hits { exact: bool, hits: Vec<SearchHit> },
    /// The typed words were a Bible reference: go there instead.
    GoTo(String),
    Counts(Vec<(ReaderId, u32)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowseLine {
    /// Where it is in the library, or the name it goes by.
    pub place: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub place: String,
    /// The work it is in.
    pub work: String,
    pub citation: String,
    pub excerpt: String,
    /// Where in the excerpt the matches are: (start, length).
    pub marks: Vec<(u32, u32)>,
    /// Which part of a long passage to open (counted from 1).
    pub part: u32,
}
