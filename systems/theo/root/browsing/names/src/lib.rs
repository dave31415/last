#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
mod timeline;
pub use ports::{In, Out};

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use shared::{Answer, BrowseAnswer, ChapterNames, Library, Marks, NamesOp, PlaceHere, Reader, Reference, Reply};

// The people, places and events the Bible names. The library finds; it is never told who is
// asking, and hands back everything it has, each thing that comes from a work marked with who
// that work may go to. What this reader is shown is decided here, by `Seen`.

/// This part remembers nothing: every answer is read from the library afresh.
#[derive(Default)]
pub struct State;
shared::stored!(struct State;);

/// How many matches a search by name gives.
const PEOPLE_BESIDE_PLACES: u32 = 8;
const PLACES_BESIDE_PEOPLE: u32 = 6;
const PEOPLE_ALONE: u32 = 12;

/// What one reader may be shown.
struct Seen<'a> {
    reader: &'a Reader,
    /// The works kept from this reader, by where they are in the library.
    hidden: Vec<String>,
}

impl<'a> Seen<'a> {
    fn by(reader: &'a Reader, library: &dyn Library) -> Self {
        let hidden = library.works().into_iter().filter(|w| !w.marks.shown_to(reader)).map(|w| w.place).collect();
        Seen { reader, hidden }
    }
    /// May this reader be shown something marked so, from this work? Both must allow it: the
    /// marks it came with, and the work's own entry in the library.
    fn may_see(&self, marks: &Marks, work: &str) -> bool {
        marks.shown_to(self.reader) && !self.hidden.iter().any(|h| h == work)
    }
}

pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(r) = msg;
    let result = answer(r.op, &Seen::by(&r.reader, library), library).map(Answer::Browse);
    (state, vec![Out::RequestsReply(Reply { id: r.id, result })])
}

fn answer(op: NamesOp, seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    match op {
        NamesOp::Search { words } => {
            let words = some(&words, "Give q")?;
            Ok(BrowseAnswer::Found { people: library.people_like(words, PEOPLE_BESIDE_PLACES), places: library.places_like(words, PLACES_BESIDE_PEOPLE) })
        }
        NamesOp::People { words } => Ok(BrowseAnswer::Found { people: library.people_like(some(&words, "Give q")?, PEOPLE_ALONE), places: Vec::new() }),
        NamesOp::Family { who } => library.family_of(who.trim()).map(BrowseAnswer::Family).ok_or_else(|| no("person", &who)),
        NamesOp::PersonPage { who, bible } => {
            let bible = known_bible(&bible, library)?;
            let mut page = library.person_page(who.trim(), bible).ok_or_else(|| no("person", &who))?;
            page.entries.retain(|e| seen.may_see(&e.marks, &e.work));
            Ok(BrowseAnswer::PersonPage(page))
        }
        NamesOp::PlacesFor { places, reference } => {
            let named = given(places);
            if named.is_empty() && reference.trim().is_empty() {
                return Err("Give ids or ref".to_string());
            }
            let on = passage(&reference, library)?;
            let (found, missing) = library.places_named(&named);
            // Those asked for by name, then those the passage names; each once, where it first came.
            let named = found.into_iter().map(|place| PlaceHere { place, here: Vec::new() });
            let mut places: Vec<PlaceHere> = Vec::new();
            for there in named.chain(on.iter().flat_map(|on| library.places_in(on))) {
                if !places.iter().any(|have| have.place.id == there.place.id) {
                    places.push(there);
                }
            }
            Ok(BrowseAnswer::Map { places, missing })
        }
        NamesOp::Place { place } => {
            let mut found = library.place_detail(place.trim()).ok_or_else(|| no("place", &place))?;
            found.entries.retain(|e| seen.may_see(&e.marks, &e.work));
            Ok(BrowseAnswer::Place(found))
        }
        NamesOp::PlacePage { place, bible } => {
            let bible = known_bible(&bible, library)?;
            let mut page = library.place_page(place.trim(), bible).ok_or_else(|| no("place", &place))?;
            page.entries.retain(|e| seen.may_see(&e.marks, &e.work));
            Ok(BrowseAnswer::PlacePage(page))
        }
        NamesOp::EventsFor { events, periods, reference, words, kind, between } => {
            let (events, periods, words) = (given(events), given(periods), words.trim());
            if events.is_empty() && periods.is_empty() && reference.trim().is_empty() && words.is_empty() && between.is_none() {
                return Err("Give ids, periods, ref, q, or from and to".to_string());
            }
            let kind = match kind.as_str() {
                "" => None,
                word => Some(shared::HistoryKind::from_word(word).ok_or_else(|| format!("Unknown kind: {word}"))?),
            };
            let on = passage(&reference, library)?;
            Ok(BrowseAnswer::Timeline(timeline::gather(library, &events, &periods, on.as_ref(), words, kind, between)))
        }
        NamesOp::Event { event } => {
            let mut found = library.event_full(event.trim()).ok_or_else(|| no("event", &event))?;
            if let Some(sources) = &mut found.sources {
                sources.retain(|s| seen.may_see(&s.marks, &s.work));
            }
            Ok(BrowseAnswer::Event(found))
        }
        NamesOp::InPassage { reference } => {
            let on = passage(&reference, library)?.ok_or_else(|| not_a_passage(&reference))?;
            Ok(BrowseAnswer::NamesIn(ChapterNames { people: library.people_in(&on), places: library.places_in(&on) }))
        }
    }
}

/// The words of a search, or the refusal when there are none.
fn some<'a>(words: &'a str, refusal: &str) -> Result<&'a str, String> {
    Some(words.trim()).filter(|w| !w.is_empty()).ok_or_else(|| refusal.to_string())
}

/// The names asked for, without the blank ones.
fn given(names: Vec<String>) -> Vec<String> {
    names.iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()
}

/// The passage a request names, if it names one. A reference that is no real passage is refused.
fn passage(reference: &str, library: &dyn Library) -> Result<Option<Reference>, String> {
    let reference = reference.trim();
    if reference.is_empty() {
        return Ok(None);
    }
    library.understand(reference).map(Some).ok_or_else(|| not_a_passage(reference))
}

fn not_a_passage(reference: &str) -> String {
    format!("Not a Bible reference: \u{201c}{}\u{201d}", reference.trim())
}

/// Verses are quoted from one Bible, which must be one the library has.
fn known_bible<'a>(bible: &'a str, library: &dyn Library) -> Result<&'a str, String> {
    let bible = bible.trim();
    if library.bible_outline(bible).is_empty() {
        return Err(format!("Unknown Bible: {bible}"));
    }
    Ok(bible)
}

fn no(kind: &str, asked: &str) -> String {
    format!("No {kind} '{asked}'")
}
