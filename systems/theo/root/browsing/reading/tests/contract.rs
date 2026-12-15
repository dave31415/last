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
    fn cited_by(&self, _: &Reference, proofs: bool, prose: bool, per_work: u32) -> Vec<CitedWork> {
        // Each work cites the passage in 3 places; the library shows as many as it is asked for.
        let work = |work: &str, shelf: &str, proof: bool, marks| CitedWork {
            work: work.into(), author: "A".into(), title: work.to_uppercase(), year: Some(1647), shelf: shelf.into(), marks, more: 3u32.saturating_sub(per_work),
            places: (1..=3u32.min(per_work)).map(|n| CitedPlace { place: format!("{work}.{n}"), proof, marker: proof.then(|| "a".to_string()), citation: format!("{work} {n}"), span: "Romans 8:28".into(), words: "all things work together".into(), times: 1, cites: n }).collect(),
        };
        let all = vec![work("wcf", "standards", true, FREE), work("directory", "standards/church_order", true, FREE), work("bavinck", "theology", false, OWNERS), work("bavinck-old", "theology", false, STAND_IN), work("careless", "theology", false, OWNERS)];
        all.into_iter().filter(|w| if w.places[0].proof { proofs } else { prose }).collect()
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

fn reply(msg: In) -> Result<BrowseAnswer, String> {
    let (_, out) = step(State::default(), msg, &Shelf);
    assert_eq!(out.len(), 1);
    let (Out::WorksRequestsReply(r) | Out::BibleRequestsReply(r)) = out.into_iter().next().unwrap();
    assert_eq!(r.id, 7);
    r.result.map(|a| match a { Answer::Browse(b) => b, other => panic!("{other:?}") })
}
fn works(reader: Reader, op: WorksOp) -> Result<BrowseAnswer, String> { reply(In::WorksRequests(WorksRequest { id: 7, now: 0, reader, op })) }
fn bible(reader: Reader, op: BibleOp) -> Result<BrowseAnswer, String> { reply(In::BibleRequests(BibleRequest { id: 7, now: 0, reader, op })) }
fn cited(reader: Reader, kind: &str, shelves: &[&str], per_work: u32) -> Result<Vec<CitedWork>, String> {
    match bible(reader, BibleOp::CitedBy { reference: "Rom 8:28".into(), kind: kind.into(), shelves: shelves.iter().map(|s| s.to_string()).collect(), per_work }) {
        Ok(BrowseAnswer::Cited(works)) => Ok(works),
        Ok(other) => panic!("{other:?}"),
        Err(why) => Err(why),
    }
}
fn named(works: &[CitedWork]) -> Vec<&str> { works.iter().map(|w| w.work.as_str()).collect() }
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
    // The works that cite a passage: not the owner's copy, nor a work the library marked hers
    // that is not on Ann's shelves at all.
    assert_eq!(named(&cited(ann(), "all", &[], 3).unwrap()), ["wcf", "directory", "bavinck-old"]);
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
    assert_eq!(named(&cited(owner(), "text", &[], 3).unwrap()), ["bavinck", "careless"]);
    assert_eq!(named(&cited(ann(), "text", &[], 3).unwrap()), ["bavinck-old"]);
}

#[test]
fn what_is_not_a_reference_is_refused() {
    assert_eq!(bible(ann(), BibleOp::Understand { typed: "  rom   8 28 ".into(), bible: "kjv".into() }), Ok(BrowseAnswer::GoTo("Romans 8:28".into())));
    let typed = "the one about all things working for good";
    assert_eq!(bible(ann(), BibleOp::Understand { typed: typed.into(), bible: "kjv".into() }), Err(not_a_reference(typed)));
    assert!(not_a_reference(typed).contains("passage finder"));
    assert_eq!(bible(ann(), BibleOp::Understand { typed: "   ".into(), bible: "kjv".into() }), Err("Type a reference, such as John 3:16".into()));
    for op in [BibleOp::Chapter { reference: "Hezekiah 3".into(), bible: "kjv".into() }, BibleOp::WrittenOn { reference: "Hezekiah 3".into() }, BibleOp::CitedBy { reference: "Hezekiah 3".into(), kind: "all".into(), shelves: vec![], per_work: 3 }] {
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
fn what_cites_a_passage_is_listed_by_work() {
    // In the library's order, each work with a few places and a count of the rest.
    let all = cited(owner(), "all", &[], 2).unwrap();
    assert_eq!(named(&all), ["wcf", "directory", "bavinck", "careless"]);
    assert_eq!((all[0].places.len(), all[0].more, all[0].places[0].citation.as_str()), (2, 1, "wcf 1"));
    // Proof texts only, or references in prose only.
    assert_eq!(named(&cited(owner(), "proof", &[], 3).unwrap()), ["wcf", "directory"]);
    assert_eq!(named(&cited(owner(), "text", &[], 3).unwrap()), ["bavinck", "careless"]);
    assert_eq!(cited(owner(), "footnotes", &[], 3), Err("kind is proof, text or all".into()));
    // Some shelves only: a shelf takes the shelves under it, and not one that only begins alike.
    assert_eq!(named(&cited(owner(), "all", &["standards"], 3).unwrap()), ["wcf", "directory"]);
    assert_eq!(named(&cited(owner(), "all", &["standards/church_order", "theology"], 3).unwrap()), ["directory", "bavinck", "careless"]);
    assert_eq!(named(&cited(owner(), "all", &["stand"], 3).unwrap()), [] as [&str; 0]);
    // Never fewer than one place of a work, nor more than fifty.
    assert_eq!(cited(owner(), "all", &[], 0).unwrap()[0].places.len(), 1);
    assert_eq!(cited(owner(), "all", &[], 9999).unwrap()[0].more, 0);
}
