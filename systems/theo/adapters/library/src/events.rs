// Events in the Bible and in church history, and periods, with real fields. Ported from the
// original's `st/index/events.py`: finding by name, passage, person, place, years and title,
// and one event in full. How a date is written is in the shared crate (`date_text`).

use std::sync::LazyLock;

use regex::Regex;
use rusqlite::{Connection, Row};
use serde_json::Value;
use shared::{DateProposal, EventFull, EventSource, HistoryKind, Reference, TimelineEvent};

use crate::catalog::Catalog;
use crate::index::{self, number, text};
use crate::{bible, cite, people, places, verselist};

/// An event as the index keeps it: what a timeline draws, and what only its own page shows.
pub struct Event {
    pub drawn: TimelineEvent,
    pub note: Option<String>,
    /// The passages of the library it is told from; None when it cites nothing at all.
    pub sources: Option<Vec<String>>,
}

fn event(r: &Row) -> rusqlite::Result<Event> {
    let year = |column: &str| -> rusqlite::Result<Option<i32>> { Ok(r.get::<_, Option<i64>>(column)?.map(|y| y as i32)) };
    let kind = HistoryKind::from_word(&text(r, "kind")?).unwrap_or(HistoryKind::Bible);
    let proposals = serde_json::from_str::<Vec<Value>>(&text(r, "proposals")?).unwrap_or_default().iter().filter_map(|p| {
        Some(DateProposal { year: p["year"].as_i64()? as i32, label: p["label"].as_str().unwrap_or("").to_string(), basis: p["basis"].as_str().unwrap_or("").to_string(), about: p["about"].as_bool().unwrap_or(false) })
    }).collect();
    let note: Option<String> = r.get("note")?;
    // A period's note is which history it belongs to.
    let (period_of, note) = if kind == HistoryKind::Period { (Some(note.as_deref().and_then(HistoryKind::from_word).unwrap_or(HistoryKind::Bible)), None) } else { (None, note) };
    let sources: Option<String> = r.get("sources")?;
    Ok(Event {
        drawn: TimelineEvent { id: text(r, "id")?, title: text(r, "title")?, kind, period_of, year: year("year")?, end_year: year("end_year")?, about: number(r, "about")? != 0, lo: year("lo")?, hi: year("hi")?, proposals, weight: number(r, "weight")?.max(0) as u32, seq: number(r, "seq")?.max(0) as u32 },
        note,
        sources: sources.map(|s| serde_json::from_str(&s).unwrap_or_default()),
    })
}

/// 'Construction of Solomon's Temple' gives 'construction-of-solomons-temple'.
pub fn slug(title: &str) -> String {
    static NOT_PLAIN: LazyLock<Regex> = LazyLock::new(|| Regex::new("[^a-z0-9]+").unwrap());
    NOT_PLAIN.replace_all(&title.to_lowercase().replace(['\'', '’'], ""), "-").trim_matches('-').to_string()
}

fn get(db: &Connection, id: &str) -> Option<Event> {
    index::one(db, "SELECT * FROM events WHERE id=?", [id.trim()], event)
}

/// An event by its id, or by its title ('The Exodus from Egypt' finds exodus-from-egypt).
fn named(db: &Connection, want: &str) -> Option<Event> {
    static THE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^the\s+").unwrap());
    get(db, want).or_else(|| get(db, &slug(want))).or_else(|| get(db, &slug(&THE.replace(want, ""))))
}

/// The events with these names, in the order given and each once, and the names not found.
pub fn by_ids(db: &Connection, names: &[String]) -> (Vec<TimelineEvent>, Vec<String>) {
    let (mut found, mut missing): (Vec<TimelineEvent>, Vec<String>) = (Vec::new(), Vec::new());
    for want in names {
        match named(db, want) {
            None => missing.push(want.clone()),
            Some(e) if found.iter().any(|have| have.id == e.drawn.id) => {}
            Some(e) => found.push(e.drawn),
        }
    }
    (found, missing)
}

/// One kind only; or, with none asked for, events but not periods.
fn of_kind(events: Vec<Event>, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
    events.into_iter().map(|e| e.drawn).filter(|e| match kind { Some(kind) => e.kind == kind, None => e.kind != HistoryKind::Period }).collect()
}

/// The events whose verses fall in a passage, in date order.
pub fn for_refs(db: &Connection, reference: &Reference, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
    in_ranges(db, &verselist::ranges_of(reference), kind)
}

fn in_ranges(db: &Connection, ranges: &[(u32, u32, u32, u32)], kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
    let mut ids: Vec<String> = Vec::new();
    for &(book, ch, lo, hi) in ranges {
        for id in index::all(db, "SELECT DISTINCT event_id FROM event_verses WHERE book_ord=?1 AND chapter=?2 AND verse BETWEEN ?3 AND ?4", [book, ch, lo, hi], |r| text(r, "event_id")) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    let mut found: Vec<TimelineEvent> = by_ids(db, &ids).0.into_iter().filter(|e| kind.is_none_or(|k| e.kind == k)).collect();
    found.sort_by_key(|e| e.seq);
    found
}

/// The events a person takes part in, in date order.
pub fn for_person(db: &Connection, person: &str, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
    of_kind(index::all(db, "SELECT e.* FROM event_people p JOIN events e ON e.id = p.event_id WHERE p.person_id=? ORDER BY e.seq", [person], event), kind)
}

/// The events that happen at a place, in date order.
pub fn for_place(db: &Connection, place: &str, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
    of_kind(index::all(db, "SELECT e.* FROM event_places p JOIN events e ON e.id = p.event_id WHERE p.place_id=? ORDER BY e.seq", [place], event), kind)
}

/// The events (or, asked for periods, the periods) that overlap the years lo to hi.
pub fn in_range(db: &Connection, lo: i32, hi: i32, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
    of_kind(index::all(db, "SELECT * FROM events WHERE year IS NOT NULL AND lo <= ?1 AND coalesce(end_year, hi) >= ?2 ORDER BY seq", [hi, lo], event), kind)
}

/// Events whose title has these words, the more important first, then by date.
fn search(db: &Connection, q: &str, kind: Option<HistoryKind>, limit: usize) -> Vec<TimelineEvent> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\w']+").unwrap());
    let lower = q.to_lowercase();
    let words: Vec<String> = WORD.find_iter(&lower).map(|w| w.as_str()).filter(|w| !["the", "of", "a"].contains(w)).map(|w| format!("%{w}%")).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let sql = format!("SELECT * FROM events WHERE {} ORDER BY weight DESC, seq", vec!["lower(title) LIKE ?"; words.len()].join(" AND "));
    of_kind(index::all(db, &sql, rusqlite::params_from_iter(words.iter()), event), kind).into_iter().take(limit).collect()
}

/// '-1050..-580', '1500..1650', '1050 BC..580 BC', '1050..580 BC', '4 BC..AD 70' as (lo, hi).
pub fn parse_years(typed: &str) -> Option<(i32, i32)> {
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*(?:\.\.|–|—|\bto\b)\s*").unwrap());
    static SIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:(AD|BC)\s*)?(-?\d+)\s*(AD|BC)?$").unwrap());
    let sides: Vec<&str> = BETWEEN.split(typed.trim()).collect();
    if sides.len() != 2 {
        return None;
    }
    let mut eras = Vec::new();
    for side in sides {
        let m = SIDE.captures(side.trim())?;
        let era = m.get(1).or(m.get(3)).map(|e| e.as_str().to_uppercase()).unwrap_or_default();
        eras.push((era, m[2].parse::<i64>().ok()?));
    }
    // '1050..580 BC': both BC.
    if eras[1].0 == "BC" && eras[0].0.is_empty() {
        eras[0].0 = "BC".to_string();
    }
    let year = |(era, n): &(String, i64)| (if era == "BC" { -n.abs() } else { *n }).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let (a, b) = (year(&eras[0]), year(&eras[1]));
    Some(if a <= b { (a, b) } else { (b, a) })
}

/// The events some words find: a span of years, a passage, a person, a place (an id, then a
/// name) or a title, tried in that order.
pub fn lookup(db: &Connection, query: &str, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
    if let Some((lo, hi)) = parse_years(query) {
        return in_range(db, lo, hi, kind);
    }
    if let Some(refs) = bible::parse(query).filter(|refs| !refs.is_empty()) {
        return in_ranges(db, &refs.iter().flat_map(verselist::ranges_of_ref).collect::<Vec<_>>(), kind);
    }
    let asked = query.trim();
    if let Some(p) = people::get(db, asked) {
        return for_person(db, &p.id, kind);
    }
    let place = places::by_ids(db, &[asked.to_string()]).0.into_iter().next();
    if let Some(p) = place.as_ref().filter(|p| p.id == asked) {
        return for_place(db, &p.id, kind);
    }
    if let Some(theirs) = people::resolve(db, query).map(|p| for_person(db, &p.id, kind)).filter(|found| !found.is_empty()) {
        return theirs;
    }
    let titled = search(db, query, kind, 30);
    if !titled.is_empty() {
        return titled;
    }
    place.map(|p| for_place(db, &p.id, kind)).unwrap_or_default()
}

/// One event in full: its date and proposals, note, verses (grouped by book), people, places
/// (with where they are, for a small map) and its sources in the library, each with its
/// citation and its work's marks.
pub fn detail(db: &Connection, catalog: &Catalog, which: &str) -> Option<EventFull> {
    let e = named(db, which)?;
    let id = e.drawn.id.as_str();
    let verses = verselist::verses_of(db, "event_verses", "event_id", id);
    let lengths = verselist::lengths(db, verses.iter().map(|v| v.0));
    // The first run of verses, as a reference to open: 'Exodus 12:31–42'.
    let passage = verselist::runs(&verses, &lengths).first().map(|(first, last)| format!("{} {}", verselist::book_name(first.0).replace("Psalms", "Psalm"), verselist::run_text(*first, *last))).unwrap_or_default();
    let who = index::all(db, "SELECT person_id FROM event_people WHERE event_id=?", [id], |r| text(r, "person_id")).iter().filter_map(|p| people::get(db, p)).map(|p| (p.id, p.title)).collect();
    let at = index::all(db, "SELECT place_id FROM event_places WHERE event_id=?", [id], |r| text(r, "place_id"));
    let sources = e.sources.map(|nodes| nodes.iter().filter_map(|node| index::node(db, node)).map(|n| EventSource { citation: cite::cite(db, catalog, &n.id, None), marks: catalog.marks(&n.work), place: n.id, work: n.work }).collect());
    Some(EventFull { verses: verselist::by_book(&verses, &lengths), verse_count: verses.len() as u32, passage, people: who, places: places::by_ids(db, &at).0, sources, note: e.note, event: e.drawn })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_becomes_the_name_an_event_is_kept_under() {
        assert_eq!(slug("Construction of Solomon's Temple"), "construction-of-solomons-temple");
        assert_eq!(slug("  The Exodus — from Egypt! "), "the-exodus-from-egypt");
    }

    #[test]
    fn a_span_of_years_is_read_however_it_is_typed() {
        assert_eq!(parse_years("-1050..-580"), Some((-1050, -580)));
        assert_eq!(parse_years("1500..1650"), Some((1500, 1650)));
        assert_eq!(parse_years("1050 BC..580 BC"), Some((-1050, -580)));
        assert_eq!(parse_years("1050..580 BC"), Some((-1050, -580)));
        assert_eq!(parse_years("4 BC..AD 70"), Some((-4, 70)));
        assert_eq!(parse_years("1650 to 1500"), Some((1500, 1650)));
        assert_eq!(parse_years("ad 30 – 70"), Some((30, 70)));
        assert_eq!(parse_years("Abraham"), None);
        assert_eq!(parse_years("1500"), None);
    }
}
