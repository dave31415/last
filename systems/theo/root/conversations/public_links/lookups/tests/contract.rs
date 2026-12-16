use c_conversations__public_links__lookups::{step, In, Out, State};
use shared::*;

const SECRET: &str = "OWNER-ONLY-WORDS";

/// Stands in for the library: a few places, one family, two events. What works say of an event
/// is the owner's own, to show that none of it is passed on.
struct Shelf;
fn place(name: &str) -> Place {
    Place { id: name.into(), name: name.into(), kind: "settlement".into(), at: None, precision_m: None, others: vec![], verses: 3 }
}
fn who(name: &str) -> BiblePerson {
    BiblePerson { id: name.into(), name: name.into(), title: name.into(), aka: String::new(), gender: String::new(), verses: 9 }
}
fn person(name: &str, relatives: &[&str]) -> Family {
    let children = relatives.iter().map(|r| Relative { person: who(r), ancestors: 0, descendants: 0, references: vec![], stated: true, note: None, with: None, half: None, via: vec![] }).collect();
    Family { person: who(name), ancestors: 0, descendants: 0, parents: vec![], spouses: vec![], children, siblings: vec![], names: vec![] }
}
fn event(name: &str) -> TimelineEvent {
    TimelineEvent { id: name.into(), title: name.into(), kind: HistoryKind::Bible, period_of: None, year: Some(-931), end_year: None, about: true, lo: None, hi: None, proposals: vec![], weight: 2, seq: 0 }
}
impl Library for Shelf {
    fn understand(&self, typed: &str) -> Option<Reference> {
        typed.starts_with("Acts").then(|| Reference { book: "Acts".into(), from: (14, 0), to: (14, 0), written: typed.into() })
    }
    fn family_of(&self, who: &str) -> Option<Family> {
        match who.to_lowercase().as_str() {
            "abraham_58" => Some(person("abraham_58", &["isaac_616", "sarah_1"])),
            "isaac_616" => Some(person("isaac_616", &["abraham_58", "jacob_683"])),
            "jacob_683" => Some(person("jacob_683", &["isaac_616"])),
            _ => None,
        }
    }
    fn places_named(&self, names: &[String]) -> (Vec<Place>, Vec<String>) {
        let known = |p: &&String| ["antioch-1", "lystra", "jerusalem", "egypt", "shechem"].contains(&p.to_lowercase().as_str());
        (names.iter().filter(known).map(|p| place(&p.to_lowercase())).collect(), names.iter().filter(|p| !known(p)).cloned().collect())
    }
    fn places_in(&self, _reference: &Reference) -> Vec<PlaceHere> {
        vec![PlaceHere { place: place("iconium"), here: vec![(14, 1)] }]
    }
    fn events_named(&self, names: &[String]) -> (Vec<TimelineEvent>, Vec<String>) {
        let known = |e: &&String| ["kingdom-divided", "exodus-from-egypt", "kings"].contains(&e.to_lowercase().as_str());
        (names.iter().filter(known).map(|e| event(&e.to_lowercase())).collect(), names.iter().filter(|e| !known(e)).cloned().collect())
    }
    fn events_in(&self, _reference: &Reference, _kind: Option<HistoryKind>) -> Vec<TimelineEvent> {
        vec![event("first-journey")]
    }
    fn event(&self, name: &str) -> Option<NameRecord> {
        let places: &[&str] = match name { "kingdom-divided" => &["shechem"], "exodus-from-egypt" => &["egypt"], _ => return None };
        Some(NameRecord { name: name.into(), kind: NameKind::Event, title: name.into(), text: SECRET.into(), entries: vec![NameEntry { work: "wcf".into(), text: SECRET.into(), marks: Marks { owner_only: true, others_only: false, not_for_models: false } }], related: places.iter().map(|p| p.to_string()).collect() })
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
fn refused() -> Result<BrowseAnswer, String> { Err("Not shown on this page.".to_string()) }
fn names(answer: Result<BrowseAnswer, String>) -> Vec<String> {
    match answer {
        Ok(BrowseAnswer::Map { places, .. }) => places.into_iter().map(|p| p.place.id).collect(),
        Ok(BrowseAnswer::Timeline(found)) => found.events.into_iter().chain(found.periods).map(|e| e.id).collect(),
        Ok(BrowseAnswer::Family(family)) => vec![family.person.id],
        other => panic!("{other:?}"),
    }
}

#[test]
fn visitors_see_only_what_the_page_names() {
    assert_eq!(names(see(places(&["antioch-1", "Lystra"], ""))), ["antioch-1", "lystra"]);
    assert_eq!(see(places(&["lystra", "jerusalem"], "")), refused()); // one stranger refuses the lot
    assert_eq!(see(places(&["egypt"], "")), refused());
    assert_eq!(names(see(places(&[], "Acts 14"))), ["iconium"]); // the map's own passage
    assert_eq!(names(see(places(&["iconium"], ""))), Vec::<String>::new()); // which makes its places askable (this stand-in has no more to give)
    assert_eq!(names(see(places(&["lystra"], " Acts 14 "))), ["lystra", "iconium"]);
    assert_eq!(see(places(&[], "Acts 16")), refused());
    assert_eq!(see(places(&["lystra"], "Acts 16")), refused());
    assert_eq!(names(see(places(&["shechem"], ""))), ["shechem"]); // the timeline's event happened there
    assert_eq!(names(see(places(&[], ""))), Vec::<String>::new()); // asking for nothing gives nothing

    assert_eq!(names(see(PictureData::Family("abraham_58".into()))), ["abraham_58"]);
    assert_eq!(names(see(PictureData::Family(" Isaac_616 ".into()))), ["isaac_616"]); // one step out
    assert_eq!(see(PictureData::Family("jacob_683".into())), refused()); // two

    assert_eq!(names(see(events(&["kingdom-divided"], &[], ""))), ["kingdom-divided"]);
    assert_eq!(names(see(events(&[], &["kings"], ""))), ["kings"]); // a period the timeline names
    assert_eq!(see(events(&["exodus-from-egypt"], &[], "")), refused());
    assert_eq!(see(events(&["kingdom-divided"], &["patriarchs"], "")), refused());
    assert_eq!(see(events(&[], &[], "Acts 14")), refused()); // the map's passage is not a timeline's
    assert_eq!(names(see_on(&["```timeline\nActs 14\n```"], events(&[], &[], "Acts 14"))), ["first-journey"]);
    assert_eq!(names(see_on(&["```timeline\nActs 14\n```"], events(&["first-journey"], &[], ""))), Vec::<String>::new());

    // A page that names nothing answers nothing. Something written like a picture inside another
    // kind of block names nothing either.
    assert_eq!(see_on(&["Grace is unmerited favour."], places(&["lystra"], "")), refused());
    assert_eq!(see_on(&["Grace."], PictureData::Family("abraham_58".into())), refused());
    assert_eq!(see(places(&["jerusalem"], "")), refused());
}

#[test]
fn only_facts_no_works() {
    // The stand-in's events carry what a work kept to the owner says of them. None of it is given.
    for wanted in [places(&["shechem", "lystra"], "Acts 14"), events(&["kingdom-divided"], &["kings"], ""), PictureData::Family("abraham_58".into())] {
        let given = see(wanted);
        assert!(given.is_ok());
        assert!(!format!("{given:?}").contains(SECRET));
    }
}
