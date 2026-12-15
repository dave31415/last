#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

// The pictures on a public page: the maps, family trees and timelines its answers draw, and what
// each lets a visitor look up. Nothing else in the library can be reached from a public page.

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{pictures_in, BrowseAnswer, Library, LookReply, PictureBlock, PictureData, PictureKind};

const REFUSED: &str = "Not shown on this page.";

pub struct State;
shared::stored!(struct State;);

impl Default for State {
    fn default() -> Self {
        State
    }
}

/// A line "key: value" or "key (note): value": the key in lower case, and the value.
fn keyed(line: &str) -> Option<(String, &str)> {
    let (key, value) = line.split_once(':')?;
    let key = key.trim();
    let key = if key.ends_with(')') { key[..key.find('(')?].trim_end() } else { key };
    (!key.is_empty() && key.chars().all(|c| c.is_ascii_alphabetic())).then(|| (key.to_ascii_lowercase(), value.trim()))
}

fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().filter_map(keyed).filter(|(k, _)| k == key).map(|(_, v)| v).last()
}

fn has_keys(text: &str) -> bool {
    text.lines().any(|l| keyed(l).is_some())
}

/// A map's or timeline's passage: its `passage:` line, or the whole block when it has no keys.
fn passage(text: &str) -> &str {
    if has_keys(text) { value(text, "passage").unwrap_or("") } else { text.trim() }
}

/// The names a block with keys may name, in lower case: every word of its lines but the title,
/// the passage and the years.
fn words(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if !has_keys(text) {
        return out;
    }
    for line in text.lines() {
        let (key, listed) = match keyed(line) {
            Some((key, value)) => (key, value),
            None => (String::new(), line),
        };
        if ["title", "passage", "range", "years"].contains(&key.as_str()) {
            continue;
        }
        out.extend(listed.replace("->", ",").replace('→', ",").split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()));
    }
    out
}

/// What a page's pictures show: names (lower case) a visitor may ask for, and passages.
#[derive(Default)]
struct Allowed {
    places: BTreeSet<String>,
    place_passages: BTreeSet<String>,
    people: BTreeSet<String>,
    events: BTreeSet<String>,
    event_passages: BTreeSet<String>,
}

fn list(names: &BTreeSet<String>) -> Vec<String> {
    names.iter().cloned().collect()
}

fn allowed(pictures: &[PictureBlock], library: &dyn Library) -> Allowed {
    let mut a = Allowed::default();
    for (kind, text) in pictures {
        let (named, at) = (words(text), passage(text));
        let reference = if at.is_empty() { None } else { library.understand(at) };
        match kind {
            PictureKind::Map => {
                if !named.is_empty() {
                    a.places.extend(library.places_named(&list(&named)).0.into_iter().map(|p| p.name.to_lowercase()));
                }
                a.places.extend(named);
                if !at.is_empty() {
                    a.place_passages.insert(at.to_string());
                    a.places.extend(reference.iter().flat_map(|r| library.places_in(r)).map(|p| p.place.name.to_lowercase()));
                }
            }
            PictureKind::Family => {
                let root = value(text, "root").or((!has_keys(text)).then(|| text.trim()));
                for want in [root, value(text, "focus")].into_iter().flatten().filter(|w| !w.is_empty()) {
                    // The person the tree is about and their relatives, one step out.
                    if let Some(family) = library.family_of(want) {
                        a.people.insert(want.to_lowercase());
                        // By name and by the library's own name for them: a picture asks by either.
                        let all = [&family.parents, &family.spouses, &family.children, &family.siblings];
                        for person in core::iter::once(&family.person).chain(all.into_iter().flatten().map(|r| &r.person)) {
                            a.people.insert(person.name.to_lowercase());
                            a.people.insert(person.id.to_lowercase());
                        }
                    }
                }
            }
            PictureKind::Timeline => {
                if !named.is_empty() {
                    a.events.extend(library.events_named(&list(&named)).0.into_iter().flat_map(|e| [e.title.to_lowercase(), e.id.to_lowercase()]));
                }
                a.events.extend(named);
                if !at.is_empty() {
                    a.event_passages.insert(at.to_string());
                    a.events.extend(reference.iter().flat_map(|r| library.events_in(r, None)).flat_map(|e| [e.title.to_lowercase(), e.id.to_lowercase()]));
                }
            }
        }
    }
    // An event's details show its places on a map.
    for event in &a.events {
        if let Some(found) = library.event(event) {
            a.places.extend(found.related.iter().map(|p| p.to_lowercase()));
        }
    }
    a
}

fn tidy(names: Vec<String>) -> Vec<String> {
    names.into_iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()
}

/// What a visitor's picture asked for, if every bit of it is something the page's pictures name.
fn answer(answers: &[String], wanted: PictureData, library: &dyn Library) -> Result<BrowseAnswer, String> {
    let ok = allowed(&pictures_in(answers.iter().map(String::as_str)), library);
    let strangers = |asked: &[String], known: &BTreeSet<String>| asked.iter().any(|n| !known.contains(&n.to_lowercase()));
    let off_page = |asked: &str, known: &BTreeSet<String>| !asked.is_empty() && !known.contains(asked);
    match wanted {
        PictureData::Places { names, passage } => {
            let (names, passage) = (tidy(names), passage.trim());
            if strangers(&names, &ok.places) || off_page(passage, &ok.place_passages) {
                return Err(REFUSED.to_string());
            }
            let reference = if passage.is_empty() { None } else { library.understand(passage) };
            let (places, missing) = shared::gather_places(library, &names, reference.as_ref());
            Ok(BrowseAnswer::Map { places, missing })
        }
        PictureData::Events { names, periods, passage } => {
            let (names, periods, passage) = (tidy(names), tidy(periods), passage.trim());
            if strangers(&names, &ok.events) || strangers(&periods, &ok.events) || off_page(passage, &ok.event_passages) {
                return Err(REFUSED.to_string());
            }
            let reference = if passage.is_empty() { None } else { library.understand(passage) };
            Ok(BrowseAnswer::Timeline(shared::gather_timeline(library, &names, &periods, reference.as_ref(), "", None, None)))
        }
        PictureData::Family(who) => {
            if !ok.people.contains(&who.trim().to_lowercase()) {
                return Err(REFUSED.to_string());
            }
            library.family_of(who.trim()).map(BrowseAnswer::Family).ok_or_else(|| REFUSED.to_string())
        }
    }
}

pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(request) = msg;
    let result = answer(&request.answers, request.wanted, library);
    (state, vec![Out::RequestsReply(LookReply { id: request.id, result })])
}
