// What a page's pictures name: the whole of what a visitor may ask for. The library's own name
// for a thing is the name counted (a place's "antioch-1", a person's "isaac_616"), together with
// the words the picture itself wrote. A common name is never added on the library's say: "Isaac"
// would then let in whichever Isaac the library thinks of first.

use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use shared::{Library, PictureBlock, PictureKind};

/// A line "key: value" or "key (note): value": the key in lower case, and the value.
fn keyed(line: &str) -> Option<(String, &str)> {
    let rest = line.trim_start();
    let letters = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
    let (key, rest) = rest.split_at(letters);
    let mut rest = rest.trim_start();
    if let Some(note) = rest.strip_prefix('(') {
        rest = note[note.find(')')? + 1..].trim_start();
    }
    let value = rest.strip_prefix(':')?;
    (!key.is_empty()).then(|| (key.to_ascii_lowercase(), value.trim()))
}

pub fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().filter_map(keyed).filter(|(k, _)| k == key).map(|(_, v)| v).last()
}

pub fn has_keys(text: &str) -> bool {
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
pub struct Named {
    pub places: BTreeSet<String>,
    pub place_passages: BTreeSet<String>,
    pub people: BTreeSet<String>,
    pub events: BTreeSet<String>,
    pub event_passages: BTreeSet<String>,
}

pub fn named(pictures: &[PictureBlock], library: &dyn Library) -> Named {
    let mut a = Named::default();
    let list = |names: &BTreeSet<String>| names.iter().cloned().collect::<Vec<_>>();
    for (kind, text) in pictures {
        let (written, at) = (words(text), passage(text));
        // A passage that cannot be read names nothing.
        let reference = if at.is_empty() { Vec::new() } else { library.references(at).unwrap_or_default() };
        match kind {
            PictureKind::Map => {
                a.places.extend(library.places_named(&list(&written)).0.into_iter().map(|p| p.id.to_lowercase()));
                a.places.extend(written);
                if !at.is_empty() {
                    a.place_passages.insert(at.to_string());
                    a.places.extend(reference.iter().flat_map(|r| library.places_in(r)).map(|p| p.place.id.to_lowercase()));
                }
            }
            PictureKind::Family => {
                let root = value(text, "root").filter(|r| !r.is_empty()).or((!has_keys(text)).then(|| text.trim()));
                for want in [root, value(text, "focus")].into_iter().flatten().filter(|w| !w.is_empty()) {
                    // The person the tree is about and their relatives, one step out.
                    if let Some(family) = library.family_of(want) {
                        a.people.insert(want.to_lowercase());
                        a.people.insert(family.person.id.to_lowercase());
                        let all = [&family.parents, &family.spouses, &family.children, &family.siblings];
                        a.people.extend(all.into_iter().flatten().map(|r| r.person.id.to_lowercase()));
                    }
                }
            }
            PictureKind::Timeline => {
                a.events.extend(library.events_named(&list(&written)).0.into_iter().map(|e| e.id.to_lowercase()));
                a.events.extend(written);
                if !at.is_empty() {
                    a.event_passages.insert(at.to_string());
                    a.events.extend(reference.iter().flat_map(|r| library.events_in(r, None)).map(|e| e.id.to_lowercase()));
                }
            }
        }
    }
    // An event's details show its places on a map.
    for event in &a.events {
        if let Some(found) = library.event_full(event) {
            a.places.extend(found.places.iter().map(|p| p.id.to_lowercase()));
        }
    }
    a
}
