// The places the Bible names, with real fields. Ported from the original's `st/index/places.py`.

use rusqlite::{Connection, Row};
use serde_json::Value;
use shared::{PersonWith, Place, PlaceDetail, PlaceHere, PlacePage, PlaceWith, Reference, Site};

use crate::catalog::Catalog;
use crate::index::{self, number, text};
use crate::{events, people, verselist};

/// How many places a person's page shows, and how many people a place's page.
const CO_NAMED: u32 = 25;
const CO_NAMED_PEOPLE: u32 = 40;

fn millionths(degrees: f64) -> i32 {
    (degrees * 1_000_000.0).round() as i32
}

fn place(r: &Row) -> rusqlite::Result<Place> {
    let (lon, lat): (Option<f64>, Option<f64>) = (r.get("lon")?, r.get("lat")?);
    let at = match (lon, lat) {
        (Some(lon), Some(lat)) => Some(Site { site: text(r, "site")?, longitude: millionths(lon), latitude: millionths(lat), score: number(r, "score")?.max(0) as u32 }),
        _ => None,
    };
    let others = serde_json::from_str::<Vec<Value>>(&text(r, "alternatives")?).unwrap_or_default().iter().filter_map(|a| {
        Some(Site { site: a["site"].as_str().unwrap_or("").to_string(), longitude: millionths(a["lon"].as_f64()?), latitude: millionths(a["lat"].as_f64()?), score: a["score"].as_i64().unwrap_or(0).max(0) as u32 })
    }).collect();
    Ok(Place { id: text(r, "id")?, name: text(r, "name")?, kind: text(r, "kind")?, at, precision_m: r.get::<_, Option<i64>>("precision_m")?.map(|m| m.max(0) as u32), others, verses: number(r, "verses")?.max(0) as u32 })
}

/// The places with these names, in the order given, and the names not found. A name that is no
/// id may still be a place's name ('Antioch'): it then means the place of that name the Bible
/// names most often.
pub fn by_ids(db: &Connection, names: &[String]) -> (Vec<Place>, Vec<String>) {
    let (mut found, mut missing): (Vec<Place>, Vec<String>) = (Vec::new(), Vec::new());
    for want in names {
        let by_id = index::one(db, "SELECT * FROM places WHERE id=?", [want.as_str()], place);
        let by_name = || index::one(db, "SELECT * FROM places WHERE lower(name)=lower(?) ORDER BY verses DESC LIMIT 1", [want.replace('-', " ")], place);
        match by_id.or_else(by_name) {
            None => missing.push(want.clone()),
            Some(p) if found.iter().any(|have| have.id == p.id) => {}
            Some(p) => found.push(p),
        }
    }
    (found, missing)
}

/// Places whose name matches: exact names first, then by how often the Bible names them.
pub fn search(db: &Connection, name: &str, limit: u32) -> Vec<Place> {
    index::all(db, "SELECT * FROM places WHERE name LIKE ?1 ORDER BY lower(name)=lower(?2) DESC, verses DESC LIMIT ?3", rusqlite::params![format!("%{name}%"), name, limit], place)
}

/// The places a passage names, in the order they first appear, each with its verses there.
pub fn for_refs(db: &Connection, reference: &Reference) -> Vec<PlaceHere> {
    in_ranges(db, &verselist::ranges_of(reference))
}

pub fn in_ranges(db: &Connection, ranges: &[(u32, u32, u32, u32)]) -> Vec<PlaceHere> {
    let mut out: Vec<PlaceHere> = Vec::new();
    for &(book, ch, lo, hi) in ranges {
        let sql = "SELECT p.*, group_concat(v.verse) AS here, min(v.verse) AS first FROM place_verses v JOIN places p ON p.id = v.place_id WHERE v.book_ord=?1 AND v.chapter=?2 AND v.verse BETWEEN ?3 AND ?4 GROUP BY p.id ORDER BY first, p.name";
        for (p, here) in index::all(db, sql, [book, ch, lo, hi], |r| Ok((place(r)?, text(r, "here")?))) {
            let mut verses: Vec<u32> = here.split(',').filter_map(|v| v.parse().ok()).collect();
            verses.sort();
            verses.dedup();
            let here = verses.into_iter().map(|v| (ch, v));
            match out.iter_mut().find(|have| have.place.id == p.id) {
                Some(have) => have.here.extend(here),
                None => out.push(PlaceHere { place: p, here: here.collect() }),
            }
        }
    }
    out
}

/// One place by its id: where it is, every verse naming it, and its dictionary entries.
pub fn detail(db: &Connection, catalog: &Catalog, id: &str) -> Option<PlaceDetail> {
    let p = index::one(db, "SELECT * FROM places WHERE id=?", [id], place)?;
    let verses = verselist::verses_of(db, "place_verses", "place_id", id).into_iter().map(verselist::ref_text).collect();
    Some(PlaceDetail { entries: people::dictionary_entries(db, catalog, &[p.name.clone()]), place: p, verses })
}

/// The located places named in the same verses as a person, the most often named together
/// first. Being named together is not a claim that the person was there.
pub fn named_with_person(db: &Connection, person: &str) -> Vec<PlaceWith> {
    let sql = "SELECT p.*, count(*) AS together FROM person_verses v JOIN place_verses pv ON pv.book_ord = v.book_ord AND pv.chapter = v.chapter AND pv.verse = v.verse JOIN places p ON p.id = pv.place_id WHERE v.person_id=?1 AND p.lon IS NOT NULL GROUP BY p.id ORDER BY together DESC, p.verses DESC, p.name LIMIT ?2";
    index::all(db, sql, rusqlite::params![person, CO_NAMED], |r| Ok(PlaceWith { place: place(r)?, together: number(r, "together")? as u32 }))
}

/// The people named in the same verses as a place, the most often named together first.
fn people_named_with(db: &Connection, place: &str) -> Vec<PersonWith> {
    let sql = "SELECT p.id, p.title, p.verses, count(*) AS together FROM place_verses v JOIN person_verses pv ON pv.book_ord = v.book_ord AND pv.chapter = v.chapter AND pv.verse = v.verse JOIN people p ON p.id = pv.person_id WHERE v.place_id=?1 GROUP BY p.id ORDER BY together DESC, p.verses DESC, p.title LIMIT ?2";
    index::all(db, sql, rusqlite::params![place, CO_NAMED_PEOPLE], |r| Ok(PersonWith { id: text(r, "id")?, title: text(r, "title")?, verses: number(r, "verses")?.max(0) as u32, together: number(r, "together")? as u32 }))
}

/// Everything a place's page shows, for a place by id or by name.
pub fn page(db: &Connection, catalog: &Catalog, which: &str, bible: &str) -> Option<PlacePage> {
    let p = by_ids(db, &[which.to_string()]).0.into_iter().next()?;
    let verses = verselist::verses_of(db, "place_verses", "place_id", &p.id);
    Some(PlacePage {
        entries: people::dictionary_entries(db, catalog, &[p.name.clone()]), people: people_named_with(db, &p.id),
        verse_list: verselist::listing(db, catalog, &verses, bible, true), events: events::for_place(db, &p.id, None), place: p,
    })
}
