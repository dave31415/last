//! The library adapter: Theo's library, read from the real index.
//!
//! Theo's parts look things up in the library through the `shared::Library` trait and never see
//! what is behind it. This is what is behind it: the index the original Theo builds
//! (`data/theology.db`) and what its catalog says of each work (`data/catalog.json`). It is
//! ordinary code outside Theo's border, so the rules for parts do not apply to it.
//!
//! It finds and never decides: no lookup is told who is asking. Everything that comes from a
//! work carries that work's marks, and the part that asked does the withholding.
//!
//! Search by meaning (`meaning`, `embed`) uses the vectors the original made of every piece of
//! the library, kept beside the index, and the original's own model to embed a query. They are
//! read when the first search needs them, once in a process. Without them every search is by
//! words, as in the original.
//!
//! `listing`, `page`, `finding` and `excerpt` answer what the pages read (the list of the
//! library, a passage for the side panel, the reader's search). `books` keeps the lookups the
//! AI agent's tool uses.

pub mod bible;
pub mod books;
pub mod catalog;
pub mod cite;
pub mod cited;
pub mod embed;
pub mod events;
pub mod excerpt;
pub mod finding;
pub mod index;
pub mod jev;
pub mod listing;
pub mod meaning;
pub mod names;
pub mod page;
pub mod people;
pub mod places;
pub mod scripture;
pub mod st;
mod st_names;
mod st_scripture;
pub mod verselist;

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use rusqlite::Connection;
use shared::{BibleListed, GlossaryTerm, OnPassage, PageFound, ProofFound, Shelf, StandardCiting, VerseFound, WorkFound};
use shared::{AgentFound, BiblePerson, CitedWork, EventFull, Family, HistoryKind, Library, LibraryLine, NameRecord, PersonHere, PersonPage, Place, PlaceDetail, PlaceHere, PlacePage, Reference, SearchHit, SearchWithin, TimelineEvent, Verse, Work, WrittenOn};

pub(crate) use books::fts_query as fts_words;

pub struct IndexLibrary {
    db: Connection,
    catalog: catalog::Catalog,
    /// The list of works is asked for with nearly every request and never changes.
    works: OnceCell<Vec<Work>>,
    /// So do the fuller list of works and the glossary, each of which reads through much of the index.
    works_in_full: OnceCell<Vec<WorkFound>>,
    glossary: OnceCell<Vec<GlossaryTerm>>,
    /// The folder the library is in, for the agent's lookups: each is run on the index seen
    /// without some works, and such a view is opened once and kept.
    data: PathBuf,
    without: RefCell<BTreeMap<String, Rc<Connection>>>,
    /// The vectors and the model for search by meaning, when the first search asks for them.
    meaning: OnceCell<Option<Arc<meaning::Meaning>>>,
    /// Jev, the judging service, for the agent's `topic` and `search --rerank`: asked only when
    /// the host says so (`ask_jev`), so that a test or a comparison never spends money by accident.
    judge: Option<jev::Judge>,
}

impl IndexLibrary {
    /// Open the library in a data folder holding `theology.db` and `catalog.json`.
    pub fn open(data: &Path) -> Result<IndexLibrary, String> {
        Ok(IndexLibrary { db: index::open(&data.join("theology.db"))?, catalog: catalog::Catalog::load(&data.join("catalog.json"))?, works: OnceCell::new(), works_in_full: OnceCell::new(), glossary: OnceCell::new(), data: data.to_path_buf(), without: RefCell::default(), meaning: OnceCell::new(), judge: None })
    }

    /// Search by meaning, if the vectors and the model are in the data folder and belong to this
    /// build of the index. Read the first time; a host may ask at start, so no reader waits.
    pub fn meaning(&self) -> Option<&meaning::Meaning> {
        self.meaning.get_or_init(|| meaning::of(&self.data, &self.db)).as_deref()
    }

    /// Let the agent's `topic` and `search --rerank` ask Jev, as the original's do. Its answers
    /// are remembered beside the index. Without a key, they do as without Jev, and say so.
    pub fn ask_jev(&mut self, settings: jev::Settings) {
        self.judge = Some(jev::Judge::new(settings, &self.data));
    }

    /// Jev, if it is to be asked: what it has cost so far.
    pub fn judge(&self) -> Option<&jev::Judge> {
        self.judge.as_ref()
    }

    /// Which build of the index this is.
    pub fn build_id(&self) -> String {
        index::one(&self.db, "SELECT value FROM meta WHERE key='build_id'", [], |r| index::text(r, "value")).unwrap_or_default()
    }
}

impl IndexLibrary {
    /// The index as it is without these works: views named as the tables are, which the database
    /// looks in first, show only the other works (the original's `st` hides works the same way).
    /// Works the catalog does not know are left out for everyone.
    fn seen_without(&self, leave_out: &[String]) -> Result<Rc<Connection>, String> {
        let mut hidden: Vec<String> = leave_out.to_vec();
        hidden.extend(index::works(&self.db).into_iter().map(|w| w.id).filter(|id| !self.catalog.works.contains_key(id)));
        hidden.sort();
        hidden.dedup();
        if let Some(bad) = hidden.iter().find(|w| w.is_empty() || !w.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')) {
            return Err(format!("`{bad}` is not the name of a work"));
        }
        let key = hidden.join(",");
        if let Some(db) = self.without.borrow().get(&key) {
            return Ok(db.clone());
        }
        let db = index::open(&self.data.join("theology.db"))?;
        if !hidden.is_empty() {
            let ids = hidden.iter().map(|w| format!("'{w}'")).collect::<Vec<_>>().join(",");
            let work_of = "substr(node_id, 1, instr(node_id || '.', '.') - 1)";
            let mut views = format!(
                "CREATE TEMP VIEW works AS SELECT * FROM main.works WHERE id NOT IN ({ids});
                 CREATE TEMP VIEW nodes AS SELECT * FROM main.nodes WHERE work_id NOT IN ({ids});
                 CREATE TEMP VIEW chunks AS SELECT * FROM main.chunks WHERE {work_of} NOT IN ({ids});");
            for table in ["passages", "citations"] {
                if index::one(&db, "SELECT 1 AS yes FROM main.sqlite_master WHERE name=?", [table], |r| index::number(r, "yes")).is_some() {
                    views.push_str(&format!("CREATE TEMP VIEW {table} AS SELECT * FROM main.{table} WHERE work_id NOT IN ({ids});"));
                }
            }
            db.execute_batch(&views).map_err(|e| format!("could not leave works out of the index: {e}"))?;
        }
        let db = Rc::new(db);
        self.without.borrow_mut().insert(key, db.clone());
        Ok(db)
    }
}

impl Library for IndexLibrary {
    fn shelves(&self) -> Vec<Shelf> {
        listing::shelves(&self.catalog)
    }
    fn works_in_full(&self) -> Vec<WorkFound> {
        self.works_in_full.get_or_init(|| listing::works_in_full(&self.db, &self.catalog)).clone()
    }
    fn bibles(&self) -> Vec<BibleListed> {
        listing::bibles(&self.catalog)
    }
    fn books_in_words(&self, books: &[u32]) -> String {
        listing::books_in_words(books)
    }
    fn page(&self, place: &str, piece: Option<u32>) -> Option<PageFound> {
        page::page(&self.db, &self.catalog, place, piece)
    }
    fn glossary(&self) -> Vec<GlossaryTerm> {
        self.glossary.get_or_init(|| listing::glossary(&self.db, &self.catalog)).clone()
    }
    fn glossary_groups(&self) -> Vec<(String, String)> {
        listing::glossary_groups()
    }
    fn works(&self) -> Vec<Work> {
        self.works.get_or_init(|| books::works(&self.db, &self.catalog)).clone()
    }
    fn outline(&self, work: &str) -> Vec<LibraryLine> {
        books::outline(&self.db, &self.catalog, work)
    }
    fn citation(&self, place: &str) -> Option<String> {
        index::node(&self.db, place).map(|_| cite::cite(&self.db, &self.catalog, place, None))
    }
    fn source_line(&self, place: &str) -> Option<String> {
        cite::source_line(&self.db, &self.catalog, place)
    }
    fn glossary_terms(&self) -> Vec<LibraryLine> {
        books::glossary_terms(&self.db)
    }
    fn glossary_entry(&self, term: &str) -> Vec<LibraryLine> {
        books::glossary_entry(&self.db, &self.catalog, term)
    }

    fn book_names(&self) -> Vec<(String, String)> {
        bible::book_names()
    }
    fn book_spellings(&self) -> (Vec<String>, Vec<String>) {
        bible::book_spellings()
    }
    fn book_number(&self, book: &str) -> Option<u32> {
        bible::from_display(book).and_then(bible::ord)
    }
    fn references(&self, written: &str) -> Result<Vec<Reference>, String> {
        scripture::references(written)
    }
    fn typed_reference(&self, typed: &str) -> Option<(String, bool)> {
        scripture::typed_reference(typed)
    }
    fn listed_on(&self, references: &[Reference]) -> Vec<OnPassage> {
        scripture::listed_on(&self.db, &self.catalog, references)
    }
    fn standards_citing(&self, references: &[Reference]) -> Vec<StandardCiting> {
        cited::standards_citing(&self.db, &self.catalog, references)
    }
    fn proofs_under(&self, place: &str) -> Option<(String, Vec<ProofFound>)> {
        cited::proofs_under(&self.db, place)
    }
    fn bible_outline(&self, bible: &str) -> Vec<(String, Vec<u32>)> {
        scripture::bible_outline(&self.db, &self.catalog, bible)
    }
    fn understand(&self, typed: &str) -> Option<Reference> {
        scripture::understand(&self.db, typed)
    }
    fn verses(&self, reference: &Reference, bible: &str) -> Vec<Verse> {
        scripture::verses(&self.db, &self.catalog, reference, bible)
    }
    fn fills_gaps_from(&self, bible: &str) -> Option<String> {
        scripture::fills_gaps_from(&self.catalog, bible)
    }
    fn written_on(&self, reference: &Reference) -> Vec<WrittenOn> {
        scripture::written_on(&self.db, &self.catalog, reference)
    }
    fn introductions_to(&self, book: &str) -> Vec<WrittenOn> {
        scripture::introductions_to(&self.db, &self.catalog, book)
    }

    fn cited_by(&self, reference: &Reference, proofs: bool, prose: bool, per_work: u32) -> Vec<CitedWork> {
        cited::cited_by(&self.db, &self.catalog, reference, proofs, prose, per_work)
    }
    fn names_in(&self, reference: &Reference) -> Vec<NameRecord> {
        names::names_in(&self.db, &self.catalog, reference)
    }
    fn find_names(&self, words: &str) -> Vec<NameRecord> {
        names::find_names(&self.db, &self.catalog, words)
    }
    fn person(&self, who: &str, bible: &str) -> Option<NameRecord> {
        names::person(&self.db, &self.catalog, who, bible)
    }
    fn family(&self, who: &str) -> Option<NameRecord> {
        names::family(&self.db, &self.catalog, who)
    }
    fn place(&self, place: &str, bible: &str) -> Option<NameRecord> {
        names::place(&self.db, &self.catalog, place, bible)
    }
    fn places_for(&self, places: &[String], reference: Option<&Reference>) -> Vec<NameRecord> {
        names::places_for(&self.db, &self.catalog, places, reference)
    }
    fn event(&self, event: &str) -> Option<NameRecord> {
        names::event(&self.db, &self.catalog, event)
    }
    fn events_for(&self, events: &[String], periods: &[String], reference: Option<&Reference>, words: &str) -> Vec<NameRecord> {
        names::events_for(&self.db, &self.catalog, events, periods, reference, words)
    }

    fn people_like(&self, words: &str, most: u32) -> Vec<BiblePerson> {
        people::search(&self.db, words, most)
    }
    fn places_like(&self, words: &str, most: u32) -> Vec<Place> {
        places::search(&self.db, words, most)
    }
    fn family_of(&self, who: &str) -> Option<Family> {
        people::resolve(&self.db, who).and_then(|p| people::family(&self.db, &p.id))
    }
    fn person_page(&self, who: &str, bible: &str) -> Option<PersonPage> {
        people::page(&self.db, &self.catalog, who, bible)
    }
    fn people_in(&self, reference: &Reference) -> Vec<PersonHere> {
        people::in_passage(&self.db, reference)
    }
    fn places_named(&self, names: &[String]) -> (Vec<Place>, Vec<String>) {
        places::by_ids(&self.db, names)
    }
    fn places_in(&self, reference: &Reference) -> Vec<PlaceHere> {
        places::for_refs(&self.db, reference)
    }
    fn place_detail(&self, id: &str) -> Option<PlaceDetail> {
        places::detail(&self.db, &self.catalog, id)
    }
    fn place_page(&self, place: &str, bible: &str) -> Option<PlacePage> {
        places::page(&self.db, &self.catalog, place, bible)
    }
    fn events_named(&self, names: &[String]) -> (Vec<TimelineEvent>, Vec<String>) {
        events::by_ids(&self.db, names)
    }
    fn events_in(&self, reference: &Reference, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
        events::for_refs(&self.db, reference, kind)
    }
    fn events_between(&self, from: i32, to: i32, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
        events::in_range(&self.db, from, to, kind)
    }
    fn events_matching(&self, words: &str, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
        events::lookup(&self.db, words, kind)
    }
    fn event_full(&self, event: &str) -> Option<EventFull> {
        events::detail(&self.db, &self.catalog, event)
    }

    /// Plain words are searched for by words and by meaning; the flag says whether a quoted phrase was searched for exactly.
    fn search(&self, words: &str, within: &SearchWithin, leave_out: &[String], per_work: u32, most_works: u32) -> (bool, Vec<SearchHit>) {
        finding::search(&self.db, &self.catalog, self.meaning(), words, within, leave_out, per_work, most_works)
    }
    fn find_verses(&self, words: &str, bible: &str) -> (bool, Vec<VerseFound>) {
        scripture::find_verses(&self.db, &self.catalog, words, bible)
    }

    fn agent_lookup(&self, words: &[String], leave_out: &[String]) -> AgentFound {
        let db = match self.seen_without(leave_out) {
            Ok(db) => db,
            Err(why) => return AgentFound { text: format!("Error: {why}.\n"), works: Vec::new() },
        };
        let run = st::St { db: &db, catalog: &self.catalog, data: &self.data, meaning: self.meaning(), judge: self.judge.as_ref(), out: RefCell::default(), drawn: RefCell::default() };
        run.run(words);
        AgentFound { text: run.out.into_inner(), works: run.drawn.into_inner().into_iter().map(|w| (self.catalog.marks(&w), w)).map(|(marks, w)| (w, marks)).collect() }
    }
    fn stand_ins(&self) -> Vec<(String, String)> {
        self.catalog.works.iter().filter(|(_, e)| !e.alternative_to.is_empty()).map(|(id, e)| (id.clone(), e.alternative_to.clone())).collect()
    }
    /// The original has a written name for each work in its catalog; the copy of the catalog
    /// here does not, so this is made from the index: author, title, year.
    fn work_named(&self, work: &str) -> Option<String> {
        let w = index::work(&self.db, work)?;
        let by = if w.author.is_empty() { String::new() } else { format!("{}, ", w.author) };
        Some(format!("{by}{} ({})", w.title, w.year))
    }
}
