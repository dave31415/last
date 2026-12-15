// The library adapter against the real index, and Theo as a whole with the real library behind
// it. These need the data folder (see tool/library_data.py), which is not in git. Where it is
// absent each test says so and passes, so that a fresh clone still builds and tests cleanly.
//
// The data folder is `data/` at the top of the project, or wherever THEO_DATA points.

use std::path::PathBuf;

use shared::{HistoryKind, Relation, NameKind, NamesOp, NamesRequest, Answer, BibleOp, BibleRequest, BrowseAnswer, Library, LibrarySearchOp, LibrarySearchRequest, Reader, SearchWithin, WorksOp, WorksRequest, WrittenKind};
use system::{RootIn, RootOut, System};
use theo_library::IndexLibrary;

fn library() -> Option<IndexLibrary> {
    let data = std::env::var("THEO_DATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../data"));
    if !data.join("theology.db").exists() {
        eprintln!("SKIPPED: no library at {} (run tool/library_data.py)", data.display());
        return None;
    }
    Some(IndexLibrary::open(&data).expect("the library opens"))
}

const READER: Reader = Reader { id: 7, owner: false };
const OWNER: Reader = Reader { id: 1, owner: true };

fn browse(out: Vec<RootOut>) -> Result<BrowseAnswer, String> {
    for o in out {
        if let RootOut::WorksRequestsReply(r) | RootOut::NamesRequestsReply(r) | RootOut::BibleRequestsReply(r) | RootOut::LibrarySearchRequestsReply(r) = o {
            return r.result.map(|a| match a {
                Answer::Browse(b) => b,
                other => panic!("not a browsing answer: {other:?}"),
            });
        }
    }
    panic!("no reply");
}

// ------------------------------------------------------------------ the adapter on its own

#[test]
fn the_shelves_hold_every_work_of_the_index() {
    let Some(lib) = library() else { return };
    let works = lib.works();
    assert!(works.len() > 100, "{} works", works.len());
    let shelves: Vec<String> = lib.shelves().into_iter().map(|s| s.place).collect();
    for w in &works {
        assert!(shelves.contains(&w.shelf), "{} is on no listed shelf ({})", w.place, w.shelf);
    }
    let covers = |place: &str| works.iter().find(|w| w.place == place).map(|w| w.covers.clone()).unwrap_or_default();
    assert_eq!(covers("jfb"), "the whole Bible");
    assert_eq!(covers("henry_v1"), "Genesis to Deuteronomy");
    assert_eq!(covers("calvin_romans"), "Romans");
    // Works kept to the owner come with their stand-ins.
    for w in works.iter().filter(|w| w.marks.others_only) {
        assert!(!w.marks.owner_only, "{} cannot be both", w.place);
    }
    assert_eq!(works.iter().filter(|w| w.marks.owner_only).count(), works.iter().filter(|w| w.marks.others_only).count());
}

#[test]
fn citations_follow_each_works_style() {
    let Some(lib) = library() else { return };
    assert_eq!(lib.citation("calvin_acts1.ch1.x1.v1").as_deref().map(|c| c.starts_with("Calvin on Acts 1:1")), Some(true));
    let all: Vec<String> = ["wsc1647", "hodge", "calvin_inst"].iter().flat_map(|w| lib.outline(w)).map(|l| l.place).collect();
    assert!(!all.is_empty());
    for place in all.iter().take(40) {
        let cited = lib.citation(place).expect("every division can be cited");
        assert!(!cited.is_empty() && !cited.contains("  "), "{place}: {cited:?}");
        assert!(lib.source_line(place).is_some(), "{place} has a Sources line");
    }
    assert_eq!(lib.citation("no.such.place"), None);
}

#[test]
fn a_reference_is_understood_and_its_verses_read() {
    let Some(lib) = library() else { return };
    let r = lib.understand("jn 3 16").expect("understood");
    assert_eq!(r.written, "John 3:16");
    let verses = lib.verses(&r, "KJV");
    assert_eq!(verses.len(), 1);
    assert_eq!(verses[0].reference, "John 3:16");
    assert!(verses[0].text.starts_with("For God so loved the world"), "{}", verses[0].text);
    assert_eq!(lib.understand("John 99"), None, "John has no chapter 99");
    assert_eq!(lib.understand("the doctrine of grace"), None);
    let outline = lib.bible_outline("kjv");
    assert_eq!(outline.len(), 66);
    assert_eq!(outline[0], ("Genesis".to_string(), outline[0].1.clone()));
    assert_eq!(outline[0].1.len(), 50);
    assert_eq!(outline[0].1[0], 31);
}

#[test]
fn what_is_written_on_a_passage_is_the_most_specific_in_each_work() {
    let Some(lib) = library() else { return };
    let r = lib.understand("Romans 8:28").unwrap();
    let on = lib.written_on(&r);
    assert!(on.len() >= 5, "{} found", on.len());
    assert!(on.iter().any(|w| w.kind == WrittenKind::Commentary));
    // No work is listed both for a section and for the larger section that holds it.
    for a in &on {
        for b in &on {
            assert!(!b.place.starts_with(&format!("{}.", a.place)), "{} and {} are both listed", a.place, b.place);
        }
    }
    let calvin = on.iter().find(|w| w.author == "Calvin").expect("Calvin wrote on Romans 8:28");
    assert!(calvin.citation.starts_with("Calvin on Romans 8:28"), "{}", calvin.citation);
    assert!(!calvin.text.is_empty() && !calvin.text.contains("<!-- p."));
}

#[test]
fn a_book_has_introductions_dictionary_entries_and_sections() {
    let Some(lib) = library() else { return };
    let found = lib.introductions_to("Romans");
    for kind in [WrittenKind::Introduction, WrittenKind::Dictionary, WrittenKind::Section] {
        assert!(found.iter().any(|w| w.kind == kind), "no {kind:?} for Romans");
    }
    let first = found.iter().find(|w| w.kind == WrittenKind::Section).unwrap();
    assert!(first.on.starts_with("Romans 1:1"), "{}", first.on);
}

#[test]
fn a_search_finds_the_words_and_says_where_they_are() {
    let Some(lib) = library() else { return };
    let (exact, hits) = lib.search("effectual calling", &SearchWithin::Everywhere, &[], 2, 10);
    assert!(exact);
    assert!(!hits.is_empty());
    let mut works: Vec<&str> = hits.iter().map(|h| h.work.as_str()).collect();
    works.sort();
    assert!(works.windows(3).all(|w| w[0] != w[2]), "no more than two from one work");
    works.dedup();
    assert!(works.len() <= 10);
    for h in &hits {
        // A passage found by its heading alone has nothing marked in its excerpt.
        for (start, len) in &h.marks {
            let word: String = h.excerpt.chars().skip(*start as usize).take(*len as usize).collect();
            assert!(word.to_lowercase().starts_with("effectua") || word.to_lowercase().starts_with("call"), "{word:?} marked in {:?}", h.excerpt);
        }
        let passage = lib.passage(&h.place, Some(h.part)).expect("a hit can be opened");
        assert_eq!(passage.part, h.part);
    }
    let left_out = vec![hits[0].work.clone()];
    let (_, again) = lib.search("effectual calling", &SearchWithin::Everywhere, &left_out, 2, 10);
    assert!(again.iter().all(|h| h.work != left_out[0]));
    let (_, one) = lib.search("effectual calling", &SearchWithin::Work("hodge".into()), &[], 5, 10);
    assert!(!one.is_empty() && one.iter().all(|h| h.work == "hodge"));
}

#[test]
fn the_glossary_gives_each_definition_in_its_authors_words() {
    let Some(lib) = library() else { return };
    assert!(lib.glossary_terms().len() > 50);
    let defs = lib.glossary_entry("self-existence");
    assert!(!defs.is_empty(), "found by another form of the term");
    assert_eq!(defs, lib.glossary_entry("Aseity"));
    assert!(defs[0].detail.len() > 20 && !defs[0].title.is_empty());
}

#[test]
fn people_places_and_events_are_found_with_what_ties_them_together() {
    let Some(lib) = library() else { return };
    let abraham = lib.person("Abraham", "kjv").expect("Abraham is named");
    assert_eq!(abraham.kind, NameKind::Person);
    assert!(abraham.text.contains("Abram"), "{}", abraham.text);
    assert!(abraham.text.contains("- Genesis 11:26"), "his first verse is quoted: {}", abraham.text);
    let family = lib.family(&abraham.name).unwrap();
    let kin: Vec<String> = family.related.iter().filter_map(|id| lib.family(id)).map(|r| r.title).collect();
    for name in ["Terah", "Sarah", "Isaac", "Ishmael"] {
        assert!(kin.iter().any(|k| k.starts_with(name)), "{name} is not among {kin:?}");
    }
    assert!(!abraham.entries.is_empty(), "the Bible dictionaries have an entry on him");

    let philippi = lib.place("philippi", "kjv").expect("Philippi is named");
    assert!(philippi.text.contains("(41.") && philippi.text.contains("- Acts 16:12"), "{}", philippi.text);

    let acts16 = lib.understand("Acts 16").unwrap();
    let named = lib.names_in(&acts16);
    assert!(named.iter().any(|n| n.kind == NameKind::Person && n.title.starts_with("Lydia")));
    assert!(lib.places_for(&[], Some(&acts16)).iter().any(|p| p.name == "philippi"));
    assert!(lib.find_names("philip").iter().any(|n| n.name == "philippi"));

    let exodus = lib.event("exodus-from-egypt").expect("the Exodus is an event");
    assert!(exodus.text.contains("BC"), "{}", exodus.text);
    let timeline = lib.events_for(&[], &[], Some(&lib.understand("Exodus 12").unwrap()), "");
    assert!(!timeline.is_empty());
    let nicaea = lib.events_for(&[], &[], None, "nicaea");
    assert!(nicaea.iter().any(|e| e.text.contains("AD 325")), "{:?}", nicaea.iter().map(|e| &e.text).collect::<Vec<_>>());
    assert_eq!(lib.person("Zzyzx", "kjv"), None);
}

// ------------------------------------------------------------------ Theo with the real library

#[test]
fn a_map_a_family_tree_and_a_timeline_through_theo() {
    let Some(lib) = library() else { return };
    let mut theo = System::new(Box::new(lib));
    let mut ask = |op: NamesOp| browse(theo.deliver(RootIn::NamesRequests(NamesRequest { id: 1, now: 100, reader: READER, op })));

    // The places of Paul's second journey as far as Philippi, from the passage alone.
    let Ok(BrowseAnswer::Map(places)) = ask(NamesOp::PlacesFor { places: vec![], reference: "Acts 16:6-12".into() }) else { panic!("a map") };
    let philippi = places.iter().find(|p| p.name == "philippi").expect("Philippi is on the map");
    let at = philippi.at.as_ref().expect("where Philippi was is known");
    assert!((41_000_000..41_100_000).contains(&at.latitude) && (24_200_000..24_400_000).contains(&at.longitude), "{at:?}");
    assert!(at.confidence >= 900 && philippi.kind == "settlement", "{philippi:?}");
    let first = |name: &str| places.iter().position(|p| p.title == name).unwrap_or_else(|| panic!("{name} is not on the map"));
    assert!(first("Phrygia") < first("Troas") && first("Troas") < first("Philippi"), "in the order the passage names them");

    let Ok(BrowseAnswer::Family(isaac)) = ask(NamesOp::Family { who: "Isaac".into() }) else { panic!("a family tree") };
    let those = |relation: Relation| isaac.relatives.iter().filter(|r| r.relation == relation).map(|r| r.title.as_str()).collect::<Vec<_>>();
    assert_eq!(those(Relation::Parent), ["Abraham", "Sarah"]);
    assert_eq!(those(Relation::Spouse), ["Rebekah"]);
    assert_eq!(those(Relation::Child), ["Esau (Edom)", "Jacob (Israel)"]);
    assert!(those(Relation::HalfSibling).contains(&"Ishmael (Son of Hagar)") && those(Relation::Sibling).is_empty(), "{:?}", isaac.relatives);
    // Most ties come with the references they rest on (not all: the index has none for some).
    let abraham = isaac.relatives.iter().find(|r| r.title == "Abraham").unwrap();
    assert!(abraham.references.iter().any(|r| r.starts_with("Genesis 21")), "{:?}", abraham.references);

    let Ok(BrowseAnswer::Timeline(events)) = ask(NamesOp::EventsFor { events: vec!["exodus-from-egypt".into(), "creation-of-all-things".into(), "council-of-nicaea".into()], periods: vec![], reference: String::new(), words: String::new() }) else { panic!("a timeline") };
    assert_eq!(events.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["creation-of-all-things", "exodus-from-egypt", "council-of-nicaea"], "in the order of history, not as asked");
    assert_eq!(events[0].proposals.len(), 2, "the date of creation is disputed: {:?}", events[0].proposals);
    assert_eq!((events[2].kind, events[2].year), (HistoryKind::Church, Some(325)));
    let Ok(BrowseAnswer::Timeline(patriarchs)) = ask(NamesOp::EventsFor { events: vec![], periods: vec!["patriarchs".into()], reference: String::new(), words: String::new() }) else { panic!("a timeline") };
    assert!(patriarchs.len() > 5 && patriarchs.iter().all(|e| e.kind == HistoryKind::Bible && (-1921..=-1635).contains(&e.year.unwrap())), "{} events", patriarchs.len());
}

#[test]
fn a_person_through_theo_is_shown_with_what_the_dictionaries_say() {
    let Some(lib) = library() else { return };
    let mut theo = System::new(Box::new(lib));
    let reply = browse(theo.deliver(RootIn::NamesRequests(NamesRequest { id: 1, now: 100, reader: READER, op: NamesOp::Person { who: "Barnabas".into(), bible: "KJV".into() } })));
    let BrowseAnswer::Text(text) = reply.unwrap() else { panic!("a person is text") };
    assert!(text.contains("Named in") && text.contains("### "), "{text}");
    let unknown = browse(theo.deliver(RootIn::NamesRequests(NamesRequest { id: 2, now: 101, reader: READER, op: NamesOp::Person { who: "Zzyzx".into(), bible: "KJV".into() } })));
    assert_eq!(unknown, Err("No person 'Zzyzx'".to_string()));
}

/// The step agreed with David: a browser's request goes into Theo at its outer border, and a
/// real passage comes out.
#[test]
fn a_browser_request_goes_in_and_a_real_passage_comes_out() {
    let Some(lib) = library() else { return };
    let mut theo = System::new(Box::new(lib));

    // The reader looks along the shelves, opens a work, then a passage of it.
    let shelves = browse(theo.deliver(RootIn::WorksRequests(WorksRequest { id: 1, now: 100, reader: READER, op: WorksOp::Library })));
    let BrowseAnswer::Lines(lines) = shelves.unwrap() else { panic!("the library is a list") };
    assert!(lines.iter().any(|l| l.title == "Institutes of the Christian Religion"), "Calvin's Institutes is on the shelves");

    let outline = browse(theo.deliver(RootIn::WorksRequests(WorksRequest { id: 2, now: 101, reader: READER, op: WorksOp::Outline { work: "wsc1647".into() } })));
    let BrowseAnswer::Lines(questions) = outline.unwrap() else { panic!("an outline is a list") };
    let first = questions.iter().find(|q| q.title.contains("chief end")).expect("the first question of the Shorter Catechism");

    let passage = browse(theo.deliver(RootIn::WorksRequests(WorksRequest { id: 3, now: 102, reader: READER, op: WorksOp::Passage { place: first.place.clone(), part: None } })));
    let BrowseAnswer::Text(text) = passage.unwrap() else { panic!("a passage is text") };
    assert!(text.contains("glorify God, and to enjoy him for ever"), "{text}");
    assert!(text.contains("WSC Q. 1"), "cited in the catechism's own style: {text}");
}

#[test]
fn a_work_kept_to_the_owner_is_withheld_by_theo_not_by_the_library() {
    let Some(lib) = library() else { return };
    let kept: Vec<_> = lib.works().into_iter().filter(|w| w.marks.owner_only).collect();
    let stand_ins: Vec<_> = lib.works().into_iter().filter(|w| w.marks.others_only).collect();
    if kept.is_empty() {
        eprintln!("SKIPPED: this library keeps no work to its owner");
        return;
    }
    // The library itself hands the kept work to whoever asks: it is never told who that is.
    let inside = lib.outline(&kept[0].place).into_iter().next().expect("the kept work has divisions").place;
    assert!(lib.passage(&inside, None).is_some());

    let mut theo = System::new(Box::new(lib));
    let mut ask = |reader: Reader, op: WorksOp| browse(theo.deliver(RootIn::WorksRequests(WorksRequest { id: 9, now: 200, reader, op })));
    assert!(ask(OWNER, WorksOp::Passage { place: inside.clone(), part: None }).is_ok());
    assert_eq!(ask(READER, WorksOp::Passage { place: inside.clone(), part: None }), Err(format!("No such passage: {inside}")));
    let on_shelves = |reader: Reader, ask: &mut dyn FnMut(Reader, WorksOp) -> Result<BrowseAnswer, String>| match ask(reader, WorksOp::Library).unwrap() {
        BrowseAnswer::Lines(lines) => lines.into_iter().map(|l| l.place).collect::<Vec<_>>(),
        _ => panic!("the library is a list"),
    };
    let (theirs, owners) = (on_shelves(READER, &mut ask), on_shelves(OWNER, &mut ask));
    assert!(!theirs.contains(&kept[0].place) && owners.contains(&kept[0].place));
    assert!(theirs.contains(&stand_ins[0].place) && !owners.contains(&stand_ins[0].place));
}

#[test]
fn a_chapter_and_a_search_through_theo() {
    let Some(lib) = library() else { return };
    let mut theo = System::new(Box::new(lib));
    let chapter = browse(theo.deliver(RootIn::BibleRequests(BibleRequest { id: 1, now: 100, reader: READER, op: BibleOp::Chapter { reference: "Ps 23:4".into(), bible: "KJV".into() } })));
    let BrowseAnswer::Chapter(psalm) = chapter.unwrap() else { panic!("a chapter comes as a chapter") };
    assert_eq!(psalm.verses.len(), 6);
    assert!(psalm.verses[0].text.contains("is my shepherd"), "{}", psalm.verses[0].text);
    assert_eq!(psalm.verses.iter().filter(|v| v.named).map(|v| v.number).collect::<Vec<_>>(), [4]);
    assert_eq!((psalm.previous.as_deref(), psalm.next.as_deref()), (Some("Psalm 22"), Some("Psalm 24")));

    // Genesis 1 has nothing before it; Malachi 4 is followed by Matthew 1.
    let mut open = |reference: &str, bible: &str| match browse(theo.deliver(RootIn::BibleRequests(BibleRequest { id: 3, now: 100, reader: READER, op: BibleOp::Chapter { reference: reference.into(), bible: bible.into() } }))) {
        Ok(BrowseAnswer::Chapter(c)) => c,
        other => panic!("not a chapter: {other:?}"),
    };
    assert_eq!(open("Gen 1", "KJV").previous, None);
    assert_eq!(open("Malachi 4", "KJV").next.as_deref(), Some("Matthew 1"));
    assert_eq!(open("Rev 22", "KJV").next, None);
    // The ASV leaves out Acts 8:37; it is shown from the KJV, in its place, and says so.
    let acts8 = open("Acts 8:37", "ASV");
    let v37 = acts8.verses.iter().find(|v| v.number == 37).expect("verse 37 is shown");
    assert_eq!((v37.from.as_deref(), v37.named), (Some("KJV"), true));
    assert!(acts8.verses.windows(2).all(|w| w[0].number < w[1].number), "in order");
    assert!(open("Acts 8", "KJV").verses.iter().all(|v| v.from.is_none() && !v.named));

    let search = |words: &str| RootIn::LibrarySearchRequests(LibrarySearchRequest { id: 2, now: 101, reader: READER, op: LibrarySearchOp::Search { words: words.into(), within: SearchWithin::Everywhere, per_work: 3, most_works: 20 } });
    let BrowseAnswer::Hits { hits, .. } = browse(theo.deliver(search("covenant of works"))).unwrap() else { panic!("a search gives hits") };
    assert!(!hits.is_empty());
    assert_eq!(browse(theo.deliver(search("rom 8 28"))), Ok(BrowseAnswer::GoTo("Romans 8:28".into())), "a reference typed into search is a place to go");
}
