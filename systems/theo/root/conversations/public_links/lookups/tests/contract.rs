use c_conversations__public_links__lookups::{step, In, Out, State};
use shared::*;

const SECRET: &str = "OWNER-ONLY-WORDS";

/// Stands in for the library, and hands back everything it has, whoever it is for: a few places
/// (two of them called Antioch), three families (two men called Isaac), three events. Each place
/// has dictionary entries and one event has sources; some of them are from works kept to the owner.
struct Shelf;
const OWNERS: Marks = Marks { owner_only: true, others_only: false, not_for_models: false };
const FREE: Marks = Marks { owner_only: false, others_only: false, not_for_models: false };
const STAND_IN: Marks = Marks { owner_only: false, others_only: true, not_for_models: false };

/// "antioch-1" is called "Antioch", "isaac_616" is called "Isaac".
fn called(id: &str) -> String {
    let name = id.split(['-', '_']).next().unwrap_or(id);
    name[..1].to_uppercase() + &name[1..]
}
fn place(id: &str) -> Place {
    Place { id: id.into(), name: called(id), kind: "settlement".into(), at: None, precision_m: None, others: vec![], verses: 3 }
}
fn who(id: &str) -> BiblePerson {
    BiblePerson { id: id.into(), name: called(id), title: called(id), aka: String::new(), gender: String::new(), verses: 9 }
}
fn person(id: &str, relatives: &[&str]) -> Family {
    let children = relatives.iter().map(|r| Relative { person: who(r), ancestors: 0, descendants: 0, references: vec![], stated: true, note: None, with: None, half: None, via: vec![] }).collect();
    Family { person: who(id), ancestors: 0, descendants: 0, parents: vec![], spouses: vec![], children, siblings: vec![], names: vec![] }
}
fn event(id: &str) -> TimelineEvent {
    TimelineEvent { id: id.into(), title: format!("The {}", id.replace('-', " ")), kind: HistoryKind::Bible, period_of: None, year: Some(-931), end_year: None, about: true, lo: None, hi: None, proposals: vec![], weight: 2, seq: 0 }
}
const PLACES: [&str; 7] = ["antioch-2", "antioch-1", "lystra", "jerusalem", "egypt", "shechem", "iconium"];
const EVENTS: [&str; 4] = ["kingdom-divided", "exodus-from-egypt", "kings", "first-journey"];
/// The library's own name first; failing that, the first it has that is called so.
fn the_place(asked: &str) -> Option<&'static str> {
    PLACES.iter().find(|id| **id == asked).or(PLACES.iter().find(|id| called(id).to_lowercase() == asked.to_lowercase())).copied()
}
fn the_event(asked: &str) -> Option<&'static str> {
    EVENTS.iter().find(|id| **id == asked || event(id).title.to_lowercase() == asked.to_lowercase()).copied()
}
impl Library for Shelf {
    fn works(&self) -> Vec<Work> {
        let work = |place: &str, marks| Work { place: place.into(), shelf: "reference".into(), title: place.into(), author: String::new(), covers: String::new(), marks };
        vec![work("isbe", OWNERS), work("easton", FREE), work("schaff", OWNERS), work("isbe-free", STAND_IN)]
    }
    fn references(&self, written: &str) -> Result<Vec<Reference>, String> {
        if !written.starts_with("Acts") { return Err(format!("Can't read '{written}'")); }
        Ok(written.split(';').map(|one| Reference { book: "Acts".into(), from: (14, 0), to: (14, 0), written: one.trim().into() }).collect())
    }
    fn family_of(&self, who: &str) -> Option<Family> {
        match who.to_lowercase().as_str() {
            "abraham_58" => Some(person("abraham_58", &["isaac_616", "sarah_1"])),
            "isaac_616" | "isaac" => Some(person("isaac_616", &["abraham_58", "jacob_683"])),
            "jacob_683" => Some(person("jacob_683", &["isaac_616"])),
            "lot_1" | "lot" => Some(person("lot_1", &["isaac_999"])),
            "isaac_999" => Some(person("isaac_999", &["lot_1"])),
            _ => None,
        }
    }
    fn places_named(&self, names: &[String]) -> (Vec<Place>, Vec<String>) {
        (names.iter().filter_map(|n| the_place(n)).map(place).collect(), names.iter().filter(|n| the_place(n).is_none()).cloned().collect())
    }
    fn places_in(&self, _reference: &Reference) -> Vec<PlaceHere> {
        vec![PlaceHere { place: place("iconium"), here: vec![(14, 1)] }]
    }
    fn place_detail(&self, id: &str) -> Option<PlaceDetail> {
        let entry = |work: &str, marks| DictionaryEntry { place: format!("{work}.{id}"), work: work.into(), by: work.into(), title: if work == "easton" || work == "isbe-free" { called(id) } else { SECRET.into() }, meaning: None, marks };
        // The last is from a work kept to the owner, though the entry itself came unmarked.
        PLACES.contains(&id).then(|| PlaceDetail { place: place(id), verses: vec!["Acts 14:6".into()], entries: vec![entry("isbe", OWNERS), entry("easton", FREE), entry("isbe-free", STAND_IN), entry("schaff", FREE)] })
    }
    fn events_named(&self, names: &[String]) -> (Vec<TimelineEvent>, Vec<String>) {
        (names.iter().filter_map(|n| the_event(n)).map(event).collect(), names.iter().filter(|n| the_event(n).is_none()).cloned().collect())
    }
    fn events_in(&self, _reference: &Reference, _kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
        vec![event("first-journey")]
    }
    fn event_full(&self, asked: &str) -> Option<EventFull> {
        let id = the_event(asked)?;
        let places: &[&str] = match id { "kingdom-divided" => &["shechem"], "exodus-from-egypt" => &["egypt"], _ => &[] };
        let source = |work: &str, marks| EventSource { place: format!("{work}.9"), citation: if work == "easton" { "Easton, Kingdom".into() } else { SECRET.into() }, work: work.into(), marks };
        let sources = (id == "kingdom-divided").then(|| vec![source("schaff", OWNERS), source("easton", FREE), source("isbe", FREE)]);
        Some(EventFull { event: event(id), note: None, verses: vec![], verse_count: 0, passage: String::new(), people: vec![], places: places.iter().map(|p| place(p)).collect(), sources })
    }
}

const ANSWER: &str = "Paul's road.\n\n```map\ntitle: The journey\nroute: antioch-1 -> lystra\npassage: Acts 14\n```\n\nHis fathers.\n\n```family\nabraham_58\n```\n\nThe kings.\n\n```timeline\ntitle: The kings\nevents: kingdom-divided\nperiods: kings\n```\n\n```text\nplaces: jerusalem\n```\n";

fn see_on(answers: &[&str], wanted: PictureData) -> Result<BrowseAnswer, String> {
    let (_, out) = step(State, In::Requests(LookRequest { id: 3, answers: answers.iter().map(|a| a.to_string()).collect(), wanted }), &Shelf);
    match out.as_slice() { [Out::RequestsReply(LookReply { id: 3, result })] => result.clone(), other => panic!("{other:?}") }
}
fn see(wanted: PictureData) -> Result<BrowseAnswer, String> { see_on(&["No pictures in this one.", ANSWER], wanted) }
fn list(names: &[&str]) -> Vec<String> { names.iter().map(|n| n.to_string()).collect() }
fn places(names: &[&str], passage: &str) -> PictureData { PictureData::Places { names: list(names), passage: passage.into() } }
fn events(names: &[&str], periods: &[&str], passage: &str) -> PictureData { PictureData::Events { names: list(names), periods: list(periods), passage: passage.into() } }
fn family(who: &str) -> PictureData { PictureData::Family(who.into()) }
fn a_place(id: &str) -> PictureData { PictureData::Place(id.into()) }
fn an_event(id: &str) -> PictureData { PictureData::Event(id.into()) }
fn refused() -> Result<BrowseAnswer, String> { Err("Not shown on this page.".to_string()) }
fn names(answer: Result<BrowseAnswer, String>) -> Vec<String> {
    match answer {
        Ok(BrowseAnswer::Map { places, .. }) => places.into_iter().map(|p| p.place.id).collect(),
        Ok(BrowseAnswer::Timeline(found)) => found.events.into_iter().chain(found.periods).map(|e| e.id).collect(),
        Ok(BrowseAnswer::Family(family)) => vec![family.person.id],
        Ok(BrowseAnswer::Place(found)) => vec![found.place.id],
        Ok(BrowseAnswer::Event(found)) => vec![found.event.id],
        other => panic!("{other:?}"),
    }
}

#[test]
fn visitors_see_only_what_the_page_names() {
    assert_eq!(names(see(places(&["antioch-1", "Lystra"], ""))), ["antioch-1", "lystra"]);
    assert_eq!(see(places(&["lystra", "jerusalem"], "")), refused()); // one stranger refuses the lot
    assert_eq!(see(places(&["egypt"], "")), refused());
    assert_eq!(names(see(places(&[], "Acts 14"))), ["iconium"]); // the map's own passage
    assert_eq!(names(see(places(&["iconium"], ""))), ["iconium"]); // which makes its places askable
    assert_eq!(names(see(places(&["lystra"], "Acts 14"))), ["lystra", "iconium"]);
    assert_eq!(see(places(&[], "Acts 16")), refused());
    assert_eq!(see(places(&["lystra"], "Acts 16")), refused());
    assert_eq!(names(see(places(&["shechem"], ""))), ["shechem"]); // the timeline's event happened there

    // One place in full: the same places, and no other.
    assert_eq!(names(see(a_place("lystra"))), ["lystra"]);
    assert_eq!(names(see(a_place("iconium"))), ["iconium"]);
    assert_eq!(names(see(a_place("shechem"))), ["shechem"]);
    assert_eq!(see(a_place("jerusalem")), refused());
    assert_eq!(see(a_place("egypt")), refused());

    assert_eq!(names(see(family("abraham_58"))), ["abraham_58"]);
    assert_eq!(names(see(family("Isaac_616"))), ["isaac_616"]); // one step out
    assert_eq!(see(family("jacob_683")), refused()); // two
    assert_eq!(see(family("lot_1")), refused());

    assert_eq!(names(see(events(&["kingdom-divided"], &[], ""))), ["kingdom-divided"]);
    assert_eq!(names(see(events(&[], &["kings"], ""))), ["kings"]); // a period the timeline names
    assert_eq!(see(events(&["exodus-from-egypt"], &[], "")), refused());
    assert_eq!(see(events(&["kingdom-divided"], &["patriarchs"], "")), refused());
    assert_eq!(see(events(&[], &[], "Acts 14")), refused()); // the map's passage is not a timeline's
    assert_eq!(names(see_on(&["```timeline\nActs 14\n```"], events(&[], &[], "Acts 14"))), ["first-journey"]);
    assert_eq!(names(see_on(&["```timeline\nActs 14\n```"], events(&["first-journey"], &[], ""))), ["first-journey"]);

    // One event in full: the events a timeline names or its passage covers, and no other.
    assert_eq!(names(see(an_event("kingdom-divided"))), ["kingdom-divided"]);
    assert_eq!(names(see(an_event("kings"))), ["kings"]);
    assert_eq!(see(an_event("exodus-from-egypt")), refused());
    assert_eq!(see(an_event("first-journey")), refused());
    assert_eq!(names(see_on(&["```timeline\nActs 14\n```"], an_event("first-journey"))), ["first-journey"]);
    // A map's places are no events, and a tree's people are neither.
    assert_eq!(see(an_event("lystra")), refused());
    assert_eq!(see(a_place("abraham_58")), refused());
}

#[test]
fn a_page_that_draws_nothing_gives_nothing() {
    // No answers at all (an emptied page), answers with no picture, and something written like a
    // picture inside another kind of block: each names nothing, so every request is refused.
    let empty: [&[&str]; 3] = [&[], &["Grace is unmerited favour."], &["```text\nplaces: lystra\nroot: abraham_58\nevents: kingdom-divided\npassage: Acts 14\n```\n"]];
    for answers in empty {
        for wanted in [places(&["lystra"], ""), places(&[], "Acts 14"), a_place("lystra"), family("abraham_58"), events(&["kingdom-divided"], &[], ""), events(&[], &[], "Acts 14"), an_event("kingdom-divided")] {
            assert_eq!(see_on(answers, wanted), refused());
        }
    }
    assert_eq!(see(places(&["jerusalem"], "")), refused());
}

#[test]
fn a_shared_name_lets_no_one_else_in() {
    // Lot's tree shows a little-known Isaac. The library, asked for "Isaac", thinks of Abraham's
    // son: he is not on this page, so he is not given.
    let lots = ["```family\nroot: lot_1\n```"];
    assert_eq!(names(see_on(&lots, family("isaac_999"))), ["isaac_999"]);
    assert_eq!(see_on(&lots, family("isaac")), refused());
    assert_eq!(see_on(&lots, family("isaac_616")), refused());
    // But a tree may itself be written by a common name, and is then asked for by it.
    assert_eq!(names(see_on(&["```family\nLot\n```"], family("lot"))), ["lot_1"]);

    // The map names one Antioch by the library's name for it. "Antioch" alone would be the other.
    assert_eq!(see(places(&["antioch"], "")), refused());
    assert_eq!(see(a_place("antioch-2")), refused());
    // A timeline's event is not askable by its title unless the timeline wrote the title.
    assert_eq!(see(events(&["The kingdom divided"], &[], "")), refused());
    assert_eq!(names(see_on(&["```timeline\nevents: The Kingdom Divided\n```"], events(&["the kingdom divided"], &[], ""))), ["kingdom-divided"]);
    assert_eq!(names(see_on(&["```timeline\nevents: The Kingdom Divided\n```"], an_event("kingdom-divided"))), ["kingdom-divided"]);
}

#[test]
fn nothing_from_a_work_kept_to_the_owner() {
    // The stand-in hands back every dictionary entry and every source, the owner's among them.
    let Ok(BrowseAnswer::Place(found)) = see(a_place("lystra")) else { panic!() };
    assert_eq!(found.entries.iter().map(|e| e.work.as_str()).collect::<Vec<_>>(), ["easton", "isbe-free"]);
    let Ok(BrowseAnswer::Event(found)) = see(an_event("kingdom-divided")) else { panic!() };
    assert_eq!(found.sources.as_ref().unwrap().iter().map(|s| s.place.as_str()).collect::<Vec<_>>(), ["easton.9"]);
    // An event that cites nothing still says so, and is not made to look as if it cited something.
    let Ok(BrowseAnswer::Event(found)) = see(an_event("kings")) else { panic!() };
    assert_eq!(found.sources, None);
    for wanted in [a_place("lystra"), a_place("shechem"), an_event("kingdom-divided")] {
        assert!(!format!("{:?}", see(wanted)).contains(SECRET));
    }
}

#[test]
fn only_facts_no_works() {
    for wanted in [places(&["shechem", "lystra"], "Acts 14"), events(&["kingdom-divided"], &["kings"], ""), family("abraham_58")] {
        let given = see(wanted);
        assert!(given.is_ok());
        let said = format!("{given:?}");
        assert!(!said.contains(SECRET) && !said.contains("easton"));
    }
}

#[test]
fn what_cannot_be_answered_is_refused() {
    assert_eq!(see(places(&[], " ")), Err("Give ids or ref".into()));
    assert_eq!(see(places(&[" ", ""], "")), Err("Give ids or ref".into()));
    assert_eq!(see(events(&[], &[""], "")), Err("Give ids, periods, ref, q, or from and to".into()));
    // A name the page wrote that the library does not know: listed as missing on a map or a
    // timeline, refused for one person, place or event.
    let odd = ["```map\nplaces: lystra, atlantis\n```\n```family\nroot: nobody_0\n```\n```timeline\nevents: the-flood-of-rome\n```\n```map\nGenesis 99\n```"];
    assert!(matches!(see_on(&odd, places(&["lystra", "atlantis"], "")), Ok(BrowseAnswer::Map { missing, .. }) if missing == ["atlantis"]));
    assert!(matches!(see_on(&odd, events(&["the-flood-of-rome"], &[], "")), Ok(BrowseAnswer::Timeline(t)) if t.missing == ["the-flood-of-rome"]));
    assert_eq!(see_on(&odd, a_place("atlantis")), Err("No place 'atlantis'".into()));
    assert_eq!(see_on(&odd, an_event("the-flood-of-rome")), Err("No event 'the-flood-of-rome'".into()));
    assert_eq!(see_on(&odd, family("nobody_0")), refused()); // a tree about nobody names nobody
    assert_eq!(see_on(&odd, places(&[], "Genesis 99")), Err("Can't read 'Genesis 99'".into()));
    // The reason a passage cannot be read is the library's, passed on as it is.
    assert_eq!(see(places(&["lystra"], " Acts 14 ")), Err("Can't read ' Acts 14 '".into()));
    // A place that two passages of the map name is given once, with the verses of both.
    let Ok(BrowseAnswer::Map { places: found, .. }) = see_on(&["```map\nActs 13; Acts 14\n```"], places(&["iconium"], "Acts 13; Acts 14")) else { panic!() };
    assert_eq!(found.iter().map(|p| (p.place.id.as_str(), p.here.len())).collect::<Vec<_>>(), [("iconium", 0)]);
    let Ok(BrowseAnswer::Map { places: found, .. }) = see_on(&["```map\nActs 13; Acts 14\n```"], places(&[], "Acts 13; Acts 14")) else { panic!() };
    assert_eq!(found.iter().map(|p| (p.place.id.as_str(), p.here.len())).collect::<Vec<_>>(), [("iconium", 2)]);
}
