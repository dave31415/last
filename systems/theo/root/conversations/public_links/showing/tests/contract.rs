use c_conversations__public_links__showing::{step, In, Out, State};
use shared::*;

const MADE: u64 = 1_797_351_471; // 15 December 2026
const SECRET: &str = "OWNER-ONLY-WORDS";

/// Stands in for the library, and hands back everything it is asked for, whoever may see it:
/// every passage, work and entry it gives is one kept to the owner.
struct Shelf;
fn owners() -> Marks { Marks { owner_only: true, others_only: false, not_for_models: false } }
fn event(name: &str, title: &str, year: Option<i32>, end_year: Option<i32>, about: bool) -> TimelineEvent {
    TimelineEvent { name: name.into(), title: title.into(), kind: HistoryKind::Bible, year, end_year, about, proposals: vec![], weight: 2, note: String::new() }
}
impl Library for Shelf {
    fn works(&self) -> Vec<Work> { vec![Work { place: "wcf".into(), shelf: "standards".into(), title: SECRET.into(), author: SECRET.into(), covers: SECRET.into(), marks: owners() }] }
    fn passage(&self, place: &str, _part: Option<u32>) -> Option<PassageText> {
        Some(PassageText { place: place.into(), title: SECRET.into(), citation: SECRET.into(), text: SECRET.into(), work: "wcf".into(), marks: owners(), parts: 1, part: 1 })
    }
    fn citation(&self, _place: &str) -> Option<String> { Some(SECRET.into()) }
    fn source_line(&self, _place: &str) -> Option<String> { Some(SECRET.into()) }
    fn event(&self, name: &str) -> Option<NameRecord> {
        Some(NameRecord { name: name.into(), kind: NameKind::Event, title: name.into(), text: String::new(), entries: vec![NameEntry { work: "wcf".into(), text: SECRET.into(), marks: owners() }], related: vec![] })
    }
    fn understand(&self, typed: &str) -> Option<Reference> {
        typed.starts_with("Exodus").then(|| Reference { book: "Exodus".into(), from: (12, 0), to: (12, 0), written: typed.into() })
    }
    fn timeline(&self, events: &[String], _periods: &[String], reference: Option<&Reference>, _words: &str) -> Vec<TimelineEvent> {
        let mut found = vec![];
        if events.iter().any(|e| e == "temple-destroyed") { found.push(event("temple-destroyed", "The temple destroyed", Some(70), None, false)); }
        if events.iter().any(|e| e == "kingdom-divided") { found.push(event("kingdom-divided", "The kingdom divided", Some(-931), None, true)); }
        if events.iter().any(|e| e == "undated") { found.push(event("undated", "Nobody knows when", None, None, false)); }
        if reference.is_some() {
            found.push(event("exodus", "The exodus", Some(-1446), Some(-1406), true));
            found.push(event("herod", "Herod to Pilate", Some(-4), Some(30), false));
            found.push(event("assembly", "The Westminster Assembly", Some(1643), Some(1653), false));
        }
        found
    }
}

fn turn(question: &str, answer: &str) -> PublicTurn { PublicTurn { question: question.into(), answer: answer.into() } }
fn kept(turns: Vec<PublicTurn>) -> Snapshot { Snapshot { key: "abcdefgh".into(), made: MADE, turns, deleted: None } }
fn ask(page: Snapshot, wanted: Wording) -> Result<LinkAnswer, String> {
    let (_, out) = step(State, In::Requests(WordingRequest { id: 4, page, wanted }), &Shelf);
    match out.as_slice() { [Out::RequestsReply(WordingReply { id: 4, result })] => result.clone(), other => panic!("{other:?}") }
}
fn page(page: Snapshot, draw: bool) -> PageShown {
    match ask(page, Wording::Page { draw }) { Ok(LinkAnswer::Page(shown)) => shown, other => panic!("{other:?}") }
}
fn words(turn: &ShownTurn) -> String {
    turn.pieces.iter().map(|p| match p { AnswerPiece::Words(w) => w.clone(), AnswerPiece::Picture(p) => format!("<picture {}>", p.number) }).collect()
}

const MAP: &str = "```map\ntitle: The journey\nroute: antioch-1 -> lystra → red-sea\nstars: JERUSALEM\npassage: Acts 14\n```";
const FAMILY: &str = "```family\nabraham_58\n```";
const TIMELINE: &str = "```timeline\ntitle: Two falls\nevents: temple-destroyed, kingdom-divided, undated\n```";

#[test]
fn a_page_says_its_questions_and_answers() {
    let shown = page(kept(vec![turn("What is grace?", "Grace is **unmerited** favour.\n\n- one\n- two\n"), turn("And mercy?", "Mercy withholds what is deserved.")]), true);
    assert_eq!((shown.key.as_str(), shown.title.as_str(), shown.deleted, shown.notice.as_str()), ("abcdefgh", "What is grace?", false, ""));
    assert_eq!(shown.turns.len(), 2);
    assert_eq!(shown.turns[0], ShownTurn { question: "What is grace?".into(), pieces: vec![AnswerPiece::Words("Grace is **unmerited** favour.\n\n- one\n- two\n".into())] });
    assert_eq!(shown.turns[1], ShownTurn { question: "And mercy?".into(), pieces: vec![AnswerPiece::Words("Mercy withholds what is deserved.".into())] });
    assert_eq!(shown.when, "Answered by Theo on 15 December 2026.");
    assert_eq!(shown.description, "Grace is unmerited favour. - one - two");
    assert!(shown.about.starts_with("Theo is a study tool") && shown.about.ends_with("check the sources."));
    assert_eq!(shown.owner_line, "Theo © 2026 Dryfe Sands, LLC");

    // The description is the start of the first answer in plain words, cut at a word, at most 200 characters and a mark that it goes on.
    let long = format!("# Heading\n\n> {} See [Hodge](#node:hodge.3.1) and `code`.", "word ".repeat(60));
    let shown = page(kept(vec![turn("Q?", &long)]), false);
    assert!(shown.description.starts_with("Heading word word") && shown.description.ends_with("word…"));
    assert_eq!(shown.description.chars().count(), 198); // 200, back to the end of a whole word, and the mark
    // It says a picture in words and never lists a timeline's events.
    let shown = page(kept(vec![turn("Q?", &format!("Before.\n\n{TIMELINE}\n\nAfter."))]), true);
    assert_eq!(shown.description, "Before. Timeline: Two falls. Shown as a timeline in Theo. After.");
}

#[test]
fn nothing_kept_to_the_owner_is_on_a_page() {
    // The library here hands back the owner's own texts for anything asked. An answer that points
    // into the library, and draws every kind of picture, still puts none of them on the page.
    let answer = format!("The Confession says so; see [WCF 11.1](#node:wcf.11.1), [Hodge \\[3.1\\]](#node:hodge.3.1) and [a site](https://example.com).\n\n{MAP}\n\n{FAMILY}\n\n{TIMELINE}\n\n```timeline\nExodus 12\n```\n");
    for draw in [true, false] {
        let shown = page(kept(vec![turn("What is justification?", &answer)]), draw);
        let all = format!("{shown:?}");
        assert!(!all.contains(SECRET), "{all}");
        // Links into the library are their words; where they pointed is gone; an ordinary link stays.
        assert!(all.contains("see WCF 11.1, Hodge [3.1] and [a site](https://example.com)."));
        assert!(!all.contains("#node") && !all.contains("wcf.11.1"));
        // From the library come the names and dates of the timelines' events, and nothing else.
        assert!(all.contains("- The temple destroyed, AD 70"));
    }
    for number in 0..4 {
        let picture = ask(kept(vec![turn("What is justification?", &answer)]), Wording::Picture(number));
        assert!(picture.is_ok() && !format!("{picture:?}").contains(SECRET));
    }
}

#[test]
fn pictures_are_numbered_or_put_into_words() {
    let first = format!("Paul's road.\n\n{MAP}\n\nHis fathers.\n\n{FAMILY}\n");
    let second = format!("{TIMELINE}\n\nAnd:\n\n```timeline\nExodus 12\n```\n\n```text\nnot a picture\n```\n\n```map\nnever closed");
    let turns = vec![turn("Where did Paul go?", &first), turn("And when?", &second)];

    // Drawn: each picture apart, numbered across the page, with its line of words to stand for it.
    let shown = page(kept(turns.clone()), true);
    assert_eq!(words(&shown.turns[0]), "Paul's road.\n\n<picture 0>\n\nHis fathers.\n\n<picture 1>");
    assert_eq!(words(&shown.turns[1]), "<picture 2>\n\nAnd:\n\n<picture 3>\n\n```text\nnot a picture\n```\n\n```map\nnever closed");
    let pictures: Vec<&ShownPicture> = shown.turns.iter().flat_map(|t| &t.pieces).filter_map(|p| match p { AnswerPiece::Picture(p) => Some(p), _ => None }).collect();
    assert_eq!(pictures.iter().map(|p| (p.number, p.kind)).collect::<Vec<_>>(), [(0, PictureKind::Map), (1, PictureKind::Family), (2, PictureKind::Timeline), (3, PictureKind::Timeline)]);
    assert_eq!(pictures[0].instead, "*Map: The journey (Antioch → Lystra → Red Sea; Jerusalem; places named in Acts 14). Shown as a map in Theo.*\n");
    assert_eq!(pictures[1].instead, "*Family tree: Abraham's family. Shown as a family tree in Theo.*\n");
    // A timeline's line lists its events in the order of history, each with its date; one with no date is left out.
    assert_eq!(pictures[2].instead, "*Timeline: Two falls. Shown as a timeline in Theo.*\n\n- The kingdom divided, c. 931 BC\n- The temple destroyed, AD 70\n");
    assert_eq!(pictures[3].instead, "*Timeline: Events in Exodus 12. Shown as a timeline in Theo.*\n\n- The exodus, c. 1446–1406 BC\n- Herod to Pilate, 4 BC – AD 30\n- The Westminster Assembly, 1643–1653\n");

    // Each can be fetched by its number, as the answer wrote it; there is no fifth.
    assert_eq!(ask(kept(turns.clone()), Wording::Picture(0)), Ok(LinkAnswer::Picture(PagePicture { kind: PictureKind::Map, source: "title: The journey\nroute: antioch-1 -> lystra → red-sea\nstars: JERUSALEM\npassage: Acts 14\n".into() })));
    assert_eq!(ask(kept(turns.clone()), Wording::Picture(1)), Ok(LinkAnswer::Picture(PagePicture { kind: PictureKind::Family, source: "abraham_58\n".into() })));
    assert_eq!(ask(kept(turns.clone()), Wording::Picture(3)), Ok(LinkAnswer::Picture(PagePicture { kind: PictureKind::Timeline, source: "Exodus 12\n".into() })));
    assert_eq!(ask(kept(turns.clone()), Wording::Picture(4)), Err("No such picture.".into()));

    // Not drawn: the same lines of words, in the pictures' places.
    let shown = page(kept(turns), false);
    assert_eq!(words(&shown.turns[0]), format!("Paul's road.\n\n{}\n\nHis fathers.\n\n{}\n", pictures[0].instead, pictures[1].instead));
    assert!(words(&shown.turns[1]).starts_with(&format!("{}\n\nAnd:\n\n{}\n\n```text", pictures[2].instead, pictures[3].instead)));

    // Other ways of writing them.
    let titled = page(kept(vec![turn("Q?", "```family\nroot: sarah_1\ntitle: The house of Abraham\n```\n\n```map\nplaces: bethel\n```\n\n```timeline\nperiods: patriarchs\n```")]), false);
    assert_eq!(words(&titled.turns[0]), "*Family tree: The house of Abraham. Shown as a family tree in Theo.*\n\n\n*Map (Bethel). Shown as a map in Theo.*\n\n\n*Timeline. Shown as a timeline in Theo.*\n");
}

#[test]
fn a_deleted_page_says_only_that() {
    let gone = Snapshot { key: "abcdefgh".into(), made: MADE - 5 * DAY, turns: vec![], deleted: Some(MADE) };
    for draw in [true, false] {
        let shown = page(gone.clone(), draw);
        assert_eq!((shown.title.as_str(), shown.deleted, shown.turns.len()), ("This conversation was deleted", true, 0));
        assert_eq!(shown.notice, "The person who asked these questions has deleted the conversation, so its answers are no longer shown here.");
        assert_eq!((shown.when.as_str(), shown.description.as_str()), ("Deleted on 15 December 2026.", "A conversation on Theo that has since been deleted."));
    }
    assert_eq!(ask(gone, Wording::Picture(0)), Err("No such page.".into()));
}
