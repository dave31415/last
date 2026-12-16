use c_bible_reader__book_introductions::check::{check, in_book, linked, ranges};
use c_bible_reader__book_introductions::{step, In, Out, State};
use shared::*;


const T: u64 = 1_800_000_000;
const ROMANS: [u32; 16] = [32, 29, 31, 25, 21, 23, 25, 39, 33, 21, 36, 21, 14, 23, 33, 27];

const GOOD: &str = "**Author and date.** Paul, from Corinth (Calvin; JFB).

**First readers and setting.** The church at Rome (Henry).

**Structure.** (after JFB)
- 8:1–17 · Life in the Spirit (JFB)
- 8:18–30 · Hope in suffering
- 8:31–39 · Nothing can separate us

**Themes.** Grace (Calvin).

**Key passages.** 8:1–4 (no condemnation) · 8:28–30 (all things for good) · 9 (election)

**Christ in Romans.** Christ our righteousness (Calvin).
";
fn bad() -> String { GOOD.replace("8:31–39", "17:1") }

/// Stands in for the library: Romans and Jude, and three works on Romans, one of them shown only
/// to the owner. It notes whose eyes each lookup was for.
#[derive(Default)]
struct Shelf;
impl Library for Shelf {
    fn book_names(&self) -> Vec<(String, String)> {
        [("Romans", "Romans"), ("Rom", "Romans"), ("Jude", "Jude"), ("Genesis", "Genesis")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }
    fn bible_outline(&self, _: &str) -> Vec<(String, Vec<u32>)> {
        vec![("Genesis".into(), vec![31]), ("Romans".into(), ROMANS.to_vec()), ("Jude".into(), vec![25])]
    }
    fn works(&self) -> Vec<Work> {
        vec![Work { place: "Commentary on Romans".into(), shelf: "commentaries".into(), title: "Commentary on the Epistle to the Romans".into(), author: "John Calvin".into(), covers: String::new(), marks: Marks::default() }]
    }
    fn introductions_to(&self, book: &str) -> Vec<WrittenOn> {
        let on = |author: &str, work: &str, on: &str, text: &str| WrittenOn { place: format!("{author}.rom"), work: work.into(), author: author.into(), citation: format!("{author}, {work}"), on: on.into(), text: text.into(), kind: if on.contains(':') { WrittenKind::Section } else { WrittenKind::Introduction }, marks: Marks::default() };
        if book != "Romans" { return vec![]; }
        let mut found = vec![on("Calvin", "Commentary on Romans", "Romans", "The whole epistle is methodical."), on("JFB", "Commentary", "Romans 1:1–17", "Introduction.")];
        found.push(WrittenOn { marks: Marks { owner_only: true, ..Marks::default() }, ..on("Moo", "Romans (NICNT)", "Romans", "Still in copyright.") });
        found
    }
}

fn owner() -> Reader { Reader { id: 1, owner: true } }
fn ann() -> Reader { Reader { id: 2, owner: false } }
fn ask(id: u64, reader: Reader, op: IntroductionOp) -> In { In::Requests(IntroductionRequest { id, now: T, reader, op }) }
fn write(id: u64, reader: Reader, book: &str) -> In { ask(id, reader, IntroductionOp::Write { book: book.into() }) }
fn read(id: u64, book: &str) -> In { ask(id, ann(), IntroductionOp::Read { book: book.into() }) }
fn wrote(id: u64, text: &str) -> In { In::WritingReply(WritingResult { id, result: Ok(Written { text: text.into(), cost_micros: 900, model: "small".into() }) }) }
fn request(out: &[Out]) -> &WritingRequest {
    match out { [Out::Writing(w)] => w, other => panic!("expected one writing request, got {other:?}") }
}
fn result(out: &[Out], id: u64) -> Result<Answer, String> {
    match out { [Out::RequestsReply(r)] if r.id == id => r.result.clone(), other => panic!("expected one reply to {id}, got {other:?}") }
}
fn aid(out: &[Out], id: u64) -> StudyAid {
    match result(out, id) { Ok(Answer::Study(StudyAnswer::Aid(a))) | Ok(Answer::Study(StudyAnswer::Introduction { aid: a, .. })) => a, other => panic!("expected an introduction, got {other:?}") }
}
fn list(state: State, shelf: &Shelf) -> (State, Vec<IntroductionLine>) {
    let (state, out) = step(state, ask(99, owner(), IntroductionOp::List), shelf);
    match result(&out, 99) { Ok(Answer::Study(StudyAnswer::Introductions(l))) => (state, l), other => panic!("expected the list, got {other:?}") }
}
/// Romans written by the owner, the model giving these texts in turn. Returns the last output.
fn written(state: State, shelf: &Shelf, texts: &[&str]) -> (State, Vec<Out>) {
    let (mut state, mut out) = step(state, write(7, owner(), "Romans"), shelf);
    for text in texts {
        let id = request(&out).id;
        (state, out) = step(state, wrote(id, text), shelf);
    }
    (state, out)
}

#[test]
fn only_the_owner_writes() {
    let shelf = Shelf::default();
    let (state, out) = step(State::default(), write(1, ann(), "Romans"), &shelf);
    assert_eq!(result(&out, 1), Err("Only the owner can do that.".to_string()));
    assert!(out.iter().all(|o| !matches!(o, Out::Writing(_))), "nothing is asked of the model");
    // A reader's reading never has one written either.
    let (state, out) = step(state, read(2, "Romans"), &shelf);
    assert_eq!(result(&out, 2), Err("No introduction to Romans yet.".to_string()));
    // Nor may a reader withdraw one or list them.
    let (state, out) = step(state, ask(3, ann(), IntroductionOp::List), &shelf);
    assert!(result(&out, 3).is_err());
    let (state, out) = step(state, ask(4, ann(), IntroductionOp::Withdraw { book: "Romans".into(), withdrawn: true }), &shelf);
    assert!(result(&out, 4).is_err());
    // The owner's request goes to the model, for no reader.
    let (state, out) = step(state, write(5, owner(), "Rom"), &shelf);
    let w = request(&out);
    assert_eq!((w.reader, w.kind, w.now), (None, WritingKind::Introduction, T));
    assert!(w.instructions.contains("**Christ in Romans.**") && w.instructions.contains("(after JFB)"));
    assert!(w.passages.starts_with("The introduction to Romans, from these sources:\n\n## JFB's sections of the book\n- Romans 1:1–17 · Introduction."));
    let (state, out) = step(state, wrote(w.id, GOOD), &shelf);
    let kept = aid(&out, 5);
    assert!(kept.text.contains("- [8:1–17](#read:Romans%208%3A1%E2%80%9317) · Life"));
    assert_eq!((kept.written, kept.model.as_str()), (T, "small"));
    // Each source as the reader lists it: the writer in full and the work's title from the
    // library's list of works where it has them, and what kind of text it is.
    let source = |place: &str, author: &str, name: &str, work: &str, heading: &str, kind| AidSource { place: place.into(), author: author.into(), name: name.into(), work: work.into(), on: String::new(), heading: heading.into(), kind };
    assert_eq!(kept.sources, [
        source("Calvin.rom", "John Calvin", "Calvin", "Commentary on the Epistle to the Romans", "", SourceKind::Introduction),
        source("JFB.rom", "JFB", "JFB", "", "Sections of the book", SourceKind::Outline),
    ]);
    let (_, out) = step(state, read(6, "romans"), &shelf);
    assert_eq!(aid(&out, 6), kept);
    // A reader is given it with the book's name as the Bible has it, however it was typed.
    assert!(matches!(result(&out, 6), Ok(Answer::Study(StudyAnswer::Introduction { book, title, .. })) if book == "Romans" && title == "Romans"));
}

#[test]
fn bad_passages_are_retried_once() {
    let shelf = Shelf::default();
    // Wrong the first time: written again once, and the good one kept.
    let (state, out) = step(State::default(), write(7, owner(), "Romans"), &shelf);
    let first = request(&out).clone();
    let (state, out) = step(state, wrote(first.id, &bad()), &shelf);
    let second = request(&out).clone();
    assert!(second.id != first.id && second.instructions == first.instructions && second.passages == first.passages);
    let (state, out) = step(state, wrote(second.id, GOOD), &shelf);
    assert!(aid(&out, 7).text.contains("8:31–39"));
    let (state, lines) = list(state, &shelf);
    assert_eq!(lines, [IntroductionLine { book: "Romans".into(), written: T, withdrawn: false, problems: vec![] }]);
    // Wrong twice: not asked for a third time, but kept with its problems for the owner.
    let (state, out) = written(state, &shelf, &[&bad(), &bad()]);
    assert!(aid(&out, 7).text.contains("17:1"));
    let (state, lines) = list(state, &shelf);
    assert_eq!(lines[0].problems, ["Romans 17:1 isn't in the book."]);
    // A missing part is a problem too.
    let (state, _) = written(state, &shelf, &["**Author and date.** Paul.", "**Author and date.** Paul."]);
    assert_eq!(list(state, &shelf).1[0].problems, ["No structure part.", "No key passages part."]);
}

#[test]
fn only_from_works_everyone_sees() {
    let shelf = Shelf::default();
    let (state, out) = step(State::default(), write(7, owner(), "Romans"), &shelf);
    // Though the owner asked, and the library handed back the owner's own copy too, that is left out.
    let w = request(&out).clone();
    assert!(w.passages.contains("## Calvin: Commentary on Romans\nThe whole epistle is methodical."));
    assert!(!w.passages.contains("Moo") && !w.passages.contains("copyright"));
    let (state, out) = step(state, wrote(w.id, GOOD), &shelf);
    assert!(aid(&out, 7).sources.iter().all(|s| !s.author.contains("Moo")));
    // A book the library has no introduction to is refused, and nothing is asked of the model.
    let (_, out) = step(state, write(8, owner(), "Genesis"), &shelf);
    assert_eq!(result(&out, 8), Err("The library has no introduction to Genesis.".to_string()));
}

#[test]
fn withdrawn_is_hidden() {
    let shelf = Shelf::default();
    let (state, _) = written(State::default(), &shelf, &[GOOD]);
    let (state, out) = step(state, read(1, "Romans"), &shelf);
    assert!(result(&out, 1).is_ok());
    let (state, out) = step(state, ask(2, owner(), IntroductionOp::Withdraw { book: "Romans".into(), withdrawn: true }), &shelf);
    assert_eq!(result(&out, 2), Ok(Answer::Done));
    let (state, out) = step(state, read(3, "Romans"), &shelf);
    assert_eq!(result(&out, 3), Err("No introduction to Romans yet.".to_string()));
    let (state, out) = step(state, ask(4, owner(), IntroductionOp::Read { book: "Romans".into() }), &shelf);
    assert!(result(&out, 4).is_err());
    let (state, lines) = list(state, &shelf);
    assert!(lines[0].withdrawn);
    // Put back, it is shown again; one never written cannot be withdrawn.
    let (state, _) = step(state, ask(5, owner(), IntroductionOp::Withdraw { book: "Romans".into(), withdrawn: false }), &shelf);
    let (state, out) = step(state, read(6, "Romans"), &shelf);
    assert!(result(&out, 6).is_ok());
    let (state, out) = step(state, ask(7, owner(), IntroductionOp::Withdraw { book: "Jude".into(), withdrawn: true }), &shelf);
    assert_eq!(result(&out, 7), Err("No introduction to Jude yet.".to_string()));
    let (_, out) = step(state, read(8, "Hezekiah"), &shelf);
    assert_eq!(result(&out, 8), Err("Not a book of the Bible: 'Hezekiah'".to_string()));
}

#[test]
fn the_range_check() {
    assert!(in_book("1:18–3:20", &ROMANS));
    assert!(in_book("9–11", &ROMANS) && in_book("16:27", &ROMANS) && in_book("8:28-39", &ROMANS));
    assert!(!in_book("17:1", &ROMANS));
    assert!(!in_book("1:33", &ROMANS)); // chapter 1 has 32 verses
    assert!(!in_book("3:20–1:18", &ROMANS) && !in_book("0", &ROMANS) && !in_book("8:39–40", &ROMANS));
    assert!(in_book("5–16", &[25]) && !in_book("20–30", &[25]));
    assert!(!in_book("", &ROMANS) && !in_book("x", &ROMANS) && !in_book("99999999999", &ROMANS) && !in_book("1", &[]));
}

#[test]
fn an_introduction_s_ranges_are_checked_and_linked() {
    assert_eq!(ranges(GOOD), ["8:1–17", "8:18–30", "8:31–39", "8:1–4", "8:28–30", "9"]);
    assert_eq!(check(GOOD, "Romans", &ROMANS), Vec::<String>::new());
    assert_eq!(check(&bad(), "Romans", &ROMANS), ["Romans 17:1 isn't in the book."]);
    assert_eq!(check("**Author and date.** Paul.", "Romans", &ROMANS), ["No structure part.", "No key passages part."]);
    let two = GOOD.replace("- 8:31–39 · Nothing can separate us\n", "");
    assert_eq!(check(&two, "Romans", &ROMANS), ["The Structure has fewer than three divisions with verses."]);
    let text = linked(GOOD, "Romans", false);
    assert!(text.contains("- [8:1–17](#read:Romans%208%3A1%E2%80%9317) · Life"));
    assert!(text.contains("[9](#read:Romans%209) (election)") && text.contains("Paul, from Corinth"));
    assert!(text.contains("· [8:28–30](#read:Romans%208%3A28%E2%80%9330) (all"));
    assert_eq!(text.matches("#read:").count(), 6);
    // In a book of one chapter the numbers are verses.
    assert!(linked("**Key passages.** 5–16 (the ungodly)", "Jude", true).contains("[5–16](#read:Jude%201%3A5%E2%80%9316)"));
    // Odd text does not break it.
    for odd in ["", "**", "***a*", "*\n*", "**Structure.**\n- – ·\n**Key passages.** · · 3:", "**Key passages.**"] {
        let _ = (check(odd, "Romans", &ROMANS), linked(odd, "Romans", false));
    }
}

#[test]
fn a_failure_of_the_model_is_passed_on() {
    let shelf = Shelf::default();
    let (state, out) = step(State::default(), write(7, owner(), "Romans"), &shelf);
    let id = request(&out).id;
    let (state, out) = step(state, In::WritingReply(WritingResult { id, result: Err("The model is busy.".into()) }), &shelf);
    assert_eq!(result(&out, 7), Err("The model is busy.".to_string()));
    // Nothing written twice: nothing kept.
    let (state, out) = written(state, &shelf, &["", " "]);
    assert_eq!(result(&out, 7), Err("The model wrote nothing for Romans.".to_string()));
    assert!(list(state, &shelf).1.is_empty());
    // A reply nobody is waiting for is ignored.
    assert!(step(State::default(), wrote(5, GOOD), &shelf).1.is_empty());
}
