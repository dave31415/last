// The library: reference data.
//
// The collection of Bibles, confessions, theology books, commentaries and sermons, with its
// search index. It is built beforehand by a separate program and nothing here changes it. A part
// whose manifest says `reads = ["library"]` is handed a `&dyn Library` with every message and may
// look things up in it. It cannot pass anything to another part through it.
//
// What is behind this trait is outside the system: the index and the code that queries it
// (searching by meaning, finding what is written on a passage, reading a reference forgivingly).
// Those are pure lookups in fixed data, so they are not parts and have no wires. What a part
// does with what it finds (who may see it, what is kept, what is refused) is the part's own.
//
// Every method has a default that finds nothing, so that a test can stand in for the library by
// supplying only the lookups it needs:
//
//     struct Shelf;
//     impl Library for Shelf {
//         fn citation(&self, place: &str, _: Sight) -> Option<String> { Some(format!("[{place}]")) }
//     }
//
// The records for people, places and events are loose (ready-made text). Tighten them when the
// parts that use them are written.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{SearchHit, SearchWithin};

/// Whose eyes a lookup is for. Some works are shown only to the owner, and some may be shown to
/// a reader but not given to an AI model to write from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sight {
    pub owner: bool,
    /// The text is wanted to give to an AI model.
    pub for_model: bool,
}

impl Sight {
    pub fn of(owner: bool) -> Sight {
        Sight { owner, for_model: false }
    }
    /// What every reader may see and a model may be given.
    pub fn everyone_for_model() -> Sight {
        Sight { owner: false, for_model: true }
    }
}

/// A place in the library with its title: a shelf, a work, a section, a term.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryLine {
    pub place: String,
    pub title: String,
    pub detail: String,
}

/// A work on a shelf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub place: String,
    pub shelf: String,
    pub title: String,
    pub author: String,
    /// What a commentary covers, or how many sermons a collection holds.
    pub covers: String,
    /// Still in copyright: its text is shown only to the owner.
    pub in_copyright: bool,
}

/// A passage of a work, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassageText {
    pub place: String,
    pub title: String,
    pub citation: String,
    pub text: String,
    /// It belongs to a work still in copyright.
    pub in_copyright: bool,
    /// A long passage comes in parts; this is how many, and which one `text` is.
    pub parts: u32,
    pub part: u32,
}

/// A Bible reference that has been understood: one book, from one verse to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub book: String,
    /// (chapter, verse); verse 0 means the whole chapter.
    pub from: (u32, u32),
    pub to: (u32, u32),
    /// As it is properly written: "Romans 1:18–3:20".
    pub written: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verse {
    pub reference: String,
    pub text: String,
}

/// Something written on a Bible passage or book: a commentary section, a sermon, an introduction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenOn {
    pub place: String,
    pub work: String,
    /// How the writer is named in a note: "Calvin", "Henry", "JFB".
    pub author: String,
    pub citation: String,
    /// The passage it is on, as written.
    pub on: String,
    pub text: String,
}

/// A person, place or event, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameRecord {
    /// The name it goes by in the library.
    pub name: String,
    pub kind: NameKind,
    pub title: String,
    /// Everything to show about it.
    pub text: String,
    /// The names of what it is tied to: a person's family, an event's places.
    pub related: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    Person,
    Place,
    Event,
}

pub trait Library {
    // ------------------------------------------------------------ the books

    fn shelves(&self) -> Vec<LibraryLine> { Vec::new() }
    /// Every work these eyes may see.
    fn works(&self, _sight: Sight) -> Vec<Work> { Vec::new() }
    fn outline(&self, _work: &str, _sight: Sight) -> Vec<LibraryLine> { Vec::new() }
    /// A passage; `part` chooses one part of a long one.
    fn passage(&self, _place: &str, _part: Option<u32>, _sight: Sight) -> Option<PassageText> { None }
    /// A passage's short citation: "Calvin, Institutes 3.11.2".
    fn citation(&self, _place: &str, _sight: Sight) -> Option<String> { None }
    /// A passage as it is listed under an answer's Sources.
    fn source_line(&self, _place: &str, _sight: Sight) -> Option<String> { None }
    fn glossary_terms(&self, _sight: Sight) -> Vec<LibraryLine> { Vec::new() }
    /// One term's definitions, each with where it comes from.
    fn glossary_entry(&self, _term: &str, _sight: Sight) -> Vec<LibraryLine> { Vec::new() }

    // ------------------------------------------------------------ Scripture

    /// Every name and abbreviation of a book that is understood, with the book it means.
    fn book_names(&self) -> Vec<(String, String)> { Vec::new() }
    /// The books of one Bible, each with the number of verses in each of its chapters.
    fn bible_outline(&self, _bible: &str) -> Vec<(String, Vec<u32>)> { Vec::new() }
    /// What was typed, read forgivingly as a reference; None if it names no real passage.
    fn understand(&self, _typed: &str) -> Option<Reference> { None }
    fn verses(&self, _reference: &Reference, _bible: &str) -> Vec<Verse> { Vec::new() }
    /// Commentary and sermons on a passage, the most specific first within each work.
    fn written_on(&self, _reference: &Reference, _sight: Sight) -> Vec<WrittenOn> { Vec::new() }
    /// The library's own introductions to a book of the Bible, and its division into sections.
    fn introductions_to(&self, _book: &str, _sight: Sight) -> Vec<WrittenOn> { Vec::new() }
    /// Everyone and everywhere a passage names, in the order they first appear.
    fn names_in(&self, _reference: &Reference) -> Vec<NameRecord> { Vec::new() }

    // ------------------------------------------------------------ people, places, events

    fn find_names(&self, _words: &str) -> Vec<NameRecord> { Vec::new() }
    fn person(&self, _who: &str, _bible: &str, _sight: Sight) -> Option<NameRecord> { None }
    /// A person and their immediate family, for a family tree.
    fn family(&self, _who: &str) -> Option<NameRecord> { None }
    fn place(&self, _place: &str, _bible: &str, _sight: Sight) -> Option<NameRecord> { None }
    /// The places for a map: those named, and those a passage names.
    fn places_for(&self, _places: &[String], _reference: Option<&Reference>) -> Vec<NameRecord> { Vec::new() }
    fn event(&self, _event: &str, _sight: Sight) -> Option<NameRecord> { None }
    /// The events for a timeline: those named, those of some periods, those a passage covers,
    /// or those matching some words.
    fn events_for(&self, _events: &[String], _periods: &[String], _reference: Option<&Reference>, _words: &str) -> Vec<NameRecord> { Vec::new() }

    // ------------------------------------------------------------ search

    /// Search by meaning, or by exact words for a quoted phrase. The flag says which it was.
    fn search(&self, _words: &str, _within: &SearchWithin, _per_work: u32, _most_works: u32, _sight: Sight) -> (bool, Vec<SearchHit>) { (false, Vec::new()) }
    /// Verses of one Bible by their words.
    fn search_scripture(&self, _words: &str, _bible: &str) -> Vec<Verse> { Vec::new() }
}
