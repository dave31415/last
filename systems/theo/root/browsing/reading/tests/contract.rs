use c_browsing__reading::{not_a_reference, step, In, Out, State};
use shared::*;

const OWNERS: Marks = Marks { owner_only: true, others_only: false, not_for_models: false };
const STAND_IN: Marks = Marks { owner_only: false, others_only: true, not_for_models: false };
const FREE: Marks = Marks { owner_only: false, others_only: false, not_for_models: false };

/// Stands in for the library. It is never told who is asking, and hands back everything: a free
/// work (wcf), the owner's own copy of a work in copyright (bavinck), and the free text that
/// stands in for that copy (bavinck-old).
struct Shelf;
impl Library for Shelf {
    fn shelves(&self) -> Vec<LibraryLine> {
        vec![LibraryLine { place: "confessions".into(), title: "Confessions".into(), detail: String::new(), marks: FREE }, LibraryLine { place: "theology".into(), title: "Theology".into(), detail: String::new(), marks: FREE }]
    }
    fn works(&self) -> Vec<Work> {
        let work = |place: &str, shelf: &str, marks| Work { place: place.into(), shelf: shelf.into(), title: place.to_uppercase(), author: "Author".into(), covers: String::new(), marks };
        vec![work("wcf", "confessions", FREE), work("bavinck", "theology", OWNERS), work("bavinck-old", "theology", STAND_IN)]
    }
    fn outline(&self, work: &str) -> Vec<LibraryLine> {
        vec![LibraryLine { place: format!("{work}.1"), title: "Chapter 1".into(), detail: String::new(), marks: FREE }]
    }
    fn passage(&self, place: &str, part: Option<u32>) -> Option<PassageText> {
        let (work, marks) = match place.split('.').next()? { "wcf" => ("wcf", FREE), "bavinck" => ("bavinck", OWNERS), "bavinck-old" => ("bavinck-old", STAND_IN), "careless" => ("bavinck", FREE), _ => return None };
        place.contains('.').then(|| PassageText { place: place.into(), title: "Of God".into(), citation: place.to_uppercase(), text: format!("the words of {place}"), work: work.into(), marks, parts: 3, part: part.unwrap_or(1) })
    }
    fn glossary_terms(&self) -> Vec<LibraryLine> {
        vec![LibraryLine { place: "aseity".into(), title: "Aseity".into(), detail: "Self-existence (WCF).".into(), marks: FREE }, LibraryLine { place: "organic".into(), title: "Organic".into(), detail: "Bavinck's own word.".into(), marks: OWNERS }]
    }
    fn glossary_entry(&self, term: &str) -> Vec<LibraryLine> {
        let all = self.glossary_terms();
        let mut found: Vec<LibraryLine> = all.into_iter().filter(|l| l.place == term).collect();
        if term == "aseity" { found.push(LibraryLine { place: "bavinck.2.1".into(), title: "Aseity".into(), detail: "Bavinck on aseity.".into(), marks: OWNERS }); }
        found
    }
    fn bible_outline(&self, bible: &str) -> Vec<(String, Vec<u32>)> {
        if bible == "kjv" || bible == "asv" { vec![("Acts".into(), vec![26, 47]), ("Romans".into(), vec![32, 29, 31, 25, 21, 23, 25, 39]), ("1 Corinthians".into(), vec![31])] } else { vec![] }
    }
    fn understand(&self, typed: &str) -> Option<Reference> {
        let t = typed.to_lowercase().replace(' ', "");
        t.starts_with("rom8").then(|| Reference { book: "Romans".into(), from: (8, 28), to: (8, 28), written: "Romans 8:28".into() })
    }
    fn verses(&self, r: &Reference, bible: &str) -> Vec<Verse> {
        // Two verses stand for the chapter. The ASV here lacks the second, as it lacks Acts 8:37.
        let verse = |n: u32, text: &str| Verse { reference: format!("Romans 8:{n}"), chapter: 8, verse: n, text: text.into() };
        match (bible, r.from == (8, 0)) {
            ("kjv", true) => vec![verse(1, "There is therefore now no condemnation"), verse(28, "And we know that all things work together for good")],
            ("asv", true) => vec![verse(1, "There is therefore now no condemnation (ASV)")],
            _ => vec![],
        }
    }
    fn fills_gaps_from(&self, bible: &str) -> Option<String> {
        (bible == "asv").then(|| "kjv".to_string())
    }
    fn written_on(&self, _: &Reference) -> Vec<WrittenOn> {
        let on = |work: &str, kind, marks| WrittenOn { place: format!("{work}.rom8"), work: work.into(), author: "A".into(), citation: format!("{work} on Romans 8"), on: "Romans 8:28".into(), text: "the commentary's words".into(), kind, marks };
        // The last one is marked free by mistake, though its work is the owner's copy.
        vec![on("calvin", WrittenKind::Commentary, FREE), on("moo", WrittenKind::Commentary, OWNERS), on("spurgeon", WrittenKind::Sermon, FREE), on("ryle", WrittenKind::Introduction, FREE), on("bavinck", WrittenKind::Commentary, FREE)]
    }
    fn person(&self, who: &str, _: &str) -> Option<NameRecord> {
        let entry = |work: &str, marks| NameEntry { work: work.into(), text: format!("{work} says"), marks };
        match who {
            "Paul" => Some(NameRecord { name: "Paul".into(), kind: NameKind::Person, title: "Paul the apostle".into(), text: "Named in 200 verses.".into(), entries: vec![entry("Easton", FREE), entry("Anchor", OWNERS), entry("Smith", STAND_IN)], related: vec![] }),
            "Rome" => Some(NameRecord { name: "Rome".into(), kind: NameKind::Place, title: "Rome".into(), text: "A city.".into(), entries: vec![], related: vec![] }),
            _ => None,
        }
    }
    fn map_places(&self, places: &[String], _: Option<&Reference>) -> Vec<MapPlace> {
        // Only Rome is a place here; Paul is a person and Atlantis is nothing.
        places.iter().filter(|p| *p == "Rome").map(|p| MapPlace { name: p.clone(), title: p.clone(), kind: "settlement".into(), at: Some(MapSite { site: "Rome".into(), latitude: 41_890_000, longitude: 12_490_000, confidence: 1000 }), others: vec![], verses: 9 }).collect()
    }
    fn family_tree(&self, who: &str) -> Option<FamilyTree> {
        (who == "Isaac").then(|| FamilyTree { name: "Isaac".into(), title: "Isaac".into(), relatives: vec![Relative { name: "Abraham".into(), title: "Abraham".into(), relation: Relation::Parent, references: vec!["Genesis 21:3".into()], stated: true }] })
    }
    fn timeline(&self, events: &[String], periods: &[String], _: Option<&Reference>, words: &str) -> Vec<TimelineEvent> {
        let known = events.iter().any(|e| e == "exodus") || periods.iter().any(|p| p == "judges") || words == "exodus";
        if known { vec![TimelineEvent { name: "exodus".into(), title: "Exodus from Egypt".into(), kind: HistoryKind::Bible, year: Some(-1491), end_year: None, about: true, proposals: vec![], weight: 3, note: String::new() }] } else { vec![] }
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

fn reply(msg: In) -> Result<BrowseAnswer, String> {
    let (_, out) = step(State::default(), msg, &Shelf);
    assert_eq!(out.len(), 1);
    let (Out::WorksRequestsReply(r) | Out::BibleRequestsReply(r) | Out::NamesRequestsReply(r)) = out.into_iter().next().unwrap();
    assert_eq!(r.id, 7);
    r.result.map(|a| match a { Answer::Browse(b) => b, other => panic!("{other:?}") })
}
fn works(reader: Reader, op: WorksOp) -> Result<BrowseAnswer, String> { reply(In::WorksRequests(WorksRequest { id: 7, now: 0, reader, op })) }
fn bible(reader: Reader, op: BibleOp) -> Result<BrowseAnswer, String> { reply(In::BibleRequests(BibleRequest { id: 7, now: 0, reader, op })) }
fn names(reader: Reader, op: NamesOp) -> Result<BrowseAnswer, String> { reply(In::NamesRequests(NamesRequest { id: 7, now: 0, reader, op })) }
fn places(answer: Result<BrowseAnswer, String>) -> Vec<String> {
    match answer { Ok(BrowseAnswer::Lines(lines)) => lines.into_iter().map(|l| l.place).collect(), other => panic!("{other:?}") }
}
fn text(answer: Result<BrowseAnswer, String>) -> String {
    match answer { Ok(BrowseAnswer::Text(text)) => text, other => panic!("{other:?}") }
}
fn passage(place: &str) -> WorksOp { WorksOp::Passage { place: place.into(), part: None } }

#[test]
fn nothing_from_a_work_the_reader_may_not_see() {
    // The shelves: the owner's copy is not on Ann's.
    assert_eq!(places(works(ann(), WorksOp::Library)), ["confessions", "wcf", "theology", "bavinck-old"]);
    // Its outline and passages are refused in the very words used for something that does not exist.
    let missing = works(ann(), passage("nothing.1")).unwrap_err().replace("nothing.1", "X");
    assert_eq!(works(ann(), passage("bavinck.2.1")).unwrap_err().replace("bavinck.2.1", "X"), missing);
    assert_eq!(works(ann(), WorksOp::Outline { work: "bavinck".into() }), Err("No such passage: bavinck".into()));
    assert_eq!(works(ann(), passage("bavinck")), Err("No such passage: bavinck".into()), "nor its outline by the back door");
    // Even a passage the library marked free by mistake is refused, because its work is not hers to see.
    assert!(works(ann(), passage("careless.1")).is_err());
    // The glossary: no term and no definition from it.
    assert_eq!(places(works(ann(), WorksOp::GlossaryTerms)), ["aseity"]);
    assert_eq!(places(works(ann(), WorksOp::GlossaryEntry { term: "aseity".into() })), ["aseity"]);
    assert_eq!(works(ann(), WorksOp::GlossaryEntry { term: "organic".into() }), Err("No glossary term 'organic'".into()));
    // What is written on a passage: commentary and sermons she may see, and never their text.
    let on = bible(ann(), BibleOp::WrittenOn { reference: "Rom 8:28".into() });
    assert!(!format!("{on:?}").contains("the commentary's words"));
    assert_eq!(places(on), ["calvin.rom8", "spurgeon.rom8"]);
    // A person: what Scripture says, and the entries of works she may see.
    let paul = text(names(ann(), NamesOp::Person { who: "Paul".into(), bible: "kjv".into() }));
    assert!(paul.starts_with("Named in 200 verses.") && paul.contains("Easton says") && !paul.contains("Anchor"), "{paul}");
    // What she may see is all still there.
    assert!(text(works(ann(), passage("wcf.2.1"))).contains("the words of wcf.2.1"));
    assert_eq!(places(works(ann(), WorksOp::Outline { work: "wcf".into() })), ["wcf.1"]);
}

#[test]
fn the_owner_has_the_work_and_others_its_stand_in() {
    assert_eq!(places(works(owner(), WorksOp::Library)), ["confessions", "wcf", "theology", "bavinck"]);
    assert!(text(works(owner(), passage("bavinck.2.1"))).contains("the words of bavinck.2.1"));
    assert!(works(owner(), passage("bavinck-old.2.1")).is_err());
    assert!(text(works(ann(), passage("bavinck-old.2.1"))).contains("the words of bavinck-old.2.1"));
    assert_eq!(places(works(owner(), WorksOp::GlossaryTerms)), ["aseity", "organic"]);
    assert_eq!(places(works(owner(), WorksOp::GlossaryEntry { term: "aseity".into() })), ["aseity", "bavinck.2.1"]);
    assert_eq!(places(bible(owner(), BibleOp::WrittenOn { reference: "Rom 8:28".into() })), ["calvin.rom8", "moo.rom8", "spurgeon.rom8", "bavinck.rom8"]);
    let (hers, anns) = (text(names(owner(), NamesOp::Person { who: "Paul".into(), bible: "kjv".into() })), text(names(ann(), NamesOp::Person { who: "Paul".into(), bible: "kjv".into() })));
    assert!(hers.contains("Anchor says") && !hers.contains("Smith says"), "{hers}");
    assert!(anns.contains("Smith says") && !anns.contains("Anchor says"), "{anns}");
}

#[test]
fn what_is_not_a_reference_is_refused() {
    assert_eq!(bible(ann(), BibleOp::Understand { typed: "  rom   8 28 ".into(), bible: "kjv".into() }), Ok(BrowseAnswer::GoTo("Romans 8:28".into())));
    let typed = "the one about all things working for good";
    assert_eq!(bible(ann(), BibleOp::Understand { typed: typed.into(), bible: "kjv".into() }), Err(not_a_reference(typed)));
    assert!(not_a_reference(typed).contains("passage finder"));
    assert_eq!(bible(ann(), BibleOp::Understand { typed: "   ".into(), bible: "kjv".into() }), Err("Type a reference, such as John 3:16".into()));
    for op in [BibleOp::Chapter { reference: "Hezekiah 3".into(), bible: "kjv".into() }, BibleOp::WrittenOn { reference: "Hezekiah 3".into() }, BibleOp::NamesIn { reference: "Hezekiah 3".into() }] {
        assert_eq!(bible(ann(), op), Err("Not a Bible reference: “Hezekiah 3”".into()));
    }
    assert_eq!(bible(ann(), BibleOp::Chapter { reference: "Rom 8:28".into(), bible: "niv".into() }), Err("Romans 8 isn't in this Bible".into()));
    assert_eq!(bible(ann(), BibleOp::Outline { bible: "niv".into() }), Err("Unknown version: niv".into()));
}

#[test]
fn a_chapter_is_shown_whole_with_its_neighbours() {
    let chapter = |reference: &str, bible_named: &str| match bible(ann(), BibleOp::Chapter { reference: reference.into(), bible: bible_named.into() }) {
        Ok(BrowseAnswer::Chapter(c)) => c,
        other => panic!("not a chapter: {other:?}"),
    };
    // A reference to one verse opens the whole chapter it is in, with that verse marked.
    let c = chapter("Rom 8:28", "kjv");
    assert_eq!((c.reference.as_str(), c.book.as_str(), c.chapter), ("Romans 8:28", "Romans", 8));
    assert_eq!(c.verses.iter().map(|v| (v.number, v.named)).collect::<Vec<_>>(), [(1, false), (28, true)]);
    assert!(c.verses.iter().all(|v| v.from.is_none()));
    // The page turns back within the book and forward into the next one.
    assert_eq!((c.previous.as_deref(), c.next.as_deref()), (Some("Romans 7"), Some("1 Corinthians 1")));
    // A verse this Bible leaves out is shown from the Bible that has it, in its place, and says so.
    let c = chapter("Rom 8:28", "asv");
    assert_eq!(c.verses.iter().map(|v| (v.number, v.from.as_deref())).collect::<Vec<_>>(), [(1, None), (28, Some("kjv"))]);
    assert!(c.verses[1].named && c.verses[0].text.ends_with("(ASV)"));
}

#[test]
fn unknown_names_are_left_out() {
    // A map asked for Rome, a person and a name nobody has: only the place is on it.
    let map = names(ann(), NamesOp::PlacesFor { places: vec!["Rome".into(), " Paul ".into(), "Atlantis".into(), "  ".into()], reference: "not a reference".into() });
    let Ok(BrowseAnswer::Map(on_it)) = map else { panic!("a map is a map: {map:?}") };
    assert_eq!(on_it.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Rome"]);
    assert_eq!(on_it[0].at.as_ref().map(|s| (s.latitude, s.longitude)), Some((41_890_000, 12_490_000)));
    // A family tree is of a person: Rome has none, and nor has a name nobody has.
    let tree = names(ann(), NamesOp::Family { who: " Isaac ".into() });
    let Ok(BrowseAnswer::Family(tree)) = tree else { panic!("a family is a family: {tree:?}") };
    assert_eq!(tree.relatives.iter().map(|r| (r.name.as_str(), r.relation)).collect::<Vec<_>>(), [("Abraham", Relation::Parent)]);
    assert_eq!(names(ann(), NamesOp::Family { who: "Rome".into() }), Err("No person 'Rome'".into()));
    // A timeline of an event that is known and one that is not has the one on it.
    let asked = |events: &[&str]| names(ann(), NamesOp::EventsFor { events: events.iter().map(|e| e.to_string()).collect(), periods: vec![], reference: String::new(), words: String::new() });
    let Ok(BrowseAnswer::Timeline(events)) = asked(&["exodus", "ragnarok", " "]) else { panic!("a timeline is a timeline") };
    assert_eq!(events.iter().map(|e| (e.title.as_str(), e.year)).collect::<Vec<_>>(), [("Exodus from Egypt", Some(-1491))]);
    assert_eq!(asked(&[" "]), Err("Give ids, periods, ref or q".into()));
    assert_eq!(names(ann(), NamesOp::Person { who: "Rome".into(), bible: "kjv".into() }), Err("No person 'Rome'".into()), "a place is not a person");
    assert_eq!(names(ann(), NamesOp::Person { who: "Nobody".into(), bible: "kjv".into() }), Err("No person 'Nobody'".into()));
    assert_eq!(names(ann(), NamesOp::Person { who: "Paul".into(), bible: "niv".into() }), Err("Unknown Bible: niv".into()));
    assert_eq!(names(ann(), NamesOp::PlacesFor { places: vec![], reference: " ".into() }), Err("Give ids or ref".into()));
    assert_eq!(names(ann(), NamesOp::Search { words: " ".into() }), Err("Give q".into()));
}
