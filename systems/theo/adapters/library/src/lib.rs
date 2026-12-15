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
//! Not here yet: search by meaning. Every search is by words.

pub mod bible;
pub mod books;
pub mod catalog;
pub mod cite;
pub mod index;
pub mod names;
pub mod scripture;

use std::cell::OnceCell;
use std::path::Path;

use rusqlite::Connection;
use shared::{FamilyTree, Library, LibraryLine, MapPlace, NameRecord, TimelineEvent, PassageText, Reference, SearchHit, SearchWithin, Verse, Work, WrittenOn};

pub(crate) use books::fts_query as fts_words;

pub struct IndexLibrary {
    db: Connection,
    catalog: catalog::Catalog,
    /// The list of works is asked for with nearly every request and never changes.
    works: OnceCell<Vec<Work>>,
}

impl IndexLibrary {
    /// Open the library in a data folder holding `theology.db` and `catalog.json`.
    pub fn open(data: &Path) -> Result<IndexLibrary, String> {
        Ok(IndexLibrary { db: index::open(&data.join("theology.db"))?, catalog: catalog::Catalog::load(&data.join("catalog.json"))?, works: OnceCell::new() })
    }

    /// Which build of the index this is.
    pub fn build_id(&self) -> String {
        index::one(&self.db, "SELECT value FROM meta WHERE key='build_id'", [], |r| index::text(r, "value")).unwrap_or_default()
    }
}

impl Library for IndexLibrary {
    fn shelves(&self) -> Vec<LibraryLine> {
        books::shelves(&self.catalog)
    }
    fn works(&self) -> Vec<Work> {
        self.works.get_or_init(|| books::works(&self.db, &self.catalog)).clone()
    }
    fn outline(&self, work: &str) -> Vec<LibraryLine> {
        books::outline(&self.db, &self.catalog, work)
    }
    fn passage(&self, place: &str, part: Option<u32>) -> Option<PassageText> {
        books::passage(&self.db, &self.catalog, place, part)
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

    fn family_tree(&self, who: &str) -> Option<FamilyTree> {
        names::family_tree(&self.db, who)
    }
    fn map_places(&self, places: &[String], reference: Option<&Reference>) -> Vec<MapPlace> {
        names::map_places(&self.db, places, reference)
    }
    fn timeline(&self, events: &[String], periods: &[String], reference: Option<&Reference>, words: &str) -> Vec<TimelineEvent> {
        names::timeline(&self.db, events, periods, reference, words)
    }

    /// Every search here is by words, so the flag is always true.
    fn search(&self, words: &str, within: &SearchWithin, leave_out: &[String], per_work: u32, most_works: u32) -> (bool, Vec<SearchHit>) {
        (true, books::search(&self.db, &self.catalog, words, within, leave_out, per_work, most_works))
    }
    fn search_scripture(&self, words: &str, bible: &str) -> Vec<Verse> {
        scripture::search_scripture(&self.db, &self.catalog, words, bible)
    }
}
