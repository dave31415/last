// browsing: works, bible, names, search.
//
// Every reply here has a shape of its own, taken from what the real library holds and what the
// pages read: the shelves and the works on them, a passage for the side panel, the glossary, a
// chapter, what is written on a passage and what cites it, search results, and everything about
// people, places and events (the names section at the foot of this file).

use alloc::string::String;
use alloc::vec::Vec;

use crate::{Marks, Reader, ReaderId};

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
    /// The shelves a reader can say they favour.
    Shelves,
    /// Every work by shelf, with what it covers; and the Bibles.
    Library,
    /// A passage for the side panel, or a whole work as its outline. `piece` is the piece of a
    /// long passage that a search found: the passage is then shown from there.
    Passage { place: String, piece: Option<u32> },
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
    /// The sections of the confessions and catechisms that give a verse of a passage as a proof.
    Standards { reference: String },
    /// The proof texts under a section of the confessions, footnote by footnote, with their
    /// verses quoted from `bible`.
    Proofs { place: String, bible: String },
    /// Where the library's works cite a passage. `kind` is "proof" (the proof texts of the
    /// confessions), "text" (references in the works' prose) or "all"; `shelves` keeps only
    /// works on those shelves; `per_work` is how many places of each work are shown.
    CitedBy { reference: String, kind: String, shelves: Vec<String>, per_work: u32 },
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
    /// People and places whose names match, for the side panel's search.
    Search { words: String },
    /// People whose names match, for the family explorer's search.
    People { words: String },
    /// One person and their immediate family, for a family tree.
    Family { who: String },
    /// Everything a person's page shows; verses are quoted from `bible`.
    PersonPage { who: String, bible: String },
    /// The places for a map: those named, then those a passage names.
    PlacesFor { places: Vec<String>, reference: String },
    /// One place by the name the library keeps it under: where it is, every verse, its entries.
    Place { place: String },
    /// Everything a place's page shows; verses are quoted from `bible`.
    PlacePage { place: String, bible: String },
    /// The events for a timeline: those named, those a passage covers, those between two years
    /// (BC negative), those a search finds; and the periods named. `kind` keeps one kind only
    /// ("bible", "church" or "period"; empty for any).
    EventsFor { events: Vec<String>, periods: Vec<String>, reference: String, words: String, kind: String, between: Option<(i32, i32)> },
    /// One event in full.
    Event { event: String },
    /// Everyone and everywhere a passage names, in the order they first appear.
    InPassage { reference: String },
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
    /// `as_words`: search for the words even if they read as a Bible reference.
    Search { words: String, within: SearchWithin, per_work: u32, most_works: u32, as_words: bool },
    /// Verses of one Bible by their words.
    Scripture { words: String, bible: String, as_words: bool },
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
    /// The shelves a reader can say they favour.
    Shelves(Vec<ShelfName>),
    /// Every work by shelf, and the Bibles.
    Library(LibraryListing),
    /// A passage for the side panel, or a whole work as its outline.
    Passage(PassagePage),
    /// Every term of the glossary this reader can see a definition of, and the groups' names.
    Glossary { terms: Vec<GlossaryTerm>, groups: Vec<(String, String)> },
    Term(GlossaryTerm),
    /// Every way a book of the Bible may be written.
    BookNames { aliases: Vec<String>, full: Vec<String> },
    /// The books of one Bible.
    BibleOutline(Vec<BibleBook>),
    /// What was typed, read as a reference; `guessed` when the book's name had to be guessed.
    Understood { reference: String, guessed: bool },
    /// The commentary and sermons on a passage.
    WrittenOn(Vec<OnPassage>),
    /// The sections of the confessions that give a verse of a passage as a proof.
    Standards(Vec<StandardCiting>),
    /// A section's proof texts, footnote by footnote.
    Proofs(Vec<ProofNote>),
    Hits { exact: bool, hits: Vec<SearchHit> },
    /// Verses of one Bible found by their words.
    Verses { exact: bool, verses: Vec<VerseFound> },
    /// People and places found by name.
    Found { people: Vec<BiblePerson>, places: Vec<Place> },
    /// The places for a map, each with where it was, and the names asked for that are no place.
    Map { places: Vec<PlaceHere>, missing: Vec<String> },
    /// One person and their immediate family.
    Family(Family),
    PersonPage(PersonPage),
    Place(PlaceDetail),
    PlacePage(PlacePage),
    /// The events and periods for a timeline.
    Timeline(Timeline),
    Event(EventFull),
    /// Everyone and everywhere a passage names.
    NamesIn(ChapterNames),
    /// The works that cite a passage, each with the places where it does.
    Cited(Vec<CitedWork>),
    /// A chapter of the Bible, ready for the reader.
    Chapter(BibleChapter),
    /// The typed words were a Bible reference: go there instead.
    GoTo(String),
    Counts(Vec<(ReaderId, u32)>),
}
crate::stored!(enum BrowseAnswer {
    Shelves(a), Library(a), Passage(a), Glossary { terms, groups }, Term(a), BookNames { aliases, full }, BibleOutline(a), Understood { reference, guessed },
    WrittenOn(a), Standards(a), Proofs(a), Hits { exact, hits }, Verses { exact, verses }, Found { people, places }, Map { places, missing }, Family(a), PersonPage(a), Place(a),
    PlacePage(a), Timeline(a), Event(a), NamesIn(a), Cited(a), Chapter(a), GoTo(a), Counts(a),
});

/// One chapter of one Bible, whole, for the Bible reader's page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibleChapter {
    /// What was asked for, as it is properly written: "Psalm 23:4".
    pub reference: String,
    pub book: String,
    pub chapter: u32,
    pub verses: Vec<ChapterVerse>,
    /// The chapters before and after this one, for turning the page; they cross from one book
    /// to the next. None at either end of this Bible.
    pub previous: Option<String>,
    pub next: Option<String>,
}
crate::stored!(struct BibleChapter { reference, book, chapter, verses, previous, next });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterVerse {
    pub number: u32,
    pub text: String,
    /// One of the verses the reference names, to be marked on the page.
    pub named: bool,
    /// This Bible leaves the verse out; the words are another Bible's, and this is which.
    pub from: Option<String>,
}
crate::stored!(struct ChapterVerse { number, text, named, from });

/// One passage a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub place: String,
    /// The work it is in, with its author, title and year.
    pub work: String,
    pub author: String,
    pub title: String,
    pub year: Option<i32>,
    /// The headings above the passage, from the top of the work down to its own.
    pub path: Vec<String>,
    /// The page the matching piece is on, where the work has pages.
    pub page: Option<String>,
    pub citation: String,
    /// About forty words round the sentence that matches best.
    pub excerpt: String,
    /// Where in the excerpt the matches are: (start, length), counted in characters.
    pub marks: Vec<(u32, u32)>,
    /// A few words of the best sentence, to find it by on the page.
    pub anchor: String,
    /// The piece of the passage that matched, to open a long passage there. None for a passage
    /// found because it is on a Bible text and not by its words.
    pub piece: Option<u32>,
}
crate::stored!(struct SearchHit { place, work, author, title, year, path, page, citation, excerpt, marks, anchor, piece });

/// One verse a search of a Bible found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerseFound {
    /// "Psalm 23:1".
    pub reference: String,
    pub excerpt: String,
    /// Where in the excerpt the matches are: (start, length), counted in characters.
    pub marks: Vec<(u32, u32)>,
}
crate::stored!(struct VerseFound { reference, excerpt, marks });

// ------------------------------------------------------------------------------------------
// The books: the shelves, the works on them, a passage, the glossary.

/// A shelf a reader can say they favour, and how it is put to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfName {
    pub id: String,
    pub name: String,
}
crate::stored!(struct ShelfName { id, name });

/// Every work a reader may see, by shelf, and the Bibles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryListing {
    pub shelves: Vec<ShelfListed>,
    pub bibles: Vec<BibleListed>,
}
crate::stored!(struct LibraryListing { shelves, bibles });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfListed {
    pub id: String,
    pub name: String,
    /// The works listed singly, oldest first.
    pub works: Vec<WorkListed>,
    /// An author with several works on this shelf is one entry that opens.
    pub groups: Vec<AuthorGroup>,
}
crate::stored!(struct ShelfListed { id, name, works, groups });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkListed {
    pub id: String,
    pub author: String,
    pub title: String,
    pub year: Option<i32>,
    /// The tradition it is written from: "Reformed (Presbyterian)".
    pub tradition: String,
    pub words: u32,
    /// Of a commentary: the books of the Bible it covers, in words ("Genesis–Joshua, Psalms").
    pub covers: Option<String>,
    /// Of a commentary: those books by their number in the Bible, in order.
    pub books: Vec<u32>,
    /// Of a collection of sermons: how many.
    pub sermons: Option<u32>,
}
crate::stored!(struct WorkListed { id, author, title, year, tradition, words, covers, books, sermons });

/// The works of one author on one shelf, gathered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorGroup {
    pub author: String,
    pub works: Vec<WorkListed>,
    pub words: u32,
    /// The books of the Bible the works cover between them, if any is a commentary.
    pub covers: Option<String>,
}
crate::stored!(struct AuthorGroup { author, works, words, covers });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibleListed {
    pub id: String,
    pub label: String,
    pub note: Option<String>,
}
crate::stored!(struct BibleListed { id, label, note });

/// A passage for the side panel: a division of a work with its text, where it is, and what is
/// around it. A whole work is given the same way, as its outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassagePage {
    pub id: String,
    pub heading: String,
    /// The way down to it: the work, then each division above it, then itself.
    pub path: Vec<PlaceNamed>,
    pub citation: String,
    /// As it is listed under an answer's Sources.
    pub source: String,
    pub words: u32,
    /// Its text. One too long to show whole is cut, and lists the divisions under it.
    pub markdown: String,
    pub children: Vec<Division>,
    /// The passages before and after it at its level.
    pub previous: Option<PlaceNamed>,
    pub next: Option<PlaceNamed>,
    /// This is a whole work, shown as its outline.
    pub whole_work: bool,
}
crate::stored!(struct PassagePage { id, heading, path, citation, source, words, markdown, children, previous, next, whole_work });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceNamed {
    pub id: String,
    pub heading: String,
}
crate::stored!(struct PlaceNamed { id, heading });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Division {
    pub id: String,
    pub heading: String,
    pub words: u32,
}
crate::stored!(struct Division { id, heading, words });

/// A term of the glossary, defined in the words of the library's own authors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlossaryTerm {
    pub id: String,
    pub term: String,
    /// The other forms it goes by: "infralapsarian", "sublapsarianism".
    pub other_names: Vec<String>,
    /// Which group it belongs to ("theology", "bible", "church", "latin") and that group's name.
    pub group: String,
    pub group_name: String,
    /// Whether answers mark it. Everyday words with a theological sense (grace, faith) are in
    /// the glossary and not marked.
    pub underlined: bool,
    pub related: Vec<RelatedTerm>,
    pub definitions: Vec<Definition>,
    /// Which definition the small card shows, by its number.
    pub short: u32,
}
crate::stored!(struct GlossaryTerm { id, term, other_names, group, group_name, underlined, related, definitions, short });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelatedTerm {
    pub id: String,
    /// Its name; None when the glossary has no such term.
    pub term: Option<String>,
    /// Whether the reader can see a definition of it, and so can be sent to it.
    pub shown: bool,
}
crate::stored!(struct RelatedTerm { id, term, shown });

/// One definition: an author's exact words, and where they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub place: String,
    pub quote: String,
    pub citation: String,
    pub author: String,
    pub title: String,
    /// Its number among the term's definitions, from 0.
    pub number: u32,
    /// The work it is quoted from, and who that work may be shown to.
    pub work: String,
    pub marks: Marks,
}
crate::stored!(struct Definition { place, quote, citation, author, title, number, work, marks });

// ------------------------------------------------------------------------------------------
// Scripture: the books of a Bible, and what the library has on a passage.

/// One book of one Bible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibleBook {
    pub name: String,
    /// Its place among the sixty-six: Genesis is 1, Matthew 40.
    pub number: u32,
    pub old_testament: bool,
    /// How many verses each chapter has, in order.
    pub verses: Vec<u32>,
}
crate::stored!(struct BibleBook { name, number, old_testament, verses });

/// A commentary section or a sermon on a passage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnPassage {
    pub place: String,
    pub work: String,
    /// A sermon preached on the text; otherwise commentary.
    pub sermon: bool,
    pub author: String,
    pub title: String,
    /// The passage it is on, as written.
    pub span: String,
    pub citation: String,
    pub words: u32,
    /// Who its work may be shown to.
    pub marks: Marks,
}
crate::stored!(struct OnPassage { place, work, sermon, author, title, span, citation, words, marks });

/// A section of a confession or catechism that gives a verse of a passage as a proof text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardCiting {
    pub place: String,
    pub work: String,
    /// "Westminster Standards", "Three Forms of Unity", "Other confessions".
    pub group: String,
    pub citation: String,
    /// The footnote's label: "2.1a".
    pub marker: Option<String>,
    /// The words the footnote is attached to.
    pub clause: Option<String>,
    /// The verses cited, as written.
    pub span: String,
    /// Who its work may be shown to.
    pub marks: Marks,
}
crate::stored!(struct StandardCiting { place, work, group, citation, marker, clause, span, marks });

/// One footnote of a section of the confessions, with its proof texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofNote {
    pub place: String,
    pub marker: Option<String>,
    pub clause: Option<String>,
    pub texts: Vec<ProofText>,
}
crate::stored!(struct ProofNote { place, marker, clause, texts });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofText {
    /// "Romans 8:28–30".
    pub reference: String,
    /// Its first verses, in full.
    pub verses: Vec<ProofVerse>,
    /// How many more verses it has than are shown.
    pub more: u32,
}
crate::stored!(struct ProofText { reference, verses, more });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofVerse {
    pub chapter: u32,
    pub verse: u32,
    pub text: String,
    /// This Bible leaves the verse out; the words are from the Bible that has it.
    pub omitted: bool,
}
crate::stored!(struct ProofVerse { chapter, verse, text, omitted });

// ------------------------------------------------------------------------------------------
// What cites a passage.

/// One work that cites a passage, with the places in it that do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitedWork {
    pub work: String,
    pub author: String,
    pub title: String,
    pub year: Option<i32>,
    /// The shelf it is on: "standards", "systematics/reformed".
    pub shelf: String,
    /// Who this work may be shown to.
    pub marks: Marks,
    /// The first few places that cite the passage: those that cite it most often first, then
    /// those that cite fewest other verses.
    pub places: Vec<CitedPlace>,
    /// How many more places in this work cite it.
    pub more: u32,
}
crate::stored!(struct CitedWork { work, author, title, year, shelf, marks, places, more });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitedPlace {
    pub place: String,
    /// A proof text under a confession's paragraph; otherwise a reference in a work's prose.
    pub proof: bool,
    /// A proof text's footnote label: "2.1a".
    pub marker: Option<String>,
    pub citation: String,
    /// The verses cited, as written: "Romans 8:28–30".
    pub span: String,
    /// The words the proof text is given for, or the words around the reference.
    pub words: String,
    /// How many times this place cites the passage.
    pub times: u32,
    /// How many verses this place cites in all: one that cites forty is citing in passing.
    pub cites: u32,
}
crate::stored!(struct CitedPlace { place, proof, marker, citation, span, words, times, cites });

// ------------------------------------------------------------------------------------------
// Names: the people, places and events the Bible names. These types stand on their own, so
// that anything that shows a person, a place or events (a reader's page, a public page) can use
// them. What the library finds and what a reader is shown have the same shape; whatever comes
// from a work carries that work's `Marks`, and a part withholds it before it is shown.

/// Whose data each kind of name is, said wherever it is shown.
pub const PEOPLE_CREDIT: &str = "People: Theographic Bible Metadata (CC BY-SA 4.0)";
pub const PLACES_CREDIT: &str = "Places: OpenBible.info (CC BY 4.0)";
pub const EVENTS_CREDIT: &str = "Events: Theographic Bible Metadata (CC BY-SA 4.0)";
pub const CHURCH_CREDIT: &str = "Church history: Theo";
/// Which chronology the Bible's dates follow, said beside any timeline of them.
pub const CHRONOLOGY: &str = "Theographic's biblical dates follow one chronology, Ussher's as revised by Floyd Nolen Jones (creation in 4004 BC, the Exodus in 1491 BC, Solomon's death in 975 BC); others date many events differently, and the disputed ones show each proposal.";

/// A person the Bible names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BiblePerson {
    /// The name the library keeps them under: "abraham_58". Names alone do not tell people
    /// apart: there are ten Josephs.
    pub id: String,
    pub name: String,
    /// Told apart from others of the name: "Joseph (Mary's Husband)".
    pub title: String,
    /// Other names, separated by commas: "Abram".
    pub aka: String,
    /// "Male", "Female", or empty.
    pub gender: String,
    /// How many verses name them.
    pub verses: u32,
}
crate::stored!(struct BiblePerson { id, name, title, aka, gender, verses });

/// One person and their immediate family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Family {
    pub person: BiblePerson,
    /// How many ancestors and descendants are known, in every generation.
    pub ancestors: u32,
    pub descendants: u32,
    /// Each list has the most named first.
    pub parents: Vec<Relative>,
    pub spouses: Vec<Relative>,
    pub children: Vec<Relative>,
    pub siblings: Vec<Relative>,
    /// The titles of the other parents and shared parents the relatives mention, by id.
    pub names: Vec<(String, String)>,
}
crate::stored!(struct Family { person, ancestors, descendants, parents, spouses, children, siblings, names });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relative {
    pub person: BiblePerson,
    pub ancestors: u32,
    pub descendants: u32,
    /// The references the tie rests on: "Genesis 20:12".
    pub references: Vec<String>,
    /// Whether those references state the tie, or are only where both are named together.
    pub stated: bool,
    /// A note on an inference, an ambiguity or a competing reading.
    pub note: Option<String>,
    /// Of a child: their other parent, by id.
    pub with: Option<String>,
    /// Of a brother or sister: a half one (true), a full one (false), or not known.
    pub half: Option<bool>,
    /// Of a brother or sister: the parents they share, by id.
    pub via: Vec<String>,
}
crate::stored!(struct Relative { person, ancestors, descendants, references, stated, note, with, half, via });

/// A place the Bible names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The name the library keeps it under: "philippi", "red-sea-1".
    pub id: String,
    pub name: String,
    /// What sort of place: settlement, region, mountain, river.
    pub kind: String,
    /// Where it most likely was; None when nobody knows.
    pub at: Option<Site>,
    /// How exactly that spot is known, in metres.
    pub precision_m: Option<u32>,
    /// Other places it has been said to be, the likeliest first.
    pub others: Vec<Site>,
    /// How many verses name it.
    pub verses: u32,
}
crate::stored!(struct Place { id, name, kind, at, precision_m, others, verses });

/// One identification of a Bible place with a spot on the ground.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// The spot's modern name: "Tell Balata".
    pub site: String,
    /// In millionths of a degree, east and north; west and south are negative.
    pub longitude: i32,
    pub latitude: i32,
    /// How sure the identification is, from 0 to 1000 (1000: no real doubt).
    pub score: u32,
}
crate::stored!(struct Site { site, longitude, latitude, score });

/// How sure an identification is, in a word; None is a place nobody has located.
pub fn certainty(score: Option<u32>) -> &'static str {
    match score {
        None => "not located",
        Some(900..) => "certain",
        Some(500..) => "probable",
        Some(200..) => "possible",
        Some(_) => "uncertain",
    }
}

/// A place with the verses of a passage that name it, as (chapter, verse). Empty when the
/// place was asked for by name and not found through a passage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceHere {
    pub place: Place,
    pub here: Vec<(u32, u32)>,
}
crate::stored!(struct PlaceHere { place, here });

/// A person with the verses of a passage that name them, as (chapter, verse).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonHere {
    pub person: BiblePerson,
    pub here: Vec<(u32, u32)>,
}
crate::stored!(struct PersonHere { person, here });

/// Everyone and everywhere a passage names, each in the order they first appear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterNames {
    pub people: Vec<PersonHere>,
    pub places: Vec<PlaceHere>,
}
crate::stored!(struct ChapterNames { people, places });

/// What one Bible dictionary says under a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictionaryEntry {
    /// Where the entry is in the library, to open it.
    pub place: String,
    pub work: String,
    /// How the dictionary is named: "Easton".
    pub by: String,
    pub title: String,
    /// From the dictionary of what names mean, the meaning itself; None for an ordinary
    /// dictionary, whose entry is opened to be read.
    pub meaning: Option<String>,
    /// Who the dictionary may be shown to.
    pub marks: Marks,
}
crate::stored!(struct DictionaryEntry { place, work, by, title, meaning, marks });

/// The verses that name someone or somewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerseList {
    pub count: u32,
    /// The chapters they run from and to: "Acts 4 – Colossians 4".
    pub span: String,
    /// False for God, Jesus and the Holy Spirit, who are named in most of the Bible: only the
    /// count and span are given.
    pub listed: bool,
    pub groups: Vec<BookVerses>,
    /// The first few verses in full.
    pub shown: Vec<QuotedVerse>,
}
crate::stored!(struct VerseList { count, span, listed, groups, shown });

/// The verses of one book, with verses in a row joined: "13:1–3", "13:52–14:2".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookVerses {
    pub book: String,
    pub runs: Vec<String>,
    pub count: u32,
}
crate::stored!(struct BookVerses { book, runs, count });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotedVerse {
    /// "Acts 13:2".
    pub reference: String,
    pub book: String,
    /// Empty where the Bible quoted from lacks the verse.
    pub text: String,
}
crate::stored!(struct QuotedVerse { reference, book, text });

/// Everything a person's page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonPage {
    /// The title is the page's: "God (Yahweh)".
    pub person: BiblePerson,
    /// Their other names, each once.
    pub other_names: Vec<String>,
    /// God, Jesus or the Holy Spirit.
    pub divine: bool,
    /// How many others go by the name: a dictionary entry may be about one of them.
    pub namesakes: u32,
    pub entries: Vec<DictionaryEntry>,
    /// Whether there is any family to show.
    pub family: bool,
    /// The located places named in the same verses, the most often first. Being named together
    /// is not a claim that the person was there.
    pub places: Vec<PlaceWith>,
    pub verse_list: VerseList,
    pub events: Vec<TimelineEvent>,
}
crate::stored!(struct PersonPage { person, other_names, divine, namesakes, entries, family, places, verse_list, events });

/// A place named in the same verses as a person, and in how many.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceWith {
    pub place: Place,
    pub together: u32,
}
crate::stored!(struct PlaceWith { place, together });

/// A person named in the same verses as a place, and in how many.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonWith {
    pub id: String,
    pub title: String,
    pub verses: u32,
    pub together: u32,
}
crate::stored!(struct PersonWith { id, title, verses, together });

/// One place: where it is thought to be, every verse that names it, and its dictionary entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceDetail {
    pub place: Place,
    /// Every verse naming it: "Acts 16:12".
    pub verses: Vec<String>,
    pub entries: Vec<DictionaryEntry>,
}
crate::stored!(struct PlaceDetail { place, verses, entries });

/// Everything a place's page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacePage {
    pub place: Place,
    pub entries: Vec<DictionaryEntry>,
    /// The people named in the same verses, the most often first.
    pub people: Vec<PersonWith>,
    pub verse_list: VerseList,
    pub events: Vec<TimelineEvent>,
}
crate::stored!(struct PlacePage { place, entries, people, verse_list, events });

/// An event or a period of history, as a timeline draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineEvent {
    /// The name the library keeps it under: "exodus-from-egypt".
    pub id: String,
    pub title: String,
    pub kind: HistoryKind,
    /// Of a period: which history it belongs to.
    pub period_of: Option<HistoryKind>,
    /// Years BC are negative, and there is no year 0. None when no date is given at all.
    pub year: Option<i32>,
    /// The last year, of something that lasted; None for a single moment.
    pub end_year: Option<i32>,
    /// The date is approximate: written "c."
    pub about: bool,
    /// The earliest and latest year of all the dates proposed.
    pub lo: Option<i32>,
    pub hi: Option<i32>,
    /// Where scholars differ, each date proposed and on what ground.
    pub proposals: Vec<DateProposal>,
    /// From 1, minor, to 3, major: which stay labelled when the timeline is seen from afar.
    pub weight: u32,
    /// Its place in the order of history.
    pub seq: u32,
}
crate::stored!(struct TimelineEvent { id, title, kind, period_of, year, end_year, about, lo, hi, proposals, weight, seq });

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HistoryKind {
    /// An event the Bible tells.
    Bible,
    /// An event of church history.
    Church,
    /// A stretch of years with a name: "The patriarchs".
    Period,
}
crate::stored!(enum HistoryKind { Bible, Church, Period });

impl HistoryKind {
    /// The word the library and the pages use for it.
    pub fn word(self) -> &'static str {
        match self {
            HistoryKind::Bible => "bible",
            HistoryKind::Church => "church",
            HistoryKind::Period => "period",
        }
    }
    pub fn from_word(word: &str) -> Option<HistoryKind> {
        [HistoryKind::Bible, HistoryKind::Church, HistoryKind::Period].into_iter().find(|k| k.word() == word)
    }
    /// Whose data an event of this kind is.
    pub fn credit(self) -> &'static str {
        if self == HistoryKind::Church { CHURCH_CREDIT } else { EVENTS_CREDIT }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateProposal {
    pub year: i32,
    /// Whose date it is: "Ussher's date".
    pub label: String,
    pub basis: String,
    pub about: bool,
}
crate::stored!(struct DateProposal { year, label, basis, about });

/// A year as it is written: -1491 is "1491 BC"; 30 is "30", or "AD 30" with `era`; "c. " first
/// when the date is approximate.
pub fn year_text(year: i32, about: bool, era: bool) -> String {
    let c = if about { "c. " } else { "" };
    if year < 0 {
        alloc::format!("{c}{} BC", -(year as i64))
    } else if era {
        alloc::format!("{c}AD {year}")
    } else {
        alloc::format!("{c}{year}")
    }
}

/// An event's date in words: "c. 1491 BC", "1055–1015 BC", "4 BC – AD 30", "AD 70",
/// "1643–1653". Empty for an event with no date.
pub fn date_text(event: &TimelineEvent) -> String {
    let Some(y) = event.year else { return String::new() };
    let (z, about) = (event.end_year, event.about);
    // "AD" is written for the first thousand years, where a bare number could be misread.
    let era = z.unwrap_or(y) < 1000 && y > 0;
    let c = if about { "c. " } else { "" };
    match z {
        None => year_text(y, about, era),
        Some(z) if y < 0 && z < 0 => alloc::format!("{c}{}–{} BC", -(y as i64), -(z as i64)),
        Some(z) if y < 0 => alloc::format!("{} – {}", year_text(y, about, false), year_text(z, false, true)),
        Some(z) => alloc::format!("{c}{}{y}–{z}", if era { "AD " } else { "" }),
    }
}

/// What a timeline draws: the events, each once; the periods named, or else those the events
/// begin in; and the names asked for that are no event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timeline {
    pub events: Vec<TimelineEvent>,
    pub periods: Vec<TimelineEvent>,
    pub missing: Vec<String>,
    /// Whose data is shown.
    pub credits: Vec<String>,
}
crate::stored!(struct Timeline { events, periods, missing, credits });

/// One event in full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventFull {
    pub event: TimelineEvent,
    /// A line about the event, or about its date.
    pub note: Option<String>,
    /// The verses that tell it, by book.
    pub verses: Vec<BookVerses>,
    pub verse_count: u32,
    /// The first run of those verses, as a reference to open: "Exodus 12:31–42".
    pub passage: String,
    /// Who took part, as (id, title).
    pub people: Vec<(String, String)>,
    pub places: Vec<Place>,
    /// Church history: the passages of the library's works it is told from. None for an event
    /// that cites none at all.
    pub sources: Option<Vec<EventSource>>,
}
crate::stored!(struct EventFull { event, note, verses, verse_count, passage, people, places, sources });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSource {
    pub place: String,
    pub citation: String,
    pub work: String,
    /// Who that work may be shown to.
    pub marks: Marks,
}
crate::stored!(struct EventSource { place, citation, work, marks });

// ---------------------------------------------------------------- gathering, for the parts that show maps and timelines
// Pure: the same places and events from the same library. Used by `browsing/names` and by the
// public page's lookups, so that a picture on a public page shows what the reader's own page does.

/// The places asked for by name, then those the passages name; each once, where it first came.
/// A place that several of the passages name is given once, with every verse of them that names
/// it. And the names that are no place.
pub fn gather_places(library: &dyn crate::Library, names: &[String], on: &[crate::Reference]) -> (Vec<PlaceHere>, Vec<String>) {
    let (found, missing) = library.places_named(names);
    let mut in_passages: Vec<PlaceHere> = Vec::new();
    for there in on.iter().flat_map(|on| library.places_in(on)) {
        match in_passages.iter_mut().find(|have| have.place.id == there.place.id) {
            Some(have) => have.here.extend(there.here),
            None => in_passages.push(there),
        }
    }
    let mut places: Vec<PlaceHere> = Vec::new();
    for there in found.into_iter().map(|place| PlaceHere { place, here: Vec::new() }).chain(in_passages) {
        if !places.iter().any(|have| have.place.id == there.place.id) {
            places.push(there);
        }
    }
    (places, missing)
}

/// No more than this many events from a search by words.
const MOST_FROM_A_SEARCH: usize = 40;

/// The events found each way that was asked for, each once; the periods asked for and any
/// found, or else those the dated events begin in; the names that are no event.
pub fn gather_timeline(library: &dyn crate::Library, events: &[String], periods: &[String], on: &[crate::Reference], words: &str, kind: Option<HistoryKind>, between: Option<(i32, i32)>) -> Timeline {
    let (mut found, mut missing) = library.events_named(events);
    // The events of all the passages together, in the order of history.
    let mut in_passages = once(on.iter().flat_map(|on| library.events_in(on, kind)).collect());
    in_passages.sort_by_key(|e| e.seq);
    found.extend(in_passages);
    if let Some((a, b)) = between {
        found.extend(library.events_between(a.min(b), a.max(b), kind));
    }
    if !words.is_empty() {
        found.extend(library.events_matching(words, kind).into_iter().take(MOST_FROM_A_SEARCH));
    }
    let (named, no_such_period) = library.events_named(periods);
    missing.extend(no_such_period);

    let found = once(found);
    let (bands, shown): (Vec<TimelineEvent>, Vec<TimelineEvent>) = found.into_iter().partition(|e| e.kind == HistoryKind::Period);
    let mut kinds: Vec<HistoryKind> = shown.iter().map(|e| e.kind).collect();
    let mut bands = once(named.into_iter().chain(bands).collect());
    let begun: Vec<i32> = shown.iter().filter_map(|e| e.year).collect();
    if let (true, Some(first), Some(last)) = (bands.is_empty(), begun.iter().min(), begun.iter().max()) {
        let begins_in = |p: &TimelineEvent| begun.iter().any(|y| p.year.is_some_and(|from| from <= *y) && p.end_year.is_some_and(|to| *y <= to));
        bands = library.events_between(*first, *last, Some(HistoryKind::Period)).into_iter().filter(begins_in).collect();
    }
    kinds.extend(bands.iter().filter_map(|b| b.period_of));
    let mut credits: Vec<String> = [HistoryKind::Bible, HistoryKind::Church].into_iter().filter(|k| kinds.contains(k)).map(|k| String::from(k.credit())).collect();
    if credits.is_empty() {
        credits.push(String::from(HistoryKind::Bible.credit()));
    }
    Timeline { events: shown, periods: bands, missing, credits }
}

/// Each event once, where it first came.
fn once(events: Vec<TimelineEvent>) -> Vec<TimelineEvent> {
    let mut out: Vec<TimelineEvent> = Vec::new();
    for e in events {
        if !out.iter().any(|have| have.id == e.id) {
            out.push(e);
        }
    }
    out
}

/// A text as the original's refusals quote it: 'so', or "so" when it has an apostrophe in it.
pub fn quoted(text: &str) -> String {
    let mark = if text.contains('\'') && !text.contains('"') { '"' } else { '\'' };
    let mut out = String::from(mark);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c == mark => {
                out.push('\\');
                out.push(c)
            }
            c => out.push(c),
        }
    }
    out.push(mark);
    out
}
