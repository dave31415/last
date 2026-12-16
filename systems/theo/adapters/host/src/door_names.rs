//! The door's addresses for the people, places and events the Bible names, the names in a
//! chapter, and what cites a passage.
//!
//! Nothing is decided here. An address becomes a request to Theo; the reply is laid out as the
//! original's pages read it (`web/src/api.ts`). What a reader may be shown, which places are on
//! a map and which events on a timeline are decided inside Theo, by `browsing/names` and
//! `browsing/scripture`. The words for a date and for how sure a site is come from the shared
//! crate, the same for every page that shows them.

use crate::core::Theo;
use crate::http::{Asked, Out, ok, refused, theo_refused};
use serde_json::{Map, Value, json};
use shared::*;
use std::sync::Arc;
use system::RootIn;

/// Answers the addresses that are this file's; None for any other.
pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], reader: &Reader, get: bool) -> Option<Result<Out, Out>> {
    if !get {
        return None;
    }
    let param = |name: &str| asked.param(name).unwrap_or_default();
    let list = |name: &str| param(name).split(',').map(str::to_string).collect::<Vec<_>>();
    let version = || asked.param("version").unwrap_or_else(|| "kjv".into());
    let op = match path {
        ["names"] => NamesOp::Search { words: param("q") },
        ["people"] => NamesOp::People { words: param("q") },
        ["person", who] => NamesOp::Family { who: who.to_string() },
        ["person", who, "page"] => NamesOp::PersonPage { who: who.to_string(), bible: version() },
        ["places"] => NamesOp::PlacesFor { places: list("ids"), reference: param("ref") },
        ["place", place] => NamesOp::Place { place: place.to_string() },
        ["place", place, "page"] => NamesOp::PlacePage { place: place.to_string(), bible: version() },
        ["events"] => {
            let year = |name: &str| asked.param(name).map(|y| y.trim().parse::<i32>().map_err(|_| refused(422, format!("{name} is a year, such as -1491 or 325"))));
            let between = match (year("from"), year("to")) {
                (Some(Err(why)), _) | (_, Some(Err(why))) => return Some(Err(why)),
                (Some(Ok(from)), Some(Ok(to))) => Some((from, to)),
                _ => None,
            };
            NamesOp::EventsFor { events: list("ids"), periods: list("periods"), reference: param("ref"), words: param("q"), kind: param("kind"), between }
        }
        ["event", event] => NamesOp::Event { event: event.to_string() },
        ["chapter-names"] => NamesOp::InPassage { reference: param("ref") },
        ["cited"] => return Some(cited(theo, asked, reader)),
        _ => return None,
    };
    let people_only = matches!(op, NamesOp::People { .. });
    let reader = reader.clone();
    Some(match theo.other(|id, now| RootIn::NamesRequests(NamesRequest { id, now, reader, op })) {
        Ok(Answer::Browse(found)) => laid_out(found, people_only).map(ok).ok_or_else(wrong),
        Ok(_) => Err(wrong()),
        Err(why) => Err(not_given(why)),
    })
}

fn wrong() -> Out {
    refused(500, "Theo gave the wrong kind of reply.")
}

/// A refusal as the pages expect it: "not found" for a name that is nothing, otherwise "cannot
/// be answered as asked".
pub fn not_given(why: String) -> Out {
    let unknown = ["No person ", "No place ", "No event "].iter().any(|start| why.starts_with(start));
    refused(if unknown { 404 } else { 400 }, why)
}

/// `/api/cited`: where the library's works cite a passage.
fn cited(theo: &Arc<Theo>, asked: &Asked, reader: &Reader) -> Result<Out, Out> {
    let per_work = match asked.param("k").map(|k| k.trim().parse::<i64>()) {
        None => 3,
        Some(Ok(k)) => k.clamp(0, u32::MAX as i64) as u32,
        Some(Err(_)) => return Err(refused(422, "k is a number")),
    };
    let shelves = asked.param("category").unwrap_or_default().split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
    let op = BibleOp::CitedBy { reference: asked.param("ref").unwrap_or_default(), kind: asked.param("kind").unwrap_or_else(|| "all".into()), shelves, per_work };
    let reader = reader.clone();
    match theo.other(|id, now| RootIn::BibleRequests(BibleRequest { id, now, reader, op })).map_err(theo_refused)? {
        Answer::Browse(BrowseAnswer::Cited(works)) => Ok(ok(json!(works.iter().map(|w| json!({
            "work_id": w.work, "author": w.author, "work": w.title, "year": w.year, "category": w.shelf, "more": w.more,
            "nodes": w.places.iter().map(|p| json!({ "id": p.place, "kind": if p.proof { "proof" } else { "text" }, "marker": p.marker, "cite": p.citation, "span": p.span, "words": p.words, "times": p.times, "cites": p.cites })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>()))),
        _ => Err(wrong()),
    }
}

/// A reply about names as the pages read it. None for a reply that is not about names.
pub fn laid_out(found: BrowseAnswer, people_only: bool) -> Option<Value> {
    Some(match found {
        BrowseAnswer::Found { people, .. } if people_only => json!({ "people": people.iter().map(person_json).collect::<Vec<_>>(), "credit": PEOPLE_CREDIT }),
        BrowseAnswer::Found { people, places } => json!({ "names": people.iter().map(|p| json!({ "kind": "person", "id": p.id, "name": p.title, "verses": p.verses }))
            .chain(places.iter().map(|p| json!({ "kind": "place", "id": p.id, "name": p.name, "verses": p.verses, "what": p.kind }))).collect::<Vec<_>>() }),
        BrowseAnswer::Family(family) => family_json(&family),
        BrowseAnswer::PersonPage(page) => person_page_json(&page),
        BrowseAnswer::Map { places, missing } => json!({ "places": places.iter().map(|p| with(place_json(&p.place, false), json!({ "here": p.here }))).collect::<Vec<_>>(), "missing": missing, "credit": PLACES_CREDIT }),
        BrowseAnswer::Place(detail) => with(place_json(&detail.place, true), json!({
            "refs": detail.verses, "credit": PLACES_CREDIT,
            "dictionary": detail.entries.iter().map(|e| json!({ "id": e.place, "work_id": e.work, "name": e.by })).collect::<Vec<_>>(),
        })),
        BrowseAnswer::PlacePage(page) => with(with(place_json(&page.place, true), entries_json(&page.entries)), json!({
            "people": page.people.iter().map(|p| json!({ "id": p.id, "title": p.title, "verses": p.verses, "together": p.together })).collect::<Vec<_>>(),
            "verse_list": verse_list_json(&page.verse_list), "events": page.events.iter().map(event_json).collect::<Vec<_>>(),
            "credit": PLACES_CREDIT, "people_credit": PEOPLE_CREDIT, "events_credit": EVENTS_CREDIT,
        })),
        BrowseAnswer::Timeline(t) => json!({ "events": t.events.iter().map(event_json).collect::<Vec<_>>(), "periods": t.periods.iter().map(event_json).collect::<Vec<_>>(), "missing": t.missing, "chronology": CHRONOLOGY, "credits": t.credits }),
        BrowseAnswer::Event(e) => with(event_json(&e.event), json!({
            "note": e.note, "verses": e.verses.iter().map(book_json).collect::<Vec<_>>(), "verse_count": e.verse_count, "passage": e.passage,
            "people": e.people.iter().map(|(id, title)| json!({ "id": id, "title": title })).collect::<Vec<_>>(),
            "places": e.places.iter().map(|p| json!({ "id": p.id, "name": p.name, "kind": p.kind, "lon": p.at.as_ref().map(|s| degrees(s.longitude)), "lat": p.at.as_ref().map(|s| degrees(s.latitude)), "certainty": certainty(p.at.as_ref().map(|s| s.score)) })).collect::<Vec<_>>(),
            "sources": e.sources.as_ref().map(|s| s.iter().map(|s| json!({ "id": s.place, "cite": s.citation })).collect::<Vec<_>>()),
            "credit": e.event.kind.credit(), "chronology": (e.event.kind == HistoryKind::Bible).then_some(CHRONOLOGY),
        })),
        BrowseAnswer::NamesIn(names) => json!({
            "people": names.people.iter().map(|p| json!({ "id": p.person.id, "title": p.person.title, "verses": p.person.verses, "here": p.here.len() })).collect::<Vec<_>>(),
            "places": names.places.iter().map(|p| json!({ "id": p.place.id, "name": p.place.name, "kind": p.place.kind, "located": p.place.at.is_some(), "here": p.here.len() })).collect::<Vec<_>>(),
            "credits": [PEOPLE_CREDIT, PLACES_CREDIT],
        }),
        _ => return None,
    })
}

/// One object with another's fields added.
fn with(mut to: Value, more: Value) -> Value {
    if let (Some(to), Value::Object(more)) = (to.as_object_mut(), more) {
        to.extend(more);
    }
    to
}

/// Millionths of a degree as the degrees the pages draw with.
fn degrees(millionths: i32) -> f64 {
    millionths as f64 / 1e6
}

pub fn person_json(p: &BiblePerson) -> Value {
    json!({ "id": p.id, "name": p.name, "title": p.title, "aka": p.aka, "gender": p.gender, "verses": p.verses })
}

pub fn family_json(f: &Family) -> Value {
    let kin = |r: &Relative| with(person_json(&r.person), json!({ "ancestors": r.ancestors, "descendants": r.descendants, "link": { "refs": r.references, "given": r.stated, "note": r.note } }));
    with(person_json(&f.person), json!({
        "ancestors": f.ancestors, "descendants": f.descendants, "credit": PEOPLE_CREDIT,
        "parents": f.parents.iter().map(kin).collect::<Vec<_>>(),
        "spouses": f.spouses.iter().map(kin).collect::<Vec<_>>(),
        "children": f.children.iter().map(|r| with(kin(r), json!({ "with": r.with }))).collect::<Vec<_>>(),
        "siblings": f.siblings.iter().map(|r| with(kin(r), json!({ "half": r.half, "via": r.via }))).collect::<Vec<_>>(),
        "names": f.names.iter().map(|(id, title)| (id.clone(), json!(title))).collect::<Map<String, Value>>(),
    }))
}

/// A place as a map draws it. On a place's own page each other site proposed says how sure it is.
pub fn place_json(p: &Place, sure_of_others: bool) -> Value {
    let other = |s: &Site| with(json!({ "site": s.site, "lon": degrees(s.longitude), "lat": degrees(s.latitude), "score": s.score }), if sure_of_others { json!({ "certainty": certainty(Some(s.score)) }) } else { json!({}) });
    json!({
        "id": p.id, "name": p.name, "kind": p.kind, "verses": p.verses, "precision_m": p.precision_m,
        "lon": p.at.as_ref().map(|s| degrees(s.longitude)), "lat": p.at.as_ref().map(|s| degrees(s.latitude)), "site": p.at.as_ref().map(|s| &s.site), "score": p.at.as_ref().map(|s| s.score),
        "certainty": certainty(p.at.as_ref().map(|s| s.score)), "alternatives": p.others.iter().map(other).collect::<Vec<_>>(),
    })
}

/// The dictionaries' entries on a page: those to open, and apart from them what the name means.
fn entries_json(entries: &[DictionaryEntry]) -> Value {
    json!({
        "dictionary": entries.iter().filter(|e| e.meaning.is_none()).map(|e| json!({ "id": e.place, "work_id": e.work, "name": e.by, "title": e.title })).collect::<Vec<_>>(),
        "meanings": entries.iter().filter_map(|e| e.meaning.as_ref().map(|said| json!({ "id": e.place, "title": e.title, "text": said }))).collect::<Vec<_>>(),
    })
}

fn book_json(b: &BookVerses) -> Value {
    json!({ "book": b.book, "refs": b.runs, "count": b.count })
}

fn verse_list_json(v: &VerseList) -> Value {
    json!({ "count": v.count, "span": v.span, "listed": v.listed, "groups": v.groups.iter().map(book_json).collect::<Vec<_>>(), "shown": v.shown.iter().map(|q| json!({ "ref": q.reference, "book": q.book, "text": q.text })).collect::<Vec<_>>() })
}

pub fn person_page_json(page: &PersonPage) -> Value {
    with(with(person_json(&page.person), entries_json(&page.entries)), json!({
        "aka": page.other_names, "divine": page.divine, "namesakes": page.namesakes, "family": page.family,
        "places": page.places.iter().map(|p| with(place_json(&p.place, false), json!({ "together": p.together }))).collect::<Vec<_>>(),
        "verse_list": verse_list_json(&page.verse_list), "events": page.events.iter().map(event_json).collect::<Vec<_>>(),
        "credit": PEOPLE_CREDIT, "places_credit": PLACES_CREDIT, "events_credit": EVENTS_CREDIT,
    }))
}

/// An event or a period as a timeline draws it.
pub fn event_json(e: &TimelineEvent) -> Value {
    let drawn = json!({
        "id": e.id, "title": e.title, "kind": e.kind.word(), "year": e.year, "end_year": e.end_year, "about": e.about, "lo": e.lo, "hi": e.hi, "weight": e.weight, "seq": e.seq, "date": date_text(e),
        "proposals": e.proposals.iter().map(|p| json!({ "year": p.year, "label": p.label, "basis": p.basis, "about": p.about })).collect::<Vec<_>>(),
    });
    match e.period_of {
        Some(history) => with(drawn, json!({ "period_of": history.word() })),
        None => drawn,
    }
}
