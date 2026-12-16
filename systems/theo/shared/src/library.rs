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
// The first records for people, places and events are loose (ready-made text: `NameRecord`),
// and public pages' pictures and the agent's lookups still use them. The tight ones the pages
// read are in browsing.rs, under "Names". Of the books' first lookups, `outline`,
// `glossary_terms` and `glossary_entry` (loose: `LibraryLine`) are left, and no part reads them
// now: the agent's lookups go through `agent_lookup`, and what the pages read comes from the
// lookups under "the books, as the pages read them", whose records are in browsing.rs.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{BibleListed, GlossaryTerm, OnPassage, PassagePage, StandardCiting, VerseFound, WorkListed};
use crate::{CitedWork, EventFull, BiblePerson, Family, HistoryKind, PersonHere, PersonPage, Place, PlaceDetail, PlaceHere, PlacePage, Reader, SearchHit, SearchWithin, TimelineEvent};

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

crate::stored!(struct Marks { owner_only, others_only, not_for_models });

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

/// A shelf of the library: what a reader can say they favour. Its works stand in its sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelf {
    pub id: String,
    /// How the shelf is put to a reader: "the systematic theologies and monographs".
    pub wording: String,
    /// Its sections, in order, as (id, name): ("theology/systematic", "Systematic theology").
    pub sections: Vec<(String, String)>,
}

/// A work with everything a list of the library says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkFound {
    pub listed: WorkListed,
    /// The section of a shelf it stands in: "theology/systematic". Empty when it has none.
    pub section: String,
    pub marks: Marks,
}

/// A passage for the side panel, with the work it belongs to and who that work may go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFound {
    pub page: PassagePage,
    pub work: String,
    pub marks: Marks,
}

/// One footnote of a section of the confessions: the passages it gives as proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofFound {
    pub place: String,
    pub marker: Option<String>,
    pub clause: Option<String>,
    pub texts: Vec<Reference>,
}

/// A place in the library with its title: a work, a section, a term.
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

/// What one lookup of the agent's found: the text its lookup tool prints, and every work that
/// text draws on, so that the part that asked can check each against its reader.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentFound {
    pub text: String,
    pub works: Vec<(String, Marks)>,
}

pub trait Library {
    // ------------------------------------------------------------ the books

    /// Every work, whoever may see it.
    fn works(&self) -> Vec<Work> { Vec::new() }
    fn outline(&self, _work: &str) -> Vec<LibraryLine> { Vec::new() }
    /// A passage's short citation: "Calvin, Institutes 3.11.2".
    fn citation(&self, _place: &str) -> Option<String> { None }
    /// A passage as it is listed under an answer's Sources.
    fn source_line(&self, _place: &str) -> Option<String> { None }
    fn glossary_terms(&self) -> Vec<LibraryLine> { Vec::new() }
    /// One term's definitions, each with where it comes from.
    fn glossary_entry(&self, _term: &str) -> Vec<LibraryLine> { Vec::new() }

    // ------------------------------------------------------------ the books, as the pages read them
    // None of these is told who is asking. Whatever comes from a work carries its marks.

    /// The shelves, in the library's order, each with its sections.
    fn shelves(&self) -> Vec<Shelf> { Vec::new() }
    /// Every work, whoever may see it, with its year, tradition, size and what it covers: in
    /// the order of the shelves' sections, and oldest first within one.
    fn works_in_full(&self) -> Vec<WorkFound> { Vec::new() }
    /// The Bibles, in the order they are offered.
    fn bibles(&self) -> Vec<BibleListed> { Vec::new() }
    /// Some books of the Bible, given by number, in words: "Genesis–Joshua, Psalms".
    fn books_in_words(&self, _books: &[u32]) -> String { String::new() }
    /// A division of a work for the side panel, or a whole work as its outline. `piece` is a
    /// piece of the passage that must be in what is shown, when the passage is too long to show
    /// whole.
    fn page(&self, _place: &str, _piece: Option<u32>) -> Option<PageFound> { None }
    /// Every term of the glossary, A to Z, each with all its definitions, whoever may see them.
    fn glossary(&self) -> Vec<GlossaryTerm> { Vec::new() }
    /// The glossary's groups in order, as (id, name).
    fn glossary_groups(&self) -> Vec<(String, String)> { Vec::new() }

    // ------------------------------------------------------------ Scripture

    /// Every name and abbreviation of a book that is understood, with the book it means.
    fn book_names(&self) -> Vec<(String, String)> { Vec::new() }
    /// Every way a book may be written in a reference, in lower case and in order: all names
    /// and abbreviations, and the full names alone.
    fn book_spellings(&self) -> (Vec<String>, Vec<String>) { (Vec::new(), Vec::new()) }
    /// A book's place among the sixty-six, by the name it is shown under: Genesis is 1.
    fn book_number(&self, _book: &str) -> Option<u32> { None }
    /// A reference as an author writes it, read strictly: every passage it names ("John 3:16,
    /// 18; 4:24" is three). Refused, with the reason, when it cannot be read. It is not checked
    /// against any Bible.
    fn references(&self, _written: &str) -> Result<Vec<Reference>, String> { Err(String::new()) }
    /// What a person typed, read forgivingly ("john 3 16", "joihn 3"): the reference as it is
    /// properly written, and whether the book's name had to be guessed. It is not checked
    /// against any Bible.
    fn typed_reference(&self, _typed: &str) -> Option<(String, bool)> { None }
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
    /// The commentary sections and sermons on any of some passages, with each one's size: the
    /// commentaries first, oldest first, and the most specific sections of each.
    fn listed_on(&self, _references: &[Reference]) -> Vec<OnPassage> { Vec::new() }
    /// The sections of the confessions and catechisms that give a verse of any of some passages
    /// as a proof text, each once: the Westminster Standards first, then the Three Forms of
    /// Unity, the Baptist and the Congregational confessions, then the rest, oldest first.
    fn standards_citing(&self, _references: &[Reference]) -> Vec<StandardCiting> { Vec::new() }
    /// The proof texts of a division of a work and of everything under it, footnote by footnote
    /// in order, with the work it belongs to. None when there is no such division.
    fn proofs_under(&self, _place: &str) -> Option<(String, Vec<ProofFound>)> { None }
    /// The library's own introductions to a book of the Bible, and its division into sections.
    fn introductions_to(&self, _book: &str) -> Vec<WrittenOn> { Vec::new() }
    /// The works that cite a passage (proof texts, references in prose, or both), in the order
    /// of the shelves and the most citing first; each with its first `per_work` places.
    fn cited_by(&self, _reference: &Reference, _proofs: bool, _prose: bool, _per_work: u32) -> Vec<CitedWork> { Vec::new() }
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

    // The lookups below give real fields in place of ready-made sentences. Their records are
    // in browsing.rs, under "Names". None is told who is asking: a dictionary entry or a source
    // comes with its work's marks, and the part that asked withholds it.

    /// People whose name, title or other names match: exact names first, then the most named.
    fn people_like(&self, _words: &str, _most: u32) -> Vec<BiblePerson> { Vec::new() }
    /// Places whose name matches: exact names first, then the most named.
    fn places_like(&self, _words: &str, _most: u32) -> Vec<Place> { Vec::new() }
    /// A person (by id, or by name: the most named of those who go by it) and their immediate
    /// family, each tie with its evidence.
    fn family_of(&self, _who: &str) -> Option<Family> { None }
    /// Everything a person's page shows, with verses quoted from one Bible.
    fn person_page(&self, _who: &str, _bible: &str) -> Option<PersonPage> { None }
    /// The people a passage names, in the order they first appear.
    fn people_in(&self, _reference: &Reference) -> Vec<PersonHere> { Vec::new() }
    /// The places with these names (an id, or a name: the most named place of that name), in
    /// the order given and each once; and the names that are no place.
    fn places_named(&self, _names: &[String]) -> (Vec<Place>, Vec<String>) { (Vec::new(), Vec::new()) }
    /// The places a passage names, in the order they first appear.
    fn places_in(&self, _reference: &Reference) -> Vec<PlaceHere> { Vec::new() }
    /// One place by its id, with every verse that names it.
    fn place_detail(&self, _id: &str) -> Option<PlaceDetail> { None }
    /// Everything a place's page shows (by id or name), with verses quoted from one Bible.
    fn place_page(&self, _place: &str, _bible: &str) -> Option<PlacePage> { None }
    /// The events and periods with these names (an id or a title), in the order given and each
    /// once; and the names that are no event.
    fn events_named(&self, _names: &[String]) -> (Vec<TimelineEvent>, Vec<String>) { (Vec::new(), Vec::new()) }
    /// The events whose verses fall in a passage, in the order of history. `kind` keeps one
    /// kind only.
    fn events_in(&self, _reference: &Reference, _kind: Option<HistoryKind>) -> Vec<TimelineEvent> { Vec::new() }
    /// The events that overlap a span of years (BC negative), in the order of history. With no
    /// kind, events but not periods.
    fn events_between(&self, _from: i32, _to: i32, _kind: Option<HistoryKind>) -> Vec<TimelineEvent> { Vec::new() }
    /// The events some words find: a span of years, a passage, a person, a place or a title,
    /// tried in that order. With no kind, events but not periods.
    fn events_matching(&self, _words: &str, _kind: Option<HistoryKind>) -> Vec<TimelineEvent> { Vec::new() }
    /// One event in full, by id or title.
    fn event_full(&self, _event: &str) -> Option<EventFull> { None }

    // ------------------------------------------------------------ search

    /// Search by words; a quoted phrase is searched for exactly, and the flag says whether one
    /// was. Words that read as a Bible reference find the passages on that text first, then
    /// those that cite it. `leave_out` names works to pass over, so that the hits asked for are
    /// all ones to show. The best come first, at most `per_work` from one work and from at most
    /// `most_works` works.
    fn search(&self, _words: &str, _within: &SearchWithin, _leave_out: &[String], _per_work: u32, _most_works: u32) -> (bool, Vec<SearchHit>) { (false, Vec::new()) }
    /// Verses of one Bible by their words, the best first, each cut round its best sentence
    /// with the matches marked; and whether a quoted phrase was searched for exactly.
    fn find_verses(&self, _words: &str, _bible: &str) -> (bool, Vec<VerseFound>) { (false, Vec::new()) }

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
