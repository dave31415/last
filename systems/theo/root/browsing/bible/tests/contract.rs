use c_browsing__bible::{not_a_reference, step, In, Out, State};
use shared::*;

const T: u64 = 1_800_000_000;

/// Stands in for the library: it knows John 3 and Romans 8, however they are typed, in the KJV;
/// two commentaries on Romans 8:28, one of them for the owner's eyes only; and who Romans 8 names.
struct Shelf;

fn reference(book: &str, chapter: u32, verse: u32) -> Reference {
    let written = if verse == 0 { format!("{book} {chapter}") } else { format!("{book} {chapter}:{verse}") };
    Reference { book: book.into(), from: (chapter, verse), to: (chapter, verse), written }
}
fn on(place: &str, work: &str, author: &str, passage: &str) -> WrittenOn {
    WrittenOn { place: place.into(), work: work.into(), author: author.into(), citation: format!("{author} on {passage}"), on: passage.into(), text: "the words themselves".into() }
}
fn name(name: &str, kind: NameKind) -> NameRecord {
    NameRecord { name: name.into(), kind, title: name.to_uppercase(), text: String::new(), related: vec![] }
}

impl Library for Shelf {
    fn book_names(&self) -> Vec<(String, String)> {
        vec![("jn".into(), "John".into()), ("rom".into(), "Romans".into())]
    }
    fn bible_outline(&self, bible: &str) -> Vec<(String, Vec<u32>)> {
        if bible == "kjv" { vec![("John".into(), vec![51, 25, 36]), ("Romans".into(), vec![32, 29])] } else { vec![] }
    }
    fn understand(&self, typed: &str) -> Option<Reference> {
        let squeezed: String = typed.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        match squeezed.as_str() {
            "john316" | "jn316" | "jn3v16" => Some(reference("John", 3, 16)),
            "rom828" | "romans828" => Some(reference("Romans", 8, 28)),
            "romans8" => Some(reference("Romans", 8, 0)),
            "jude2" => Some(reference("Jude", 2, 0)),
            _ => None,
        }
    }
    fn verses(&self, r: &Reference, bible: &str) -> Vec<Verse> {
        if bible != "kjv" || r.book != "John" || r.from != (3, 0) || r.to != (3, 0) { return vec![]; }
        vec![Verse { reference: "John 3:1".into(), text: "There was a man of the Pharisees".into() }, Verse { reference: "John 3:2".into(), text: "The same came to Jesus by night".into() }]
    }
    fn written_on(&self, r: &Reference, sight: Sight) -> Vec<WrittenOn> {
        assert!(!sight.for_model, "a listing for a reader is not a reading for a model");
        if r.book != "Romans" { return vec![]; }
        let mut all = vec![on("calvin_romans.ch8.v28", "Commentary on Romans", "Calvin", "Romans 8:28"), on("calvin_romans.ch8", "Commentary on Romans", "Calvin", "Romans 8")];
        if sight.owner {
            all.push(on("moo_romans.ch8.v28", "The Letter to the Romans", "Moo", "Romans 8:28-30"));
            all.push(on("moo_romans.ch8", "The Letter to the Romans", "Moo", "Romans 8"));
        }
        all
    }
    fn names_in(&self, r: &Reference) -> Vec<NameRecord> {
        if r.book != "Romans" { return vec![]; }
        vec![name("paul", NameKind::Person), name("rome", NameKind::Place), name("exodus", NameKind::Event), name("abraham", NameKind::Person)]
    }
}

fn ask(owner: bool, op: BibleOp) -> Result<BrowseAnswer, String> {
    let (_, out) = step(State::default(), In::Requests(BibleRequest { id: 7, now: T, reader: Reader { id: 2, owner }, op }), &Shelf);
    assert_eq!(out.len(), 1, "one request, one reply");
    let Out::RequestsReply(reply) = out.into_iter().next().unwrap();
    assert_eq!(reply.id, 7);
    reply.result.map(|a| match a { Answer::Browse(b) => b, other => panic!("not a browse answer: {other:?}") })
}
fn listed(owner: bool, op: BibleOp) -> Vec<BrowseLine> {
    match ask(owner, op) { Ok(BrowseAnswer::Lines(l)) => l, other => panic!("not lines: {other:?}") }
}
fn typed(words: &str) -> Result<BrowseAnswer, String> {
    ask(false, BibleOp::Understand { typed: words.into(), bible: "kjv".into() })
}
fn places(lines: &[BrowseLine]) -> Vec<&str> { lines.iter().map(|l| l.place.as_str()).collect() }

#[test]
fn references_are_read_forgivingly() {
    // However it is spaced or abbreviated, it is the same passage, properly written.
    for words in ["John 3:16", "john 3 16", "  jn   3v16 ", "JN 3:16"] {
        assert_eq!(typed(words), Ok(BrowseAnswer::GoTo("John 3:16".into())), "{words:?}");
    }
    assert_eq!(typed("rom 8 28"), Ok(BrowseAnswer::GoTo("Romans 8:28".into())));

    // One that names no real passage is refused, and the reader is pointed to the passage finder.
    let refused = typed("the  prodigal son").unwrap_err();
    assert_eq!(refused, not_a_reference("the prodigal son"));
    assert!(refused.contains("passage finder") && refused.contains("the prodigal son"));
    assert!(typed("Hezekiah 3:16").is_err());
    assert_eq!(typed("   "), Err("Type a reference, such as John 3:16".into()));

    // The same holds wherever a reference is given: the chapter, the commentary, the names.
    for op in [
        BibleOp::Chapter { reference: "Hezekiah 3".into(), bible: "kjv".into() },
        BibleOp::WrittenOn { reference: "Hezekiah 3".into() },
        BibleOp::NamesIn { reference: "Hezekiah 3".into() },
    ] {
        assert_eq!(ask(true, op), Err("Not a Bible reference: “Hezekiah 3”".into()));
    }
}

#[test]
fn commentary_is_what_the_reader_may_see() {
    let passage = || BibleOp::WrittenOn { reference: "Rom 8:28".into() };

    // An ordinary reader is shown only the works open to everyone, the verse before the chapter.
    let reader = listed(false, passage());
    assert_eq!(places(&reader), ["calvin_romans.ch8.v28", "calvin_romans.ch8"]);
    assert_eq!(reader[0].title, "Calvin on Romans 8:28");
    assert_eq!(reader[0].detail, "Romans 8:28");

    // The owner is shown every work, each still with its most specific first.
    let owner = listed(true, passage());
    assert_eq!(places(&owner), ["calvin_romans.ch8.v28", "calvin_romans.ch8", "moo_romans.ch8.v28", "moo_romans.ch8"]);

    // It is a list of where to read, not the text itself.
    assert!(owner.iter().all(|l| !format!("{l:?}").contains("the words themselves")));
    // A passage nothing is written on is an empty list, not a refusal.
    assert_eq!(listed(false, BibleOp::WrittenOn { reference: "John 3:16".into() }), vec![]);
}

#[test]
fn a_chapter_is_the_whole_chapter_the_reference_starts_in() {
    let lines = listed(false, BibleOp::Chapter { reference: "jn 3:16".into(), bible: "kjv".into() });
    assert_eq!(places(&lines), ["John 3:1", "John 3:2"]);
    assert!(lines.iter().all(|l| l.title == "John 3"));
    assert_eq!(lines[1].detail, "The same came to Jesus by night");
    // A real reference to a chapter this Bible lacks.
    assert_eq!(ask(false, BibleOp::Chapter { reference: "John 3:16".into(), bible: "web".into() }), Err("John 3 isn't in this Bible".into()));
    assert_eq!(ask(false, BibleOp::Chapter { reference: "Jude 2".into(), bible: "kjv".into() }), Err("Jude 2 isn't in this Bible".into()));
}

#[test]
fn books_and_their_chapters_are_listed() {
    let names = listed(false, BibleOp::BookNames);
    assert_eq!(names[0], BrowseLine { place: "jn".into(), title: "John".into(), detail: String::new() });
    assert_eq!(names.len(), 2);
    let outline = listed(false, BibleOp::Outline { bible: "kjv".into() });
    assert_eq!(outline[0], BrowseLine { place: "John".into(), title: "John".into(), detail: "51 25 36".into() });
    assert_eq!(outline[1].detail, "32 29");
    assert_eq!(ask(false, BibleOp::Outline { bible: "nope".into() }), Err("Unknown version: nope".into()));
}

#[test]
fn names_are_people_and_places_in_order_of_appearance() {
    let lines = listed(false, BibleOp::NamesIn { reference: "Romans 8".into() });
    assert_eq!(places(&lines), ["paul", "rome", "abraham"]);
    assert_eq!(lines.iter().map(|l| l.detail.as_str()).collect::<Vec<_>>(), ["person", "place", "person"]);
    assert_eq!(lines[0].title, "PAUL");
}
