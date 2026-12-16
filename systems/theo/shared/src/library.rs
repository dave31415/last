// The library: reference data.
//
// The collection of Bibles, confessions, theology books, commentaries and sermons, with its
// search index. It is built beforehand by a separate program and nothing here changes it. A part
// whose manifest says `reads = ["library"]` is handed a `&dyn Library` with every message and may
// look things up in it. It cannot pass anything to another part through it.
//
// What is behind this trait is outside the system: the index and the code that queries it
// (searching by meaning, finding what is written on a passage, reading a reference forgivingly).
// Those are pure lookups in fixed data, so they are not parts and have no wires.
//
// The library finds; it never decides who may see what. No lookup is told who is asking.
// Whatever comes from a work carries that work's `Marks`, and the part that asked withholds what
// its reader may not be shown. So every such decision is made in a part, where its contract and
// tests can show it.
//
// Every method has a default that finds nothing, so that a test can stand in for the library by
// supplying only the lookups it needs:
//
//     struct Shelf;
//     impl Library for Shelf {
//         fn citation(&self, place: &str) -> Option<String> { Some(format!("[{place}]")) }
//     }
//
// The records for people, places and events are loose (ready-made text). Tighten them when the
// parts that use them are written.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{Reader, SearchHit, SearchWithin};

/// Who a work's text may go to. Everything that comes from a work carries these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Marks {
    /// The owner's own copy of a work still in copyright: shown to no one else.
    pub owner_only: bool,
    /// A free text that stands in for an owner-only work: shown to everyone but the owner, who
    /// has the work itself.
    pub others_only: bool,
    /// Its text may be shown to people but not given to an AI model to write from.
    pub not_for_models: bool,
}

impl Marks {
    /// May this reader be shown it?
    pub fn shown_to(&self, reader: &Reader) -> bool {
        if reader.owner { !self.others_only } else { !self.owner_only }
    }
    /// May the AI agent answering this reader be given it? Only what the reader may be shown,
    /// and nothing that is not for models.
    pub fn for_agent_of(&self, reader: &Reader) -> bool {
        self.shown_to(reader) && !self.not_for_models
    }
    /// May something written from it by a model be kept and shown to every reader?
    pub fn for_everyone_through_a_model(&self) -> bool {
        !self.owner_only && !self.not_for_models
    }
}

/// A place in the library with its title: a shelf, a work, a section, a term.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryLine {
    pub place: String,
    pub title: String,
    pub detail: String,
    /// Of the work it comes from, where it comes from one (a definition, a section).
    pub marks: Marks,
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
    pub marks: Marks,
}

/// A passage of a work, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassageText {
    pub place: String,
    pub title: String,
    pub citation: String,
    pub text: String,
    /// The work it belongs to, and who that work may go to.
    pub work: String,
    pub marks: Marks,
    /// A long passage comes in parts; this is how many, and which one `text` is (counted from 1).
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
    /// As written: "Romans 8:28".
    pub reference: String,
    pub chapter: u32,
    pub verse: u32,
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
    pub kind: WrittenKind,
    pub marks: Marks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrittenKind {
    Commentary,
    Sermon,
    /// An introduction to a book of the Bible.
    Introduction,
    /// A Bible dictionary's entry on a book.
    Dictionary,
    /// One section of a book's division into sections; `on` is its passage, `text` its heading.
    Section,
}

/// A person, place or event, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameRecord {
    /// The name it goes by in the library.
    pub name: String,
    pub kind: NameKind,
    pub title: String,
    /// What is known of it from Scripture itself: free to show anyone.
    pub text: String,
    /// What the library's works say of it: dictionary entries, scholars' proposals.
    pub entries: Vec<NameEntry>,
    /// The names of what it is tied to: a person's family, an event's places.
    pub related: Vec<String>,
}

/// What one work says of a person, place or event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameEntry {
    pub work: String,
    pub text: String,
    pub marks: Marks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    Person,
    Place,
    Event,
}

/// A place the Bible names, for a map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPlace {
    /// The name it goes by in the library.
    pub name: String,
    pub title: String,
    /// What sort of place: settlement, region, mountain, river.
    pub kind: String,
    /// Where it most likely was; None when nobody knows.
    pub at: Option<MapSite>,
    /// Other places it has been said to be, the likeliest first.
    pub others: Vec<MapSite>,
    /// How many verses name it.
    pub verses: u32,
}
crate::stored!(struct MapPlace { name, title, kind, at, others, verses });

/// One identification of a Bible place with a spot on the ground.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapSite {
    /// The spot's modern name: "Tell Balata".
    pub site: String,
    /// In millionths of a degree, north and east; south and west are negative.
    pub latitude: i32,
    pub longitude: i32,
    /// How sure the identification is, from 0 to 1000 (1000: no real doubt).
    pub confidence: u32,
}
crate::stored!(struct MapSite { site, latitude, longitude, confidence });

/// One person and their immediate family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyTree {
    pub name: String,
    pub title: String,
    pub relatives: Vec<Relative>,
}
crate::stored!(struct FamilyTree { name, title, relatives });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relative {
    pub name: String,
    pub title: String,
    /// What they are to the person the tree is of.
    pub relation: Relation,
    /// The references the tie rests on: "Genesis 20:12".
    pub references: Vec<String>,
    /// Whether those references state the tie, or are only where both are named together.
    pub stated: bool,
}
crate::stored!(struct Relative { name, title, relation, references, stated });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Parent,
    Spouse,
    Sibling,
    HalfSibling,
    Child,
}
crate::stored!(enum Relation { Parent, Spouse, Sibling, HalfSibling, Child });

/// An event or a period of history, for a timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineEvent {
    pub name: String,
    pub title: String,
    pub kind: HistoryKind,
    /// Years BC are negative, and there is no year 0. None when no date is given at all.
    pub year: Option<i32>,
    /// The last year, of something that lasted; None for a single moment.
    pub end_year: Option<i32>,
    /// The date is approximate: written "c."
    pub about: bool,
    /// Where scholars differ, each date proposed and on what ground.
    pub proposals: Vec<DateProposal>,
    /// From 1, minor, to 3, major: which stay labelled when the timeline is seen from afar.
    pub weight: u32,
    /// A line about the event, or about its date.
    pub note: String,
}
crate::stored!(struct TimelineEvent { name, title, kind, year, end_year, about, proposals, weight, note });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryKind {
    /// An event the Bible tells.
    Bible,
    /// An event of church history.
    Church,
    /// A stretch of years with a name: "The patriarchs".
    Period,
}
crate::stored!(enum HistoryKind { Bible, Church, Period });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateProposal {
    pub year: i32,
    /// Whose date it is: "Ussher's date".
    pub label: String,
    pub basis: String,
    pub about: bool,
}
crate::stored!(struct DateProposal { year, label, basis, about });

/// What one lookup of the agent's found: the text its lookup tool prints, and every work that
/// text draws on, so that the part that asked can check each against its reader.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentFound {
    pub text: String,
    pub works: Vec<(String, Marks)>,
}

pub trait Library {
    // ------------------------------------------------------------ the books

    fn shelves(&self) -> Vec<LibraryLine> { Vec::new() }
    /// Every work, whoever may see it.
    fn works(&self) -> Vec<Work> { Vec::new() }
    fn outline(&self, _work: &str) -> Vec<LibraryLine> { Vec::new() }
    /// A passage; `part` chooses one part of a long one.
    fn passage(&self, _place: &str, _part: Option<u32>) -> Option<PassageText> { None }
    /// A passage's short citation: "Calvin, Institutes 3.11.2".
    fn citation(&self, _place: &str) -> Option<String> { None }
    /// A passage as it is listed under an answer's Sources.
    fn source_line(&self, _place: &str) -> Option<String> { None }
    fn glossary_terms(&self) -> Vec<LibraryLine> { Vec::new() }
    /// One term's definitions, each with where it comes from.
    fn glossary_entry(&self, _term: &str) -> Vec<LibraryLine> { Vec::new() }

    // ------------------------------------------------------------ Scripture

    /// Every name and abbreviation of a book that is understood, with the book it means.
    fn book_names(&self) -> Vec<(String, String)> { Vec::new() }
    /// The books of one Bible, each with the number of verses in each of its chapters.
    fn bible_outline(&self, _bible: &str) -> Vec<(String, Vec<u32>)> { Vec::new() }
    /// What was typed, read forgivingly as a reference; None if it names no real passage.
    fn understand(&self, _typed: &str) -> Option<Reference> { None }
    fn verses(&self, _reference: &Reference, _bible: &str) -> Vec<Verse> { Vec::new() }
    /// The Bible that has the verses this one leaves out, where this is one translated from
    /// manuscripts that lack them (Acts 8:37) and is numbered like that other. None for a Bible
    /// whose gaps are only differences of numbering.
    fn fills_gaps_from(&self, _bible: &str) -> Option<String> { None }
    /// Commentary and sermons on a passage, the most specific first within each work.
    fn written_on(&self, _reference: &Reference) -> Vec<WrittenOn> { Vec::new() }
    /// The library's own introductions to a book of the Bible, and its division into sections.
    fn introductions_to(&self, _book: &str) -> Vec<WrittenOn> { Vec::new() }
    /// Everyone and everywhere a passage names, in the order they first appear.
    fn names_in(&self, _reference: &Reference) -> Vec<NameRecord> { Vec::new() }

    // ------------------------------------------------------------ people, places, events

    fn find_names(&self, _words: &str) -> Vec<NameRecord> { Vec::new() }
    fn person(&self, _who: &str, _bible: &str) -> Option<NameRecord> { None }
    /// A person and their immediate family, for a family tree.
    fn family(&self, _who: &str) -> Option<NameRecord> { None }
    fn place(&self, _place: &str, _bible: &str) -> Option<NameRecord> { None }
    /// The places for a map: those named, and those a passage names.
    fn places_for(&self, _places: &[String], _reference: Option<&Reference>) -> Vec<NameRecord> { Vec::new() }
    fn event(&self, _event: &str) -> Option<NameRecord> { None }
    /// The events for a timeline: those named, those of some periods, those a passage covers,
    /// or those matching some words.
    fn events_for(&self, _events: &[String], _periods: &[String], _reference: Option<&Reference>, _words: &str) -> Vec<NameRecord> { Vec::new() }

    // The three below give the same things as `family`, `places_for` and `events_for`, with real
    // fields in place of ready-made sentences. Public pages' pictures still use the loose ones.

    /// A person and their immediate family, each with what they are to the person.
    fn family_tree(&self, _who: &str) -> Option<FamilyTree> { None }
    /// The places for a map, each with where it was: those named, and those a passage names.
    fn map_places(&self, _places: &[String], _reference: Option<&Reference>) -> Vec<MapPlace> { Vec::new() }
    /// The events for a timeline, in the order of history: those named, those of some periods,
    /// those a passage covers, and those matching some words.
    fn timeline(&self, _events: &[String], _periods: &[String], _reference: Option<&Reference>, _words: &str) -> Vec<TimelineEvent> { Vec::new() }

    // ------------------------------------------------------------ search

    /// Search by meaning, or by exact words for a quoted phrase. The flag says which it was.
    /// `leave_out` names works to pass over, so that the hits asked for are all ones to show.
    fn search(&self, _words: &str, _within: &SearchWithin, _leave_out: &[String], _per_work: u32, _most_works: u32) -> (bool, Vec<SearchHit>) { (false, Vec::new()) }
    /// Verses of one Bible by their words.
    fn search_scripture(&self, _words: &str, _bible: &str) -> Vec<Verse> { Vec::new() }

    // ------------------------------------------------------------ the agent's lookups

    /// One command of the agent's lookup tool, as its words (`search`, `grace`, `-k`, `1`), run
    /// as if the works named in `leave_out` were not in the library, so that what it counts and
    /// ranks is right for its reader. It is not told who is asking: the part says what to leave
    /// out, and checks the works named in the answer.
    fn agent_lookup(&self, _words: &[String], _leave_out: &[String]) -> AgentFound { AgentFound::default() }
    /// Each work that stands in for another: (the stand-in, the work it stands in for).
    fn stand_ins(&self) -> Vec<(String, String)> { Vec::new() }
    /// A work as it is named in a sentence: "Charles Hodge, Systematic Theology (1871)".
    fn work_named(&self, _work: &str) -> Option<String> { None }
}
