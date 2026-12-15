// The pictures on a public page: the maps, family trees and timelines its answers draw, and what
// each lets a visitor look up. Nothing else in the library can be reached from a public page.

use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use shared::{Library, NameRecord, PictureData, Turn};

const REFUSED: &str = "Not shown on this page.";

/// Every picture block in an answer, in order: (kind, its text). A block opens with a line
/// "```map", "```family" or "```timeline" and closes with a line "```".
fn blocks(answer: &str) -> Vec<(&str, String)> {
    let blank = |s: &str| s.chars().all(|c| c == ' ' || c == '\t');
    let mut found = Vec::new();
    let mut open: Option<(&str, String)> = None;
    for line in answer.split('\n') {
        let fence = line.strip_prefix("```");
        open = match (open, fence) {
            (Some(done), Some(rest)) if blank(rest) => {
                found.push(done);
                None
            }
            (Some((kind, mut text)), _) => {
                text.push_str(line);
                text.push('\n');
                Some((kind, text))
            }
            (None, Some(rest)) => ["map", "family", "timeline"].into_iter().find(|k| rest.strip_prefix(k).is_some_and(blank)).map(|k| (k, String::new())),
            (None, None) => None,
        };
    }
    found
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

/// The names a block with keys may name, in lower case: every word of its lines but the title and
/// passage. With `only`, just those on lines with that key (or its plural).
fn words(text: &str, only: Option<&str>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if !has_keys(text) {
        return out;
    }
    for line in text.lines() {
        let (key, listed) = match keyed(line) {
            Some((key, value)) => (key, value),
            None => (String::new(), line),
        };
        if ["title", "passage", "range", "years"].contains(&key.as_str()) || only.is_some_and(|o| key.trim_end_matches('s') != o) {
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
    periods: BTreeSet<String>,
    event_passages: BTreeSet<String>,
}

fn list(names: &BTreeSet<String>) -> Vec<String> {
    names.iter().cloned().collect()
}

fn names(records: &[NameRecord]) -> impl Iterator<Item = String> + '_ {
    records.iter().map(|r| r.name.to_lowercase())
}

fn places_of(library: &dyn Library, named: &[String], passages: &[String]) -> Vec<NameRecord> {
    let mut found = if named.is_empty() { Vec::new() } else { library.places_for(named, None) };
    for p in passages {
        if let Some(reference) = library.understand(p) {
            found.extend(library.places_for(&[], Some(&reference)));
        }
    }
    found
}

fn events_of(library: &dyn Library, named: &[String], periods: &[String], passages: &[String]) -> Vec<NameRecord> {
    let mut found = if named.is_empty() && periods.is_empty() { Vec::new() } else { library.events_for(named, periods, None, "") };
    for p in passages {
        if let Some(reference) = library.understand(p) {
            found.extend(library.events_for(&[], &[], Some(&reference), ""));
        }
    }
    found
}

fn allowed(turns: &[Turn], library: &dyn Library) -> Allowed {
    let mut a = Allowed::default();
    for (kind, text) in turns.iter().flat_map(|t| blocks(&t.answer)) {
        let (named, at) = (words(&text, None), passage(&text).to_string());
        let passages: Vec<String> = Some(at).filter(|p| !p.is_empty()).into_iter().collect();
        match kind {
            "map" => {
                a.places.extend(names(&places_of(library, &list(&named), &passages)));
                a.places.extend(named);
                a.place_passages.extend(passages);
            }
            "family" => {
                let root = value(&text, "root").or((!has_keys(&text)).then(|| text.trim()));
                for want in [root, value(&text, "focus")].into_iter().flatten().filter(|w| !w.is_empty()) {
                    // The person the tree is about and their relatives, one step out.
                    if let Some(person) = library.family(want) {
                        a.people.insert(want.to_lowercase());
                        a.people.insert(person.name.to_lowercase());
                        a.people.extend(person.related.iter().map(|r| r.to_lowercase()));
                    }
                }
            }
            _ => {
                let found = events_of(library, &list(&named), &[], &passages);
                a.events.extend(names(&found));
                // An event's details show its places on a map.
                a.places.extend(found.iter().flat_map(|e| e.related.iter().map(|p| p.to_lowercase())));
                a.periods.extend(words(&text, Some("period")));
                a.events.extend(named);
                a.event_passages.extend(passages);
            }
        }
    }
    a
}

/// What a visitor's picture asked for, if every bit of it is something the page's pictures name.
/// A name that is one of the page's own passages asks for what that passage names.
pub fn answer(turns: &[Turn], wanted: PictureData, library: &dyn Library) -> Result<String, String> {
    let ok = allowed(turns, library);
    let split = |asked: Vec<String>, passages: &BTreeSet<String>| -> (Vec<String>, Vec<String>) { asked.into_iter().map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).partition(|w| passages.contains(w)) };
    let found = match wanted {
        PictureData::Places(asked) => {
            let (passages, named) = split(asked, &ok.place_passages);
            if named.iter().any(|n| !ok.places.contains(&n.to_lowercase())) {
                return Err(REFUSED.to_string());
            }
            places_of(library, &named, &passages)
        }
        PictureData::Events(asked) => {
            let (passages, named) = split(asked, &ok.event_passages);
            if named.iter().any(|n| !ok.events.contains(&n.to_lowercase())) {
                return Err(REFUSED.to_string());
            }
            let (periods, events): (Vec<String>, Vec<String>) = named.into_iter().partition(|n| ok.periods.contains(&n.to_lowercase()));
            events_of(library, &events, &periods, &passages)
        }
        PictureData::Family(who) => {
            if !ok.people.contains(&who.trim().to_lowercase()) {
                return Err(REFUSED.to_string());
            }
            library.family(who.trim()).into_iter().collect()
        }
    };
    Ok(found.into_iter().map(|r| r.text).collect::<Vec<String>>().join("\n"))
}
