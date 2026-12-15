// The people, places and events the Bible names. The records are loose for now: what is known
// of each is given as ready-made sentences, until the reply types for maps, family trees and
// timelines are settled.
//
// A name here is the id the library gives it ('abraham_58', 'red-sea-1', 'council-of-nicaea').
// A lookup also takes the plain name ('Abraham'), and then means whoever of that name the Bible
// names most.

use rusqlite::{Connection, Row};
use serde_json::Value;
use shared::{DateProposal, FamilyTree, HistoryKind, MapPlace, MapSite, NameEntry, NameKind, NameRecord, Reference, Relation, Relative, TimelineEvent};

use crate::bible;
use crate::catalog::Catalog;
use crate::index::{self, number, text};

/// No more than this much of one dictionary entry is handed over.
const MOST_ENTRY: usize = 6_000;
/// How many of the verses that name someone are quoted.
const QUOTED: usize = 5;
const MOST_FOUND: usize = 40;

struct Person {
    id: String,
    name: String,
    title: String,
    aka: String,
    gender: String,
    verses: i64,
}

fn person_row(r: &Row) -> rusqlite::Result<Person> {
    Ok(Person { id: text(r, "id")?, name: text(r, "name")?, title: text(r, "title")?, aka: text(r, "aka")?, gender: text(r, "gender")?, verses: number(r, "verses")? })
}

fn find_person(db: &Connection, who: &str) -> Option<Person> {
    index::one(db, "SELECT * FROM people WHERE id=?1 OR lower(name)=lower(?1) OR lower(title)=lower(?1) ORDER BY id=?1 DESC, verses DESC LIMIT 1", [who], person_row)
}

fn times(n: i64) -> String {
    if n == 1 { "1 verse".to_string() } else { format!("{n} verses") }
}

/// The first verses that name something, quoted from one Bible.
fn quoted(db: &Connection, catalog: &Catalog, table: &str, column: &str, id: &str, named: &str) -> String {
    let Some(version) = catalog.bible(named) else { return String::new() };
    let sql = format!("SELECT v.book_ord, v.chapter, v.verse, v.text FROM {table} x JOIN verses v ON v.version=?1 AND v.book_ord=x.book_ord AND v.chapter=x.chapter AND v.verse=x.verse WHERE x.{column}=?2 ORDER BY x.book_ord, x.chapter, x.verse LIMIT {QUOTED}");
    let lines = index::all(db, &sql, [version.as_str(), id], |r| {
        let book = bible::book_at(number(r, "book_ord")? as u32).map(bible::display).unwrap_or_default();
        Ok(format!("- {book} {}:{} {}", number(r, "chapter")?, number(r, "verse")?, text(r, "text")?))
    });
    lines.join("\n")
}

/// What the Bible dictionaries say under any of these titles.
fn dictionary(db: &Connection, catalog: &Catalog, titles: &[String]) -> Vec<NameEntry> {
    let mut out = Vec::new();
    for title in titles.iter().filter(|t| !t.trim().is_empty()) {
        let sql = "SELECT n.work_id, n.text FROM nodes n JOIN works w ON w.id = n.work_id WHERE w.category='reference' AND n.level='Entry' AND lower(n.title)=lower(?) ORDER BY n.work_id, n.id";
        for (work, entry) in index::all(db, sql, [title.trim()], |r| Ok((text(r, "work_id")?, text(r, "text")?))) {
            let mut entry = index::strip_markers(&entry).trim().to_string();
            if entry.len() > MOST_ENTRY {
                let mut cut = MOST_ENTRY;
                while !entry.is_char_boundary(cut) {
                    cut -= 1;
                }
                entry.truncate(cut);
                entry.push_str(" …");
            }
            if !entry.is_empty() && !out.iter().any(|e: &NameEntry| e.work == work && e.text == entry) {
                out.push(NameEntry { marks: catalog.marks(&work), work, text: entry });
            }
        }
    }
    out
}

/// A person's family, as (what they are to the person, their id, their title).
fn relatives(db: &Connection, id: &str) -> Vec<(&'static str, String, String)> {
    let sql = "SELECT l.kind, l.a, l.b, l.half, p.id, p.title FROM person_links l JOIN people p ON p.id = CASE WHEN l.a=?1 THEN l.b ELSE l.a END WHERE l.a=?1 OR l.b=?1";
    let mut out = index::all(db, sql, [id], |r| {
        let what = match (text(r, "kind")?.as_str(), text(r, "a")? == id, number(r, "half")?) {
            ("parent", true, _) => "child",
            ("parent", false, _) => "parent",
            ("spouse", _, _) => "spouse",
            (_, _, 1) => "half-sibling",
            _ => "sibling",
        };
        Ok((what, text(r, "id")?, text(r, "title")?))
    });
    let order = |what: &str| ["parent", "spouse", "sibling", "half-sibling", "child"].iter().position(|w| *w == what);
    out.sort_by_key(|(what, _, _)| order(what));
    out
}

fn person_record(db: &Connection, catalog: &Catalog, p: Person, named: Option<&str>, family_only: bool) -> NameRecord {
    let family = relatives(db, &p.id);
    let mut said = Vec::new();
    if !family_only {
        if !p.aka.is_empty() {
            said.push(format!("Also called {}.", p.aka));
        }
        said.push(format!("Named in {}.", times(p.verses)));
    }
    for (what, plural) in [("parent", "Parents"), ("spouse", "Married to"), ("sibling", "Brothers and sisters"), ("half-sibling", "Half-brothers and half-sisters"), ("child", "Children")] {
        let those: Vec<&str> = family.iter().filter(|(w, _, _)| *w == what).map(|(_, _, title)| title.as_str()).collect();
        if !those.is_empty() {
            said.push(format!("{plural}: {}.", those.join(", ")));
        }
    }
    let mut body = said.join(" ");
    if let Some(named) = named {
        let verses = quoted(db, catalog, "person_verses", "person_id", &p.id, named);
        if !verses.is_empty() {
            body.push_str(&format!("\n\n{verses}"));
        }
    }
    let mut titles = vec![p.name.clone()];
    titles.extend(p.aka.split(',').map(|a| a.trim().to_string()));
    let _ = &p.gender;
    NameRecord { name: p.id, kind: NameKind::Person, title: p.title, text: body, entries: if family_only { Vec::new() } else { dictionary(db, catalog, &titles) }, related: family.into_iter().map(|(_, id, _)| id).collect() }
}

pub fn person(db: &Connection, catalog: &Catalog, who: &str, named: &str) -> Option<NameRecord> {
    find_person(db, who).map(|p| person_record(db, catalog, p, Some(named), false))
}

pub fn family(db: &Connection, catalog: &Catalog, who: &str) -> Option<NameRecord> {
    find_person(db, who).map(|p| person_record(db, catalog, p, None, true))
}

// ------------------------------------------------------------------------------ places

struct Place {
    id: String,
    name: String,
    kind: String,
    lon: Option<f64>,
    lat: Option<f64>,
    site: String,
    score: i64,
    verses: i64,
    alternatives: String,
}

fn place_row(r: &Row) -> rusqlite::Result<Place> {
    Ok(Place { id: text(r, "id")?, name: text(r, "name")?, kind: text(r, "kind")?, lon: r.get("lon")?, lat: r.get("lat")?, site: text(r, "site")?, score: number(r, "score")?, verses: number(r, "verses")?, alternatives: text(r, "alternatives")? })
}

fn find_place(db: &Connection, place: &str) -> Option<Place> {
    index::one(db, "SELECT * FROM places WHERE id=?1 OR lower(name)=lower(?1) ORDER BY id=?1 DESC, verses DESC LIMIT 1", [place], place_row)
}

/// What is known of where a place is, in a sentence.
fn whereabouts(p: &Place) -> String {
    let kind = if p.kind.is_empty() { "A place".to_string() } else { format!("A {}", p.kind) };
    match (p.lat, p.lon) {
        (Some(lat), Some(lon)) => {
            let sure = match p.score {
                900.. => "",
                500..900 => "probably ",
                _ => "possibly ",
            };
            let site = if p.site.is_empty() || p.site == p.name { String::new() } else { format!("{} ", p.site) };
            format!("{kind}, {sure}at {site}({lat:.4}, {lon:.4}).")
        }
        _ => format!("{kind}; where it was is not known."),
    }
}

fn place_record(db: &Connection, catalog: &Catalog, p: Place, named: Option<&str>) -> NameRecord {
    let mut body = format!("{} Named in {}.", whereabouts(&p), times(p.verses));
    let mut entries = Vec::new();
    if let Some(named) = named {
        let verses = quoted(db, catalog, "place_verses", "place_id", &p.id, named);
        if !verses.is_empty() {
            body.push_str(&format!("\n\n{verses}"));
        }
        entries = dictionary(db, catalog, &[p.name.clone()]);
    }
    NameRecord { name: p.id, kind: NameKind::Place, title: p.name, text: body, entries, related: Vec::new() }
}

pub fn place(db: &Connection, catalog: &Catalog, which: &str, named: &str) -> Option<NameRecord> {
    find_place(db, which).map(|p| place_record(db, catalog, p, Some(named)))
}

/// The book and span of a passage, as the name tables keep them.
fn within(reference: &Reference) -> Option<(u32, u32, u32)> {
    let ord = bible::ord(bible::from_display(&reference.book)?)?;
    let last = if reference.to.1 == 0 { 999 } else { reference.to.1 };
    Some((ord, reference.from.0 * 1000 + reference.from.1, reference.to.0 * 1000 + last))
}

/// The ids a passage names in one of the name tables, in the order they first appear.
fn named_in(db: &Connection, table: &str, column: &str, reference: &Reference) -> Vec<String> {
    let Some((ord, lo, hi)) = within(reference) else { return Vec::new() };
    let sql = format!("SELECT {column} AS id, MIN(chapter*1000+verse) AS first FROM {table} WHERE book_ord=?1 AND chapter*1000+verse BETWEEN ?2 AND ?3 GROUP BY {column} ORDER BY first, {column}");
    index::all(db, &sql, [ord, lo, hi], |r| text(r, "id"))
}

pub fn places_for(db: &Connection, catalog: &Catalog, places: &[String], reference: Option<&Reference>) -> Vec<NameRecord> {
    let mut ids: Vec<String> = places.to_vec();
    if let Some(reference) = reference {
        ids.extend(named_in(db, "place_verses", "place_id", reference));
    }
    let mut out: Vec<NameRecord> = Vec::new();
    for id in ids {
        if let Some(p) = find_place(db, &id).filter(|p| !out.iter().any(|o| o.name == p.id)) {
            out.push(place_record(db, catalog, p, None));
        }
    }
    out
}

/// Everyone and everywhere a passage names, in the order they first appear: people, then places.
pub fn names_in(db: &Connection, catalog: &Catalog, reference: &Reference) -> Vec<NameRecord> {
    let mut out: Vec<NameRecord> = named_in(db, "person_verses", "person_id", reference).iter().filter_map(|id| find_person(db, id)).map(|p| NameRecord { name: p.id, kind: NameKind::Person, title: p.title, text: String::new(), entries: Vec::new(), related: Vec::new() }).collect();
    out.extend(places_for(db, catalog, &[], Some(reference)));
    out
}

/// People and places whose names match, those the Bible names most first.
pub fn find_names(db: &Connection, catalog: &Catalog, words: &str) -> Vec<NameRecord> {
    let like = format!("%{}%", words.trim().to_lowercase());
    let mut found: Vec<(i64, NameRecord)> = index::all(db, "SELECT * FROM people WHERE lower(name) LIKE ?1 OR lower(title) LIKE ?1 OR lower(aka) LIKE ?1 ORDER BY verses DESC LIMIT 40", [like.as_str()], person_row)
        .into_iter().map(|p| (p.verses, NameRecord { name: p.id, kind: NameKind::Person, title: p.title, text: format!("Named in {}.", times(p.verses)), entries: Vec::new(), related: Vec::new() })).collect();
    found.extend(index::all(db, "SELECT * FROM places WHERE lower(name) LIKE ?1 ORDER BY verses DESC LIMIT 40", [like.as_str()], place_row).into_iter().map(|p| (p.verses, place_record(db, catalog, p, None))));
    found.sort_by_key(|(verses, _)| -verses);
    found.into_iter().take(MOST_FOUND).map(|(_, r)| r).collect()
}

// ------------------------------------------------------------------------------ events

/// A year as it is written: negative years are BC, and there is no year 0.
fn year(y: i64, about: bool) -> String {
    let c = if about { "c. " } else { "" };
    if y < 0 { format!("{c}{} BC", -y) } else { format!("{c}AD {y}") }
}

struct Event {
    seq: i64,
    weight: i64,
    id: String,
    title: String,
    kind: String,
    year: Option<i64>,
    end_year: Option<i64>,
    about: bool,
    proposals: String,
    sources: String,
    note: String,
}

fn event_row(r: &Row) -> rusqlite::Result<Event> {
    Ok(Event { seq: number(r, "seq")?, weight: number(r, "weight")?, id: text(r, "id")?, title: text(r, "title")?, kind: text(r, "kind")?, year: r.get("year")?, end_year: r.get("end_year")?, about: number(r, "about")? == 1, proposals: text(r, "proposals")?, sources: text(r, "sources")?, note: text(r, "note")? })
}

fn event_record(db: &Connection, catalog: &Catalog, e: Event, in_full: bool) -> NameRecord {
    let mut said = Vec::new();
    match (e.year, e.end_year) {
        (Some(from), Some(to)) => said.push(format!("{} to {}.", year(from, e.about), year(to, false))),
        (Some(at), None) => said.push(format!("{}.", year(at, e.about))),
        _ => {}
    }
    // A period's note only says which kind of history it belongs to.
    if !e.note.is_empty() && e.kind != "period" {
        said.push(e.note.clone());
    }
    for p in serde_json::from_str::<Vec<Value>>(&e.proposals).unwrap_or_default() {
        if let (Some(y), Some(label)) = (p["year"].as_i64(), p["label"].as_str()) {
            let basis = p["basis"].as_str().map(|b| format!(": {b}")).unwrap_or_default();
            said.push(format!("{label}, {}{basis}.", year(y, p["about"].as_bool().unwrap_or(false))));
        }
    }
    let (mut related, mut entries) = (Vec::new(), Vec::new());
    if in_full {
        related.extend(index::all(db, "SELECT place_id AS id FROM event_places WHERE event_id=?", [e.id.as_str()], |r| text(r, "id")));
        related.extend(index::all(db, "SELECT person_id AS id FROM event_people WHERE event_id=?", [e.id.as_str()], |r| text(r, "id")));
        // Church history is told from the library's own works: each is a passage with its marks.
        for node in serde_json::from_str::<Vec<String>>(&e.sources).unwrap_or_default() {
            if let Some(n) = index::node(db, &node) {
                let said: String = index::strip_markers(&n.text).trim().chars().take(MOST_ENTRY).collect();
                entries.push(NameEntry { marks: catalog.marks(&n.work), work: n.work, text: said });
            }
        }
    }
    NameRecord { name: e.id, kind: NameKind::Event, title: e.title, text: said.join(" "), entries, related }
}

fn find_event(db: &Connection, which: &str) -> Option<Event> {
    index::one(db, "SELECT * FROM events WHERE id=?1 OR lower(title)=lower(?1) ORDER BY id=?1 DESC, seq LIMIT 1", [which], event_row)
}

pub fn event(db: &Connection, catalog: &Catalog, which: &str) -> Option<NameRecord> {
    find_event(db, which).map(|e| event_record(db, catalog, e, true))
}

/// The events for a timeline: those named, those of some periods, those a passage covers, and
/// those whose titles match some words; in the order of history.
pub fn events_for(db: &Connection, catalog: &Catalog, events: &[String], periods: &[String], reference: Option<&Reference>, words: &str) -> Vec<NameRecord> {
    events_found(db, events, periods, reference, words).into_iter().map(|e| event_record(db, catalog, e, false)).collect()
}

fn events_found(db: &Connection, events: &[String], periods: &[String], reference: Option<&Reference>, words: &str) -> Vec<Event> {
    let mut ids: Vec<String> = events.iter().filter_map(|e| find_event(db, e)).map(|e| e.id).collect();
    for period in periods {
        let Some(p) = find_event(db, period).filter(|p| p.kind == "period") else { continue };
        if let (Some(from), Some(to)) = (p.year, p.end_year) {
            ids.extend(index::all(db, "SELECT id FROM events WHERE kind != 'period' AND kind = ?1 AND year BETWEEN ?2 AND ?3", rusqlite::params![p.note, from, to], |r| text(r, "id")));
        }
    }
    if let Some((ord, lo, hi)) = reference.and_then(within) {
        ids.extend(index::all(db, "SELECT DISTINCT event_id AS id FROM event_verses WHERE book_ord=?1 AND chapter*1000+verse BETWEEN ?2 AND ?3", [ord, lo, hi], |r| text(r, "id")));
    }
    if !words.trim().is_empty() {
        ids.extend(index::all(db, "SELECT id FROM events WHERE kind != 'period' AND lower(title) LIKE ?", [format!("%{}%", words.trim().to_lowercase())], |r| text(r, "id")));
    }
    let mut found: Vec<Event> = Vec::new();
    for id in ids {
        if !found.iter().any(|e| e.id == id) {
            found.extend(find_event(db, &id));
        }
    }
    found.sort_by_key(|e| e.seq);
    found
}

// ------------------------------------------------------- for a map, a family tree, a timeline

fn millionths(degrees: f64) -> i32 {
    (degrees * 1_000_000.0).round() as i32
}

fn map_place(p: Place) -> MapPlace {
    let at = match (p.lat, p.lon) {
        (Some(lat), Some(lon)) => Some(MapSite { site: p.site.clone(), latitude: millionths(lat), longitude: millionths(lon), confidence: p.score.clamp(0, 1000) as u32 }),
        _ => None,
    };
    let others = serde_json::from_str::<Vec<Value>>(&p.alternatives).unwrap_or_default().iter().filter_map(|a| {
        Some(MapSite { site: a["site"].as_str().unwrap_or("").to_string(), latitude: millionths(a["lat"].as_f64()?), longitude: millionths(a["lon"].as_f64()?), confidence: a["score"].as_i64().unwrap_or(0).clamp(0, 1000) as u32 })
    }).collect();
    MapPlace { name: p.id, title: p.name, kind: p.kind, at, others, verses: p.verses.max(0) as u32 }
}

/// The places for a map: those named, then those a passage names in the order they appear.
pub fn map_places(db: &Connection, places: &[String], reference: Option<&Reference>) -> Vec<MapPlace> {
    let mut ids: Vec<String> = places.to_vec();
    if let Some(reference) = reference {
        ids.extend(named_in(db, "place_verses", "place_id", reference));
    }
    let mut out: Vec<MapPlace> = Vec::new();
    for id in ids {
        if let Some(p) = find_place(db, &id).filter(|p| !out.iter().any(|o| o.name == p.id)) {
            out.push(map_place(p));
        }
    }
    out
}

/// A person and their immediate family: parents, husband or wife, brothers and sisters, children.
pub fn family_tree(db: &Connection, who: &str) -> Option<FamilyTree> {
    let p = find_person(db, who)?;
    let sql = "SELECT l.kind, l.a, l.half, l.refs, l.given, o.id, o.title FROM person_links l JOIN people o ON o.id = CASE WHEN l.a=?1 THEN l.b ELSE l.a END WHERE l.a=?1 OR l.b=?1";
    let mut relatives = index::all(db, sql, [p.id.as_str()], |r| {
        let relation = match (text(r, "kind")?.as_str(), text(r, "a")? == p.id, number(r, "half")?) {
            ("parent", true, _) => Relation::Child,
            ("parent", false, _) => Relation::Parent,
            ("spouse", _, _) => Relation::Spouse,
            (_, _, 1) => Relation::HalfSibling,
            _ => Relation::Sibling,
        };
        Ok(Relative { name: text(r, "id")?, title: text(r, "title")?, relation, references: serde_json::from_str(&text(r, "refs")?).unwrap_or_default(), stated: number(r, "given")? == 1 })
    });
    let order = |r: &Relative| [Relation::Parent, Relation::Spouse, Relation::Sibling, Relation::HalfSibling, Relation::Child].iter().position(|x| *x == r.relation);
    relatives.sort_by_key(order);
    Some(FamilyTree { name: p.id, title: p.title, relatives })
}

/// The events for a timeline, in the order of history.
pub fn timeline(db: &Connection, events: &[String], periods: &[String], reference: Option<&Reference>, words: &str) -> Vec<TimelineEvent> {
    events_found(db, events, periods, reference, words).into_iter().map(|e| {
        let proposals = serde_json::from_str::<Vec<Value>>(&e.proposals).unwrap_or_default().iter().filter_map(|p| {
            Some(DateProposal { year: p["year"].as_i64()? as i32, label: p["label"].as_str().unwrap_or("").to_string(), basis: p["basis"].as_str().unwrap_or("").to_string(), about: p["about"].as_bool().unwrap_or(false) })
        }).collect();
        let kind = match e.kind.as_str() {
            "period" => HistoryKind::Period,
            "church" => HistoryKind::Church,
            _ => HistoryKind::Bible,
        };
        // A period's note only says which history it belongs to.
        let note = if kind == HistoryKind::Period { String::new() } else { e.note };
        TimelineEvent { name: e.id, title: e.title, kind, year: e.year.map(|y| y as i32), end_year: e.end_year.map(|y| y as i32), about: e.about, proposals, weight: e.weight.clamp(1, 3) as u32, note }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years_are_written_as_history_writes_them() {
        assert_eq!(year(-4004, true), "c. 4004 BC");
        assert_eq!(year(325, false), "AD 325");
    }
}
