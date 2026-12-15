use c_browsing__names::{step, In, Out, State};
use shared::*;

const T: u64 = 1_800_000_000;

fn record(name: &str, kind: NameKind, text: &str, related: &[&str]) -> NameRecord {
    NameRecord { name: name.into(), kind, title: name.to_uppercase(), text: text.into(), related: related.iter().map(|s| s.to_string()).collect() }
}

/// Stands in for the library. It knows Abraham, Hebron, Ur and the exodus; a dictionary still in
/// copyright has an entry on each of the first three and a proposed date for the exodus, which
/// it shows only to the owner and never when the text is wanted for a model.
struct Shelf;
impl Shelf {
    fn full(&self, name: &str, kind: NameKind, open: &str, sight: Sight) -> NameRecord {
        let text = if sight.owner && !sight.for_model { format!("{open} | ISBE: kept from other readers") } else { open.to_string() };
        record(name, kind, &text, &[])
    }
    fn a_place(&self, name: &str) -> Option<NameRecord> {
        match name {
            "hebron" | "Hebron" => Some(record("hebron", NameKind::Place, "31.53N 35.10E, certain", &[])),
            "ur" => Some(record("ur", NameKind::Place, "30.96N 46.10E, likely", &[])),
            // A careless library: asked for a place, it offers a person of that name.
            "abraham" => Some(record("abraham", NameKind::Person, "Father of Isaac", &[])),
            _ => None,
        }
    }
}
impl Library for Shelf {
    fn bible_outline(&self, bible: &str) -> Vec<(String, Vec<u32>)> {
        if bible == "kjv" { vec![("Genesis".to_string(), vec![31, 25])] } else { vec![] }
    }
    fn understand(&self, typed: &str) -> Option<Reference> {
        (typed == "Gen 13").then(|| Reference { book: "Genesis".into(), from: (13, 0), to: (13, 0), written: "Genesis 13".into() })
    }
    fn find_names(&self, words: &str) -> Vec<NameRecord> {
        if words != "he" { return vec![]; }
        vec![record("heber", NameKind::Person, "11 verses", &[]), record("hebron", NameKind::Place, "70 verses", &[]), record("hezekiah-reigns", NameKind::Event, "715 BC", &[])]
    }
    fn person(&self, who: &str, bible: &str, sight: Sight) -> Option<NameRecord> {
        match who {
            "abraham" => Some(self.full("abraham", NameKind::Person, &format!("Father of Isaac ({bible})"), sight)),
            "hebron" => self.a_place(who), // careless again
            _ => None,
        }
    }
    fn family(&self, who: &str) -> Option<NameRecord> {
        (who == "abraham").then(|| record("abraham", NameKind::Person, "Father of Isaac", &["terah", "sarah", "isaac"]))
    }
    fn place(&self, place: &str, _bible: &str, sight: Sight) -> Option<NameRecord> {
        match place {
            "hebron" => Some(self.full("hebron", NameKind::Place, "31.53N 35.10E, certain", sight)),
            _ => self.a_place(place),
        }
    }
    fn places_for(&self, places: &[String], reference: Option<&Reference>) -> Vec<NameRecord> {
        let mut found: Vec<NameRecord> = places.iter().filter_map(|p| self.a_place(p)).collect();
        if reference.is_some() { found.extend(self.a_place("hebron")); }
        found
    }
    fn event(&self, event: &str, sight: Sight) -> Option<NameRecord> {
        (event == "exodus").then(|| self.full("exodus", NameKind::Event, "1446 BC", sight))
    }
    fn events_for(&self, events: &[String], periods: &[String], reference: Option<&Reference>, words: &str) -> Vec<NameRecord> {
        let mut found = vec![];
        if events.iter().any(|e| e == "exodus") || words == "exodus" { found.push(record("exodus", NameKind::Event, "1446 BC", &["egypt"])); }
        if periods.iter().any(|p| p == "patriarchs") || reference.is_some() { found.push(record("call-of-abram", NameKind::Event, "2091 BC", &["ur"])); }
        if events.iter().any(|e| e == "abraham") { found.push(record("abraham", NameKind::Person, "Father of Isaac", &[])); }
        found
    }
}

fn ask(owner: bool, op: NamesOp) -> Result<BrowseAnswer, String> {
    let request = NamesRequest { id: 7, now: T, reader: Reader { id: if owner { 1 } else { 2 }, owner }, op };
    let (_, out) = step(State::default(), In::Requests(request), &Shelf);
    assert_eq!(out.len(), 1, "one request, one reply");
    let Out::RequestsReply(reply) = out.into_iter().next().unwrap();
    assert_eq!(reply.id, 7);
    reply.result.map(|a| match a { Answer::Browse(b) => b, other => panic!("not a browsing answer: {other:?}") })
}
fn text(owner: bool, op: NamesOp) -> String {
    match ask(owner, op) { Ok(BrowseAnswer::Text(t)) => t, other => panic!("not text: {other:?}") }
}
fn names(owner: bool, op: NamesOp) -> Vec<String> {
    match ask(owner, op) { Ok(BrowseAnswer::Lines(l)) => l.into_iter().map(|l| l.place).collect(), other => panic!("not lines: {other:?}") }
}
fn strings(names: &[&str]) -> Vec<String> { names.iter().map(|s| s.to_string()).collect() }
fn person(who: &str) -> NamesOp { NamesOp::Person { who: who.into(), bible: "kjv".into() } }
fn place(place: &str) -> NamesOp { NamesOp::Place { place: place.into(), bible: "kjv".into() } }
fn places_for(places: &[&str], reference: &str) -> NamesOp { NamesOp::PlacesFor { places: strings(places), reference: reference.into() } }
fn events_for(events: &[&str], periods: &[&str], reference: &str, words: &str) -> NamesOp {
    NamesOp::EventsFor { events: strings(events), periods: strings(periods), reference: reference.into(), words: words.into() }
}

#[test]
fn entries_are_what_the_reader_may_see() {
    for op in [person("abraham"), place("hebron"), NamesOp::Event { event: "exodus".into() }] {
        let shown = text(false, op.clone());
        assert!(!shown.contains("ISBE"), "a reader is not shown the kept entry: {shown}");
        assert!(!shown.is_empty(), "but is shown the rest");
        let owner = text(true, op);
        assert!(owner.starts_with(&shown) && owner.contains("ISBE"), "the owner sees it all: {owner}");
    }
}

#[test]
fn unknown_names_are_left_out() {
    // For a map: what is not a place is left out, whether the library has nothing by that name
    // or has something of another kind.
    assert_eq!(names(false, places_for(&["hebron", "atlantis", "abraham", " ", "ur"], "")), ["hebron", "ur"]);
    assert_eq!(names(false, places_for(&["atlantis"], "")), Vec::<String>::new());
    // For a timeline, likewise.
    assert_eq!(names(false, events_for(&["exodus", "the-flood-of-1953", "abraham"], &[], "", "")), ["exodus"]);
    // One thing in full: nothing of that kind by that name is said so, never something else shown.
    assert_eq!(ask(false, person("melchizedek-ii")), Err("No person 'melchizedek-ii'".to_string()));
    assert_eq!(ask(false, person("hebron")), Err("No person 'hebron'".to_string()));
    assert_eq!(ask(false, place("abraham")), Err("No place 'abraham'".to_string()));
    assert_eq!(ask(false, NamesOp::Event { event: "abraham".into() }), Err("No event 'abraham'".to_string()));
    assert_eq!(ask(false, NamesOp::Family { who: "hebron".into() }), Err("No person 'hebron'".to_string()));
}

#[test]
fn a_passage_is_understood_first_and_other_text_is_no_passage() {
    assert_eq!(names(false, places_for(&["ur"], "Gen 13")), ["ur", "hebron"]);
    assert_eq!(names(false, places_for(&["ur"], "not a reference")), ["ur"]);
    assert_eq!(names(false, places_for(&[], "not a reference")), Vec::<String>::new());
    assert_eq!(names(false, events_for(&[], &[], " Gen 13 ", "")), ["call-of-abram"]);
    assert_eq!(names(false, events_for(&["exodus"], &[], "gibberish", "")), ["exodus"]);
    assert_eq!(names(false, events_for(&[], &["patriarchs"], "", "exodus")), ["exodus", "call-of-abram"]);
}

#[test]
fn asking_for_nothing_is_refused() {
    assert_eq!(ask(false, NamesOp::Search { words: "  ".into() }), Err("Give q".to_string()));
    assert_eq!(ask(false, places_for(&[" "], " ")), Err("Give ids or ref".to_string()));
    assert_eq!(ask(false, events_for(&[], &[""], "", " ")), Err("Give ids, periods, ref or q".to_string()));
}

#[test]
fn verses_come_from_a_bible_the_library_has() {
    assert_eq!(text(false, person(" abraham ")), "Father of Isaac (kjv)");
    assert_eq!(ask(false, NamesOp::Person { who: "abraham".into(), bible: "nope".into() }), Err("Unknown Bible: nope".to_string()));
    assert_eq!(ask(false, NamesOp::Place { place: "hebron".into(), bible: "nope".into() }), Err("Unknown Bible: nope".to_string()));
}

#[test]
fn a_search_finds_people_and_places_and_says_which() {
    let Ok(BrowseAnswer::Lines(lines)) = ask(false, NamesOp::Search { words: " he ".into() }) else { panic!() };
    let found: Vec<(&str, &str)> = lines.iter().map(|l| (l.place.as_str(), l.detail.as_str())).collect();
    assert_eq!(found, [("heber", "person"), ("hebron", "place")]);
}

#[test]
fn a_family_is_the_person_then_their_relatives() {
    let Ok(BrowseAnswer::Lines(lines)) = ask(false, NamesOp::Family { who: "abraham".into() }) else { panic!() };
    assert_eq!(lines[0], BrowseLine { place: "abraham".into(), title: "ABRAHAM".into(), detail: "Father of Isaac".into() });
    assert_eq!(lines[1..].iter().map(|l| l.place.as_str()).collect::<Vec<_>>(), ["terah", "sarah", "isaac"]);
}
