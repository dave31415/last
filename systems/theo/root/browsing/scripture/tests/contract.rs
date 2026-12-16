use c_browsing__scripture::{not_a_reference, step, In, Out, State};
use shared::*;

const OWNERS: Marks = Marks { owner_only: true, others_only: false, not_for_models: false };
const STAND_IN: Marks = Marks { owner_only: false, others_only: true, not_for_models: false };
const FREE: Marks = Marks { owner_only: false, others_only: false, not_for_models: false };

/// Stands in for the library. It is never told who is asking, and hands back everything: free
/// works, the owner's own copies of works in copyright (bavinck, moo, wcf-modern), and the free
/// texts that stand in for them (bavinck-old, wcf-1647).
struct Everything;

fn romans(from: (u32, u32), to: (u32, u32), written: &str) -> Reference {
    Reference { book: "Romans".into(), from, to, written: written.into() }
}

impl Library for Everything {
    fn works(&self) -> Vec<Work> {
        let work = |place: &str, marks| Work { place: place.into(), shelf: "theology".into(), title: place.to_uppercase(), author: "Author".into(), covers: String::new(), marks };
        vec![work("wcf", FREE), work("calvin", FREE), work("spurgeon", FREE), work("bavinck", OWNERS), work("bavinck-old", STAND_IN), work("moo", OWNERS), work("wcf-modern", OWNERS), work("wcf-1647", STAND_IN)]
    }
    fn bibles(&self) -> Vec<BibleListed> {
        ["kjv", "asv"].iter().map(|id| BibleListed { id: id.to_string(), label: id.to_uppercase(), note: None }).collect()
    }
    fn book_spellings(&self) -> (Vec<String>, Vec<String>) {
        (vec!["rom".into(), "romans".into()], vec!["Romans".into()])
    }
    fn book_number(&self, book: &str) -> Option<u32> {
        match book { "Malachi" => Some(39), "Acts" => Some(44), "Romans" => Some(45), "1 Corinthians" => Some(46), _ => None }
    }
    fn bible_outline(&self, bible: &str) -> Vec<(String, Vec<u32>)> {
        if bible == "kjv" || bible == "asv" { vec![("Malachi".into(), vec![14]), ("Acts".into(), vec![26, 47]), ("Romans".into(), vec![32, 29, 31, 25, 21, 23, 25, 39]), ("1 Corinthians".into(), vec![31])] } else { vec![] }
    }
    fn understand(&self, typed: &str) -> Option<Reference> {
        typed.to_lowercase().replace(' ', "").starts_with("rom8").then(|| romans((8, 28), (8, 28), "Romans 8:28"))
    }
    /// What was written, read strictly: every passage it names.
    fn references(&self, written: &str) -> Result<Vec<Reference>, String> {
        match written {
            "Rom 8:28" => Ok(vec![romans((8, 28), (8, 28), "Romans 8:28")]),
            "Rom 8:1; 8:28" => Ok(vec![romans((8, 1), (8, 1), "Romans 8:1"), romans((8, 28), (8, 28), "Romans 8:28")]),
            "Rom 8" => Ok(vec![romans((8, 0), (8, 0), "Romans 8")]),
            "Rom 1" => Ok(vec![romans((1, 0), (1, 0), "Romans 1")]),
            "Rom 99" => Ok(vec![romans((99, 0), (99, 0), "Romans 99")]),
            other => Err(format!("Unknown book: {}", quoted(other.split(' ').next().unwrap()))),
        }
    }
    /// What was typed, read forgivingly: a misspelt book is guessed at.
    fn typed_reference(&self, typed: &str) -> Option<(String, bool)> {
        match typed { "rom 8 28" => Some(("Romans 8:28".into(), false)), "romens 8:28" => Some(("Romans 8:28".into(), true)), _ => None }
    }
    fn verses(&self, r: &Reference, bible: &str) -> Vec<Verse> {
        let verse = |n: u32, text: &str| Verse { reference: format!("Romans 8:{n}"), chapter: 8, verse: n, text: text.into() };
        if r.from == (3, 1) {
            // A long proof text: forty verses.
            return (1..=40).map(|n| Verse { reference: format!("Romans 3:{n}"), chapter: 3, verse: n, text: format!("verse {n}") }).collect();
        }
        // Two verses stand for chapters 1 and 8. The ASV here lacks the second, as it lacks Acts 8:37.
        let wanted = |n: u32| r.from.1 == 0 || (r.from.1..=r.to.1).contains(&n);
        let all = match (bible, r.from.0) {
            ("kjv", 1 | 8) => vec![verse(1, "There is therefore now no condemnation"), verse(28, "And we know that all things work together for good")],
            ("asv", 1 | 8) => vec![verse(1, "There is therefore now no condemnation (ASV)")],
            _ => vec![],
        };
        all.into_iter().filter(|v| wanted(v.verse)).collect()
    }
    fn fills_gaps_from(&self, bible: &str) -> Option<String> {
        (bible == "asv").then(|| "kjv".to_string())
    }
    fn listed_on(&self, _: &[Reference]) -> Vec<OnPassage> {
        let on = |work: &str, sermon: bool, marks| OnPassage { place: format!("{work}.rom8"), work: work.into(), sermon, author: "A".into(), title: work.to_uppercase(), span: "Romans 8:28".into(), citation: format!("{work} on Romans 8"), words: 900, marks };
        // The last one is marked free by mistake, though its work is the owner's copy.
        vec![on("calvin", false, FREE), on("moo", false, OWNERS), on("spurgeon", true, FREE), on("bavinck", false, FREE)]
    }
    fn standards_citing(&self, _: &[Reference]) -> Vec<StandardCiting> {
        let section = |work: &str, marks| StandardCiting { place: format!("{work}.3.1"), work: work.into(), group: "Westminster Standards".into(), citation: format!("{work} 3.1"), marker: Some("a".into()), clause: None, span: "Romans 8:28".into(), marks };
        vec![section("wcf-modern", OWNERS), section("wcf-1647", STAND_IN), section("wcf", FREE)]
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
    fn proofs_under(&self, place: &str) -> Option<(String, Vec<ProofFound>)> {
        let work = place.split('.').next()?;
        if !["wcf", "wcf-modern", "wcf-1647"].contains(&work) {
            return None;
        }
        let note = |marker: &str, texts: Vec<Reference>| ProofFound { place: format!("{work}.3.1"), marker: Some(marker.into()), clause: Some("the clause".into()), texts };
        Some((work.into(), vec![note("a", vec![romans((8, 1), (8, 28), "Romans 8:1-28")]), note("b", vec![romans((3, 1), (3, 40), "Romans 3:1-40")])]))
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

fn ask(reader: Reader, op: BibleOp) -> Result<BrowseAnswer, String> {
    let (_, out) = step(State::default(), In::Requests(BibleRequest { id: 7, now: 0, reader, op }), &Everything);
    assert_eq!(out.len(), 1);
    let Out::RequestsReply(r) = out.into_iter().next().unwrap();
    assert_eq!(r.id, 7);
    r.result.map(|a| match a { Answer::Browse(b) => b, other => panic!("{other:?}") })
}
fn cited(reader: Reader, kind: &str, shelves: &[&str], per_work: u32) -> Result<Vec<CitedWork>, String> {
    match ask(reader, BibleOp::CitedBy { reference: "Rom 8:28".into(), kind: kind.into(), shelves: shelves.iter().map(|s| s.to_string()).collect(), per_work }) {
        Ok(BrowseAnswer::Cited(works)) => Ok(works),
        Ok(other) => panic!("{other:?}"),
        Err(why) => Err(why),
    }
}
fn named(works: &[CitedWork]) -> Vec<&str> { works.iter().map(|w| w.work.as_str()).collect() }
fn written_on(reader: Reader) -> Vec<String> {
    match ask(reader, BibleOp::WrittenOn { reference: "Rom 8:28".into() }) { Ok(BrowseAnswer::WrittenOn(on)) => on.into_iter().map(|o| o.place).collect(), other => panic!("{other:?}") }
}
fn standards(reader: Reader) -> Vec<String> {
    match ask(reader, BibleOp::Standards { reference: "Rom 8:28".into() }) { Ok(BrowseAnswer::Standards(found)) => found.into_iter().map(|s| s.work).collect(), other => panic!("{other:?}") }
}
fn proofs(reader: Reader, place: &str, bible: &str) -> Result<Vec<ProofNote>, String> {
    match ask(reader, BibleOp::Proofs { place: place.into(), bible: bible.into() }) { Ok(BrowseAnswer::Proofs(notes)) => Ok(notes), Ok(other) => panic!("{other:?}"), Err(why) => Err(why) }
}

#[test]
fn nothing_from_a_work_the_reader_may_not_see() {
    // What is written on a passage: not the owner's commentary, nor a passage of the owner's
    // copy that the library marked free by mistake.
    assert_eq!(written_on(ann()), ["calvin.rom8", "spurgeon.rom8"]);
    assert_eq!(written_on(owner()), ["calvin.rom8", "moo.rom8", "spurgeon.rom8", "bavinck.rom8"]);
    // The works that cite a passage: not the owner's copy, nor a work the library marked hers
    // that is not on Ann's shelves at all.
    assert_eq!(named(&cited(ann(), "all", &[], 3).unwrap()), ["wcf", "directory", "bavinck-old"]);
    assert_eq!(named(&cited(owner(), "text", &[], 3).unwrap()), ["bavinck", "careless"]);
    assert_eq!(named(&cited(ann(), "text", &[], 3).unwrap()), ["bavinck-old"]);
    // The confessions that give it as a proof: the owner's edition for the owner, its stand-in for everyone else.
    assert_eq!(standards(ann()), ["wcf-1647", "wcf"]);
    assert_eq!(standards(owner()), ["wcf-modern", "wcf"]);
    // Proof texts of a work she may not see are refused in the words used for what does not exist.
    let missing = proofs(ann(), "nothing.3.1", "kjv").unwrap_err().replace("nothing.3.1", "X");
    assert_eq!(missing, "No such node: X");
    assert_eq!(proofs(ann(), "wcf-modern.3.1", "kjv").unwrap_err().replace("wcf-modern.3.1", "X"), missing);
    assert!(proofs(owner(), "wcf-modern.3.1", "kjv").is_ok() && proofs(owner(), "wcf-1647.3.1", "kjv").is_err());
    assert!(proofs(ann(), "wcf-1647.3.1", "kjv").is_ok());
}

#[test]
fn what_is_not_a_reference_is_refused() {
    assert_eq!(ask(ann(), BibleOp::Understand { typed: "  rom   8 28 ".into(), bible: "kjv".into() }), Ok(BrowseAnswer::Understood { reference: "Romans 8:28".into(), guessed: false }));
    assert_eq!(ask(ann(), BibleOp::Understand { typed: "romens 8:28".into(), bible: "kjv".into() }), Ok(BrowseAnswer::Understood { reference: "Romans 8:28".into(), guessed: true }));
    let typed = "the one about all things working for good";
    assert_eq!(ask(ann(), BibleOp::Understand { typed: typed.into(), bible: "kjv".into() }), Err(not_a_reference(typed)));
    assert!(not_a_reference(typed).contains("passage finder"));
    assert_eq!(ask(ann(), BibleOp::Understand { typed: "   ".into(), bible: "kjv".into() }), Err("Type a reference, such as John 3:16".into()));
    for op in [BibleOp::Chapter { reference: "Hezekiah 3".into(), bible: "kjv".into() }, BibleOp::WrittenOn { reference: "Hezekiah 3".into() }, BibleOp::Standards { reference: "Hezekiah 3".into() }] {
        assert_eq!(ask(ann(), op), Err("Unknown book: 'Hezekiah'".into()));
    }
    assert_eq!(ask(ann(), BibleOp::CitedBy { reference: "Hezekiah 3".into(), kind: "all".into(), shelves: vec![], per_work: 3 }), Err("Not a Bible reference: “Hezekiah 3”".into()));
    // A Bible the library does not have, and a chapter a Bible does not have.
    assert_eq!(ask(ann(), BibleOp::Chapter { reference: "Rom 8:28".into(), bible: "niv".into() }), Err("Unknown version: niv".into()));
    assert_eq!(ask(ann(), BibleOp::Outline { bible: "niv".into() }), Err("Unknown version: niv".into()));
    assert_eq!(proofs(ann(), "wcf.3.1", "niv"), Err("Unknown version: niv".into()));
    assert_eq!(ask(ann(), BibleOp::Chapter { reference: "Rom 99".into(), bible: "kjv".into() }), Err("Romans 99 isn't in this Bible".into()));
    // The names a book goes by, and the books of a Bible in order with their testament.
    assert_eq!(ask(ann(), BibleOp::BookNames), Ok(BrowseAnswer::BookNames { aliases: vec!["rom".into(), "romans".into()], full: vec!["Romans".into()] }));
    let Ok(BrowseAnswer::BibleOutline(books)) = ask(ann(), BibleOp::Outline { bible: "kjv".into() }) else { panic!() };
    assert_eq!(books.iter().map(|b| (b.name.as_str(), b.number, b.old_testament, b.verses.len())).collect::<Vec<_>>(), [("Malachi", 39, true, 1), ("Acts", 44, false, 2), ("Romans", 45, false, 8), ("1 Corinthians", 46, false, 1)]);
}

#[test]
fn a_chapter_is_shown_whole_with_its_neighbours() {
    let chapter = |reference: &str, bible_named: &str| match ask(ann(), BibleOp::Chapter { reference: reference.into(), bible: bible_named.into() }) {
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
    // And back into the book before, at its last chapter.
    assert_eq!(chapter("Rom 1", "kjv").previous.as_deref(), Some("Acts 2"));
    // The verses of every passage named are marked, and several passages are left as written; a whole chapter marks none.
    let c = chapter("Rom 8:1; 8:28", "kjv");
    assert_eq!((c.reference.as_str(), c.verses.iter().map(|v| v.named).collect::<Vec<_>>()), ("Rom 8:1; 8:28", vec![true, true]));
    assert!(chapter("Rom 8", "kjv").verses.iter().all(|v| !v.named));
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

#[test]
fn proof_texts_come_with_their_verses() {
    let notes = proofs(ann(), "wcf.3.1", "kjv").unwrap();
    assert_eq!(notes.iter().map(|n| (n.place.as_str(), n.marker.as_deref(), n.clause.as_deref())).collect::<Vec<_>>(), [("wcf.3.1", Some("a"), Some("the clause")), ("wcf.3.1", Some("b"), Some("the clause"))]);
    let first = &notes[0].texts[0];
    assert_eq!((first.reference.as_str(), first.more), ("Romans 8:1-28", 0));
    assert_eq!(first.verses.iter().map(|v| (v.chapter, v.verse, v.omitted)).collect::<Vec<_>>(), [(8, 1, false), (8, 28, false)]);
    // No more than thirty verses of one passage, with a count of the rest.
    let long = &notes[1].texts[0];
    assert_eq!((long.verses.len(), long.more, long.verses[29].verse), (30, 10, 30));
    // A verse this Bible leaves out is shown from the Bible that has it, and is marked.
    let asv = &proofs(ann(), "wcf.3.1", "asv").unwrap()[0].texts[0];
    assert_eq!(asv.verses.iter().map(|v| (v.verse, v.omitted)).collect::<Vec<_>>(), [(1, false), (28, true)]);
    assert!(asv.verses[0].text.ends_with("(ASV)"));
}
