use c_browsing__names::{step, In, Out, State};
use shared::*;

const OWNERS: Marks = Marks { owner_only: true, others_only: false, not_for_models: false };
const STAND_IN: Marks = Marks { owner_only: false, others_only: true, not_for_models: false };
const FREE: Marks = Marks { owner_only: false, others_only: false, not_for_models: false };

fn person(id: &str, verses: u32) -> BiblePerson {
    BiblePerson { id: id.into(), name: id.into(), title: id.into(), aka: String::new(), gender: "Male".into(), verses }
}
fn place(id: &str) -> Place {
    Place { id: id.into(), name: id.into(), kind: "settlement".into(), at: Some(Site { site: id.into(), longitude: 12_490_000, latitude: 41_890_000, score: 1000 }), precision_m: None, others: vec![], verses: 9 }
}
fn entry(work: &str, meaning: Option<&str>, marks: Marks) -> DictionaryEntry {
    DictionaryEntry { place: format!("{work}.paul"), work: work.into(), by: work.to_uppercase(), title: "Paul".into(), meaning: meaning.map(String::from), marks }
}
/// Every dictionary there is, whoever may see it: a free one, the owner's own copy of one in
/// copyright, the free one that stands in for it, a book of what names mean that is the
/// owner's, and one the library marked free by mistake though its work is the owner's.
fn entries() -> Vec<DictionaryEntry> {
    vec![entry("easton", None, FREE), entry("anchor", None, OWNERS), entry("smith", None, STAND_IN), entry("meanings", Some("small"), OWNERS), entry("careless", None, FREE)]
}
fn verses() -> VerseList {
    VerseList { count: 1, span: "Acts 9".into(), listed: true, groups: vec![BookVerses { book: "Acts".into(), runs: vec!["9:1".into()], count: 1 }], shown: vec![QuotedVerse { reference: "Acts 9:1".into(), book: "Acts".into(), text: "And Saul".into() }] }
}
fn event(id: &str, kind: HistoryKind, year: Option<i32>, end_year: Option<i32>) -> TimelineEvent {
    TimelineEvent { id: id.into(), title: id.into(), kind, period_of: (kind == HistoryKind::Period).then_some(if id == "fathers" { HistoryKind::Church } else { HistoryKind::Bible }), year, end_year, about: false, lo: year, hi: end_year.or(year), proposals: vec![], weight: 2, seq: 1 }
}
/// The events and periods the stand-in knows.
fn history() -> Vec<TimelineEvent> {
    use HistoryKind::*;
    vec![event("exodus", Bible, Some(-1491), None), event("conquest", Bible, Some(-1451), Some(-1444)), event("undated", Bible, None, None), event("nicaea", Church, Some(325), None),
         event("wilderness", Period, Some(-1491), Some(-1451)), event("judges", Period, Some(-1400), Some(-1095)), event("fathers", Period, Some(100), Some(451))]
}

/// Stands in for the library. It is never told who is asking, and hands back everything.
struct Shelf;
impl Library for Shelf {
    fn works(&self) -> Vec<Work> {
        let work = |place: &str, marks| Work { place: place.into(), shelf: "reference".into(), title: place.to_uppercase(), author: "Author".into(), covers: String::new(), marks };
        vec![work("easton", FREE), work("anchor", OWNERS), work("smith", STAND_IN), work("meanings", OWNERS), work("careless", OWNERS), work("schaff", FREE), work("kelly", OWNERS)]
    }
    fn bible_outline(&self, bible: &str) -> Vec<(String, Vec<u32>)> {
        if bible == "kjv" { vec![("Acts".into(), vec![26, 47])] } else { vec![] }
    }
    fn understand(&self, typed: &str) -> Option<Reference> {
        typed.to_lowercase().starts_with("acts 28").then(|| Reference { book: "Acts".into(), from: (28, 0), to: (28, 0), written: "Acts 28".into() })
    }
    fn people_like(&self, words: &str, most: u32) -> Vec<BiblePerson> {
        (0..20).map(|n| person(&format!("{words}_{n}"), 100 - n)).take(most as usize).collect()
    }
    fn places_like(&self, words: &str, most: u32) -> Vec<Place> {
        (0..20).map(|n| place(&format!("{words}-{n}"))).take(most as usize).collect()
    }
    fn family_of(&self, who: &str) -> Option<Family> {
        (who == "isaac").then(|| Family { person: person("isaac", 120), ancestors: 21, descendants: 700, parents: vec![], spouses: vec![], children: vec![], siblings: vec![], names: vec![] })
    }
    fn person_page(&self, who: &str, _: &str) -> Option<PersonPage> {
        (who == "paul").then(|| PersonPage { person: person("paul", 200), other_names: vec!["Saul".into()], divine: false, namesakes: 0, entries: entries(), family: false, places: vec![PlaceWith { place: place("rome"), together: 4 }], verse_list: verses(), events: vec![] })
    }
    fn people_in(&self, _: &Reference) -> Vec<PersonHere> {
        vec![PersonHere { person: person("paul", 200), here: vec![(28, 16)] }]
    }
    fn places_named(&self, names: &[String]) -> (Vec<Place>, Vec<String>) {
        // Rome, Malta and Puteoli are places here; Paul is a person and Atlantis is nothing.
        let (found, missing): (Vec<&String>, Vec<&String>) = names.iter().partition(|n| ["rome", "malta", "puteoli"].contains(&n.as_str()));
        // It does not trouble to give each once: that is the part's promise.
        (found.into_iter().map(|n| place(n)).collect(), missing.into_iter().cloned().collect())
    }
    fn places_in(&self, _: &Reference) -> Vec<PlaceHere> {
        vec![PlaceHere { place: place("malta"), here: vec![(28, 1)] }, PlaceHere { place: place("syracuse"), here: vec![(28, 12)] }, PlaceHere { place: place("rome"), here: vec![(28, 14), (28, 16)] }]
    }
    fn place_detail(&self, id: &str) -> Option<PlaceDetail> {
        (id == "rome").then(|| PlaceDetail { place: place("rome"), verses: vec!["Acts 28:14".into()], entries: entries() })
    }
    fn place_page(&self, which: &str, _: &str) -> Option<PlacePage> {
        (which == "rome").then(|| PlacePage { place: place("rome"), entries: entries(), people: vec![PersonWith { id: "paul".into(), title: "Paul".into(), verses: 200, together: 4 }], verse_list: verses(), events: vec![] })
    }
    fn events_named(&self, names: &[String]) -> (Vec<TimelineEvent>, Vec<String>) {
        let found = |n: &String| history().into_iter().find(|e| e.id == *n);
        (names.iter().filter_map(found).collect(), names.iter().filter(|n| found(n).is_none()).cloned().collect())
    }
    fn events_in(&self, _: &Reference, _: Option<HistoryKind>) -> Vec<TimelineEvent> {
        history().into_iter().filter(|e| e.id == "exodus").collect()
    }
    fn events_between(&self, from: i32, to: i32, kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
        let wanted = |e: &TimelineEvent| if let Some(kind) = kind { e.kind == kind } else { e.kind != HistoryKind::Period };
        history().into_iter().filter(|e| wanted(e) && e.year.is_some_and(|y| y <= to && e.end_year.unwrap_or(y) >= from)).collect()
    }
    fn events_matching(&self, words: &str, _: Option<HistoryKind>) -> Vec<TimelineEvent> {
        if words == "many" { (0..60).map(|n| event(&format!("e{n}"), HistoryKind::Church, Some(1500 + n), None)).collect() } else { history().into_iter().filter(|e| e.id.contains(words)).collect() }
    }
    fn event_full(&self, which: &str) -> Option<EventFull> {
        let source = |work: &str, marks| EventSource { place: format!("{work}.3"), citation: work.to_uppercase(), work: work.into(), marks };
        let full = |e: TimelineEvent, sources| EventFull { event: e, note: None, verses: vec![], verse_count: 0, passage: String::new(), people: vec![], places: vec![], sources };
        match which {
            "nicaea" => Some(full(event("nicaea", HistoryKind::Church, Some(325), None), Some(vec![source("schaff", FREE), source("kelly", OWNERS), source("careless", FREE)]))),
            "exodus" => Some(full(event("exodus", HistoryKind::Bible, Some(-1491), None), None)),
            _ => None,
        }
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

fn ask(reader: Reader, op: NamesOp) -> Result<BrowseAnswer, String> {
    let (_, out) = step(State::default(), In::Requests(NamesRequest { id: 7, now: 0, reader, op }), &Shelf);
    assert_eq!(out.len(), 1);
    let Out::RequestsReply(r) = out.into_iter().next().unwrap();
    assert_eq!(r.id, 7);
    r.result.map(|a| match a { Answer::Browse(b) => b, other => panic!("{other:?}") })
}
fn from(entries: &[DictionaryEntry]) -> Vec<&str> { entries.iter().map(|e| e.work.as_str()).collect() }
fn ids(events: &[TimelineEvent]) -> Vec<&str> { events.iter().map(|e| e.id.as_str()).collect() }
fn strings(names: &[&str]) -> Vec<String> { names.iter().map(|n| n.to_string()).collect() }
fn timeline(events: &[&str], periods: &[&str], reference: &str, words: &str, kind: &str, between: Option<(i32, i32)>) -> Result<Timeline, String> {
    match ask(ann(), NamesOp::EventsFor { events: strings(events), periods: strings(periods), reference: reference.into(), words: words.into(), kind: kind.into(), between }) {
        Ok(BrowseAnswer::Timeline(t)) => Ok(t),
        Ok(other) => panic!("{other:?}"),
        Err(why) => Err(why),
    }
}

#[test]
fn nothing_from_a_work_the_reader_may_not_see() {
    let page = |reader| match ask(reader, NamesOp::PersonPage { who: "paul".into(), bible: "kjv".into() }) { Ok(BrowseAnswer::PersonPage(p)) => p, other => panic!("{other:?}") };
    // Ann: the free dictionary and the stand-in. Not the owner's copy, not the owner's book of
    // meanings, and not an entry marked free by mistake whose work is not on her shelves.
    assert_eq!(from(&page(ann()).entries), ["easton", "smith"]);
    assert!(page(ann()).entries.iter().all(|e| e.meaning.is_none()));
    // The owner: her own copy and her meanings, and not the stand-in.
    assert_eq!(from(&page(owner()).entries), ["easton", "anchor", "meanings", "careless"]);
    // What comes from Scripture's own facts is there for both.
    assert_eq!((page(ann()).places, page(ann()).verse_list), (page(owner()).places, page(owner()).verse_list));
    // The same for a place, on its page and in brief.
    let place_page = |reader| match ask(reader, NamesOp::PlacePage { place: "rome".into(), bible: "kjv".into() }) { Ok(BrowseAnswer::PlacePage(p)) => p, other => panic!("{other:?}") };
    let detail = |reader| match ask(reader, NamesOp::Place { place: "rome".into() }) { Ok(BrowseAnswer::Place(p)) => p, other => panic!("{other:?}") };
    assert_eq!((from(&place_page(ann()).entries), from(&detail(ann()).entries)), (vec!["easton", "smith"], vec!["easton", "smith"]));
    assert_eq!(from(&detail(owner()).entries), ["easton", "anchor", "meanings", "careless"]);
    // An event of church history: only the sources she may open.
    let sources = |reader, which: &str| match ask(reader, NamesOp::Event { event: which.into() }) { Ok(BrowseAnswer::Event(e)) => e.sources.map(|s| s.into_iter().map(|s| s.work).collect::<Vec<_>>()), other => panic!("{other:?}") };
    assert_eq!(sources(ann(), "nicaea"), Some(vec!["schaff".to_string()]));
    assert_eq!(sources(owner(), "nicaea"), Some(strings(&["schaff", "kelly", "careless"])));
    // An event that cites nothing says so, which is not the same as citing nothing she may see.
    assert_eq!(sources(ann(), "exodus"), None);
}

#[test]
fn unknown_names_are_refused_or_listed_as_missing() {
    assert_eq!(ask(ann(), NamesOp::Family { who: "rome".into() }), Err("No person 'rome'".into()), "a place is not a person");
    assert!(matches!(ask(ann(), NamesOp::Family { who: " isaac ".into() }), Ok(BrowseAnswer::Family(f)) if f.person.id == "isaac" && f.ancestors == 21));
    assert_eq!(ask(ann(), NamesOp::PersonPage { who: "nobody".into(), bible: "kjv".into() }), Err("No person 'nobody'".into()));
    assert_eq!(ask(ann(), NamesOp::Place { place: "atlantis".into() }), Err("No place 'atlantis'".into()));
    assert_eq!(ask(ann(), NamesOp::PlacePage { place: "paul".into(), bible: "kjv".into() }), Err("No place 'paul'".into()));
    assert_eq!(ask(ann(), NamesOp::Event { event: "ragnarok".into() }), Err("No event 'ragnarok'".into()));
    // A map and a timeline go on without the names that are nothing, and say which those were.
    let Ok(BrowseAnswer::Map { places, missing }) = ask(ann(), NamesOp::PlacesFor { places: strings(&["rome", " paul ", "atlantis", "  "]), reference: String::new() }) else { panic!("a map") };
    assert_eq!((places.iter().map(|p| p.place.id.as_str()).collect::<Vec<_>>(), missing), (vec!["rome"], strings(&["paul", "atlantis"])));
    let t = timeline(&["exodus", "ragnarok", " "], &["judges", "ice-age"], "", "", "", None).unwrap();
    assert_eq!((ids(&t.events), ids(&t.periods), t.missing), (vec!["exodus"], vec!["judges"], strings(&["ragnarok", "ice-age"])));
}

#[test]
fn a_map_has_the_places_named_then_the_passages() {
    let Ok(BrowseAnswer::Map { places, missing }) = ask(ann(), NamesOp::PlacesFor { places: strings(&["puteoli", "rome", "puteoli"]), reference: "Acts 28".into() }) else { panic!("a map") };
    // Rome was asked for by name, so it keeps that place and is not there twice; nor is Puteoli,
    // though it was asked for twice and this library hands it back twice.
    assert_eq!(places.iter().map(|p| p.place.id.as_str()).collect::<Vec<_>>(), ["puteoli", "rome", "malta", "syracuse"]);
    assert!(missing.is_empty());
    // A place found through the passage says in which of its verses it is named.
    assert_eq!(places.iter().find(|p| p.place.id == "malta").unwrap().here, [(28, 1)]);
    // The passage alone.
    let Ok(BrowseAnswer::Map { places, .. }) = ask(ann(), NamesOp::PlacesFor { places: vec![], reference: "Acts 28".into() }) else { panic!("a map") };
    assert_eq!(places.iter().map(|p| p.place.id.as_str()).collect::<Vec<_>>(), ["malta", "syracuse", "rome"]);
    // The names in a passage: its people and its places.
    let Ok(BrowseAnswer::NamesIn(names)) = ask(ann(), NamesOp::InPassage { reference: "Acts 28".into() }) else { panic!("names") };
    assert_eq!((names.people.len(), names.places.len(), names.places[2].here.len()), (1, 3, 2));
}

#[test]
fn a_timeline_has_each_event_once_and_its_periods() {
    // Found three ways (by name, by passage, by years): once, where it first came.
    let t = timeline(&["conquest", "exodus"], &[], "Acts 28", "exodus", "", Some((-1400, -1500))).unwrap();
    assert_eq!(ids(&t.events), ["conquest", "exodus"]);
    // No period was asked for, so: those the dated events begin in. The wilderness years hold
    // both; the judges begin after them.
    assert_eq!(ids(&t.periods), ["wilderness"]);
    assert_eq!(t.credits, [EVENTS_CREDIT]);
    // A period asked for is shown, and then no others are added; asked for twice, it is there once.
    let t = timeline(&["exodus", "judges"], &["judges"], "", "", "", None).unwrap();
    assert_eq!((ids(&t.events), ids(&t.periods)), (vec!["exodus"], vec!["judges"]));
    // An event with no date has no period to begin in.
    let t = timeline(&["undated"], &[], "", "", "", None).unwrap();
    assert_eq!((ids(&t.events), t.periods.len()), (vec!["undated"], 0));
    // Church history says so; both kinds together name both; a period counts for its history.
    assert_eq!(timeline(&["nicaea"], &[], "", "", "", None).unwrap().credits, [CHURCH_CREDIT]);
    assert_eq!(timeline(&["nicaea", "exodus"], &[], "", "", "", None).unwrap().credits, [EVENTS_CREDIT, CHURCH_CREDIT]);
    assert_eq!(timeline(&["exodus"], &["fathers"], "", "", "", None).unwrap().credits, [EVENTS_CREDIT, CHURCH_CREDIT]);
    assert_eq!(timeline(&[], &["fathers"], "", "", "", None).unwrap().credits, [CHURCH_CREDIT]);
    // A search gives no more than 40.
    assert_eq!(timeline(&[], &[], "", "many", "", None).unwrap().events.len(), 40);
}

#[test]
fn what_cannot_be_answered_is_refused() {
    assert_eq!(ask(ann(), NamesOp::Search { words: " ".into() }), Err("Give q".into()));
    assert_eq!(ask(ann(), NamesOp::People { words: String::new() }), Err("Give q".into()));
    assert_eq!(ask(ann(), NamesOp::PlacesFor { places: strings(&[" "]), reference: " ".into() }), Err("Give ids or ref".into()));
    assert_eq!(timeline(&[" "], &[], " ", " ", "", None), Err("Give ids, periods, ref, q, or from and to".into()));
    assert_eq!(timeline(&["exodus"], &[], "", "", "legend", None), Err("Unknown kind: legend".into()));
    assert!(timeline(&[], &[], "", "", "church", Some((300, 400))).is_ok());
    assert_eq!(ask(ann(), NamesOp::PersonPage { who: "paul".into(), bible: "niv".into() }), Err("Unknown Bible: niv".into()));
    assert_eq!(ask(ann(), NamesOp::PlacePage { place: "rome".into(), bible: "niv".into() }), Err("Unknown Bible: niv".into()));
    for op in [NamesOp::InPassage { reference: "Hezekiah 3".into() }, NamesOp::PlacesFor { places: strings(&["rome"]), reference: "Hezekiah 3".into() }, NamesOp::EventsFor { events: vec![], periods: vec![], reference: "Hezekiah 3".into(), words: String::new(), kind: String::new(), between: None }] {
        assert_eq!(ask(ann(), op), Err("Not a Bible reference: “Hezekiah 3”".into()));
    }
    assert_eq!(ask(ann(), NamesOp::InPassage { reference: " ".into() }), Err("Not a Bible reference: “”".into()));
}

#[test]
fn a_search_gives_a_few() {
    let Ok(BrowseAnswer::Found { people, places }) = ask(ann(), NamesOp::Search { words: " john ".into() }) else { panic!("found") };
    assert_eq!((people.len(), places.len(), people[0].id.as_str()), (8, 6, "john_0"));
    let Ok(BrowseAnswer::Found { people, places }) = ask(ann(), NamesOp::People { words: "john".into() }) else { panic!("found") };
    assert_eq!((people.len(), places.len()), (12, 0));
}
