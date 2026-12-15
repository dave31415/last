// The people, places and events the Bible names.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use shared::{BrowseAnswer, Library, NameKind, NameRecord, NamesOp};

use crate::{line, Seen};

pub(crate) fn answer(op: NamesOp, seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    match op {
        NamesOp::Search { words } => {
            let words = words.trim();
            if words.is_empty() {
                return Err("Give q".to_string());
            }
            // People and places only; events are searched for a timeline, with `EventsFor`.
            let found = library.find_names(words).into_iter().filter(|r| r.kind != NameKind::Event);
            Ok(BrowseAnswer::Lines(found.map(|r| line(r.name, r.title, kind_word(r.kind))).collect()))
        }
        NamesOp::Person { who, bible } => {
            let (who, bible) = (who.trim(), known_bible(&bible, library)?);
            in_full(library.person(who, bible), NameKind::Person, who, seen)
        }
        NamesOp::Family { who } => {
            let who = who.trim();
            let Some(person) = library.family(who).filter(|r| r.kind == NameKind::Person) else {
                return Err(no("person", who));
            };
            // The person first, then each of their family by name.
            let mut lines = vec![line(person.name, person.title, person.text)];
            lines.extend(person.related.into_iter().map(|name| line(name, "", "")));
            Ok(BrowseAnswer::Lines(lines))
        }
        NamesOp::Place { place, bible } => {
            let (place, bible) = (place.trim(), known_bible(&bible, library)?);
            in_full(library.place(place, bible), NameKind::Place, place, seen)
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
            in_full(library.event(event), NameKind::Event, event, seen)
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

/// One person, place or event in full: what Scripture says of it, then what each work this
/// reader may see says. Refused if nothing of that kind goes by the name.
fn in_full(found: Option<NameRecord>, kind: NameKind, asked: &str, seen: &Seen) -> Result<BrowseAnswer, String> {
    let Some(record) = found.filter(|r| r.kind == kind) else { return Err(no(kind_word(kind), asked)) };
    let mut text = record.text;
    for entry in record.entries.iter().filter(|e| seen.may_see(&e.marks, &e.work)) {
        text.push_str(&format!("\n\n### {}\n{}", entry.work, entry.text));
    }
    Ok(BrowseAnswer::Text(text))
}

/// What was found, keeping only the kind asked for. Lists show what Scripture says, not entries.
fn only(kind: NameKind, found: Vec<NameRecord>) -> BrowseAnswer {
    BrowseAnswer::Lines(found.into_iter().filter(|r| r.kind == kind).map(|r| line(r.name, r.title, r.text)).collect())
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
