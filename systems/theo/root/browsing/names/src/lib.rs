#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use shared::{Answer, BrowseAnswer, BrowseLine, Library, NameKind, NameRecord, NamesOp, Reply, Sight};

// The people, places and events the Bible names.
//
// Finding them is the library's work. What is decided here:
// - whose eyes each lookup is for, so entries from works this reader may not see are left out;
// - that what comes back is the kind of thing asked for, and is otherwise left out or refused;
// - what is refused before looking: nothing asked for, or a Bible the library does not have;
// - that text which is not a Bible reference means no passage.

/// This part remembers nothing.
#[derive(Default)]
pub struct State;

pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(request) = msg;
    let sight = Sight::of(request.reader.owner);
    let result = answer(request.op, sight, library).map(Answer::Browse);
    (state, vec![Out::RequestsReply(Reply { id: request.id, result })])
}

fn answer(op: NamesOp, sight: Sight, library: &dyn Library) -> Result<BrowseAnswer, String> {
    match op {
        NamesOp::Search { words } => {
            let words = words.trim();
            if words.is_empty() {
                return Err("Give q".to_string());
            }
            // People and places only; events are searched for a timeline, with `EventsFor`.
            let found = library.find_names(words).into_iter().filter(|r| r.kind != NameKind::Event);
            Ok(BrowseAnswer::Lines(found.map(|r| BrowseLine { place: r.name, title: r.title, detail: kind_word(r.kind).to_string() }).collect()))
        }
        NamesOp::Person { who, bible } => {
            let (who, bible) = (who.trim(), known_bible(&bible, library)?);
            in_full(library.person(who, bible, sight), NameKind::Person, who)
        }
        NamesOp::Family { who } => {
            let who = who.trim();
            let Some(person) = library.family(who).filter(|r| r.kind == NameKind::Person) else {
                return Err(no("person", who));
            };
            // The person first, then each of their family by name.
            let family: Vec<BrowseLine> = person.related.iter().map(|name| BrowseLine { place: name.clone(), title: String::new(), detail: String::new() }).collect();
            let mut lines = vec![line(person)];
            lines.extend(family);
            Ok(BrowseAnswer::Lines(lines))
        }
        NamesOp::Place { place, bible } => {
            let (place, bible) = (place.trim(), known_bible(&bible, library)?);
            in_full(library.place(place, bible, sight), NameKind::Place, place)
        }
        NamesOp::PlacesFor { places, reference } => {
            let places = given(places);
            if places.is_empty() && reference.trim().is_empty() {
                return Err("Give ids or ref".to_string());
            }
            let passage = library.understand(reference.trim());
            Ok(only(NameKind::Place, library.places_for(&places, passage.as_ref())))
        }
        NamesOp::Event { event } => {
            let event = event.trim();
            in_full(library.event(event, sight), NameKind::Event, event)
        }
        NamesOp::EventsFor { events, periods, reference, words } => {
            let (events, periods, words) = (given(events), given(periods), words.trim());
            if events.is_empty() && periods.is_empty() && reference.trim().is_empty() && words.is_empty() {
                return Err("Give ids, periods, ref or q".to_string());
            }
            let passage = library.understand(reference.trim());
            Ok(only(NameKind::Event, library.events_for(&events, &periods, passage.as_ref(), words)))
        }
    }
}

/// One person, place or event in full; refused if nothing of that kind goes by the name.
fn in_full(found: Option<NameRecord>, kind: NameKind, asked: &str) -> Result<BrowseAnswer, String> {
    match found {
        Some(record) if record.kind == kind => Ok(BrowseAnswer::Text(record.text)),
        _ => Err(no(kind_word(kind), asked)),
    }
}

/// What was found, keeping only the kind asked for.
fn only(kind: NameKind, found: Vec<NameRecord>) -> BrowseAnswer {
    BrowseAnswer::Lines(found.into_iter().filter(|r| r.kind == kind).map(line).collect())
}

fn line(record: NameRecord) -> BrowseLine {
    BrowseLine { place: record.name, title: record.title, detail: record.text }
}

/// The names asked for, without the blank ones.
fn given(names: Vec<String>) -> Vec<String> {
    names.iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()
}

/// Verses are quoted from one Bible, which must be one the library has.
fn known_bible<'a>(bible: &'a str, library: &dyn Library) -> Result<&'a str, String> {
    let bible = bible.trim();
    if library.bible_outline(bible).is_empty() {
        return Err(format!("Unknown Bible: {bible}"));
    }
    Ok(bible)
}

fn kind_word(kind: NameKind) -> &'static str {
    match kind {
        NameKind::Person => "person",
        NameKind::Place => "place",
        NameKind::Event => "event",
    }
}

fn no(kind: &str, asked: &str) -> String {
    format!("No {kind} '{asked}'")
}
