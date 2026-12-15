use c_bible_reader__verse_explanations::{step, In, Out, State, DEFAULT_LIMIT, MIN_SHARE};
use shared::*;

const T: u64 = 1_800_000_000;

/// Stands in for the library: it understands Isaiah 53 and John 3:16, however they are typed.
struct Shelf;
impl Library for Shelf {
    fn understand(&self, typed: &str) -> Option<Reference> {
        let t = typed.to_lowercase();
        if t.starts_with("isa") {
            Some(Reference { book: "Isaiah".into(), from: (53, 4), to: (53, 6), written: "Isaiah 53:4–6".into() })
        } else if t.starts_with("john 3") {
            Some(Reference { book: "John".into(), from: (3, 16), to: (3, 16), written: "John 3:16".into() })
        } else {
            None
        }
    }
    fn verses(&self, r: &Reference, bible: &str) -> Vec<Verse> {
        vec![Verse { reference: format!("{}:{}", r.from.0, r.from.1), chapter: r.from.0, verse: r.from.1, text: format!("the words of {} in {bible}", r.written) }]
    }
    fn written_on(&self, r: &Reference) -> Vec<WrittenOn> {
        if r.book != "Isaiah" {
            return vec![];
        }
        let on = |work: &str, author: &str, on: &str, text: String| WrittenOn { place: format!("{author}.{on}"), work: work.into(), author: author.into(), citation: format!("{author} on {on}"), on: on.into(), text, kind: WrittenKind::Commentary, marks: Marks::default() };
        let mut all = vec![
            on("Commentary on Isaiah", "Calvin", "Isaiah 53:4", "He bore our griefs.".into()),
            on("Commentary on Isaiah", "Calvin", "Isaiah 53:5–6", "word ".repeat(MIN_SHARE * 9)),
            on("Whole Bible", "Henry", "Isaiah 53:4–9", "The sufferings of Christ.".into()),
        ];
        all.push(WrittenOn { marks: Marks { owner_only: true, ..Marks::default() }, ..on("A Modern Commentary", "Motyer", "Isaiah 53:4–6", "Owner only.".into()) });
        all.push(WrittenOn { kind: WrittenKind::Sermon, ..on("Sermons", "Spurgeon", "Isaiah 53:5", "A sermon, not commentary.".into()) });
        all
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn ben() -> Reader { Reader { id: 2, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }
fn plain() -> Settings { Settings(vec![("About you".into(), "New to the faith".into()), ("Bible".into(), "KJV".into())]) }
fn scholar() -> Settings { Settings(vec![("About you".into(), "A pastor".into()), ("Bible".into(), "KJV".into())]) }

fn explain(id: u64, now: u64, reader: Reader, verses: &str, question: &str, settings: Settings) -> In {
    In::Requests(ExplanationRequest { id, now, reader, op: ExplanationOp::Explain { verses: verses.into(), question: question.into(), settings } })
}
fn wrote(id: u64, text: &str) -> In {
    In::WritingReply(WritingResult { id, result: Ok(Written { text: text.into(), cost_micros: 20_000, model: "small".into() }) })
}
fn go(state: State, msg: In) -> (State, Vec<Out>) { step(state, msg, &Shelf) }
fn asked(out: &[Out]) -> &WritingRequest {
    match out { [Out::Writing(w)] => w, other => panic!("expected one request to the model, got {other:?}") }
}
fn reply(out: &[Out]) -> &Reply {
    match out { [Out::RequestsReply(r)] => r, other => panic!("expected one reply, got {other:?}") }
}
fn aid(out: &[Out]) -> StudyAid {
    match &reply(out).result { Ok(Answer::Study(StudyAnswer::Aid(a))) => a.clone(), other => panic!("expected an explanation, got {other:?}") }
}
/// Asks, and has the model answer with `text`.
fn written(state: State, id: u64, now: u64, reader: Reader, verses: &str, question: &str, text: &str) -> (State, StudyAid) {
    let (state, out) = go(state, explain(id, now, reader, verses, question, plain()));
    let writing = asked(&out).id;
    let (state, out) = go(state, wrote(writing, text));
    assert_eq!(reply(&out).id, id);
    (state, aid(&out))
}

#[test]
fn plain_explanations_are_reused() {
    let (state, out) = go(State::default(), explain(1, T, ann(), "isa 53:4-6", "  ", plain()));
    let w = asked(&out).clone();
    assert_eq!((w.kind, w.reader, w.now), (WritingKind::Explanation, Some(1), T));
    assert!(w.instructions.contains("about 100 to 150 words") && w.instructions.contains("About you: New to the faith"));
    assert!(w.passages.starts_with("Isaiah 53:4–6 (KJV):\n53:4 the words of Isaiah 53:4–6 in KJV\n\nThe reader asks what these verses mean."));
    assert!(w.passages.contains("## Calvin: Commentary on Isaiah (on Isaiah 53:4, Isaiah 53:5–6)\nHe bore our griefs. word"));
    assert!(w.passages.contains("## Henry: Whole Bible (on Isaiah 53:4–9)\nThe sufferings of Christ."));
    assert!(!w.passages.contains("Owner only") && !w.passages.contains("A sermon"), "it is written only from commentaries every reader may see");
    // Each commentary is cut to its share of the words.
    assert!(w.passages.contains("word […]") && w.passages.split_whitespace().count() < 6_200);

    let (state, out) = go(state, wrote(w.id, "  He suffered for us.\n"));
    let first = aid(&out);
    assert_eq!(reply(&out).id, 1);
    assert_eq!(first, StudyAid { text: "He suffered for us.".into(), sources: vec!["Calvin on Isaiah 53:4".into(), "Calvin on Isaiah 53:5–6".into(), "Henry on Isaiah 53:4–9".into()], written: T, model: "small".into() });
    assert_eq!(state.kept(), 1);

    // Another reader, the same settings, the same verses typed another way: given at once.
    let (state, out) = go(state, explain(2, T + 50, ben(), "Isaiah 53:4–6", "", plain()));
    assert_eq!(aid(&out), first);
    // Other settings: written again, and kept beside the first.
    let (state, out) = go(state, explain(3, T + 60, ben(), "Isaiah 53:4–6", "", scholar()));
    let id = asked(&out).id;
    let (state, out) = go(state, wrote(id, "The servant bears sin vicariously."));
    assert_eq!(aid(&out).text, "The servant bears sin vicariously.");
    assert_eq!(state.kept(), 2);
    let (_, out) = go(state, explain(4, T + 70, ann(), "isa 53", "", plain()));
    assert_eq!(aid(&out), first);
}

#[test]
fn questions_are_not_kept() {
    let (state, out) = go(State::default(), explain(1, T, ann(), "isa 53:4-6", "Who is 'he'?", plain()));
    let w = asked(&out).clone();
    assert!(w.passages.contains("The reader's question: Who is 'he'?"));
    let (state, out) = go(state, wrote(w.id, "The servant."));
    assert_eq!(aid(&out).text, "The servant.");
    assert_eq!(state.kept(), 0);
    // The same question again is written again; and it did not become the kept explanation.
    let (state, out) = go(state, explain(2, T + 1, ann(), "isa 53:4-6", "Who is 'he'?", plain()));
    let again = asked(&out).id;
    assert_ne!(again, w.id);
    let (state, out) = go(state, explain(3, T + 2, ann(), "isa 53:4-6", "", plain()));
    asked(&out);
    assert_eq!(state.kept(), 0);
}

#[test]
fn daily_limit_is_enforced() {
    let (mut state, out) = go(State::default(), In::Requests(ExplanationRequest { id: 1, now: T, reader: owner(), op: ExplanationOp::SetDailyLimit(2) }));
    assert_eq!(reply(&out).result, Ok(Answer::Done));
    let kept;
    (state, kept) = written(state, 2, T, ann(), "isa 53:4-6", "", "He suffered for us.");
    (state, _) = written(state, 3, T + 10, ann(), "isa 53:4-6", "Who is he?", "The servant.");
    // Two begun today, one plain and one a question: both a third question and new verses are refused.
    for (verses, question) in [("isa 53:4-6", "Why?"), ("John 3:16", "")] {
        let (s, out) = go(state, explain(4, T + 20, ann(), verses, question, plain()));
        state = s;
        assert_eq!(reply(&out).result, Err("You've had 2 quick explanations today. You can still ask Theo in depth, or try again tomorrow.".into()));
    }
    // A kept one is still given, and being given it counts for nothing.
    let (state, out) = go(state, explain(5, T + 30, ann(), "isa 53:4-6", "", plain()));
    assert_eq!(aid(&out), kept);
    let (state, out) = go(state, explain(6, T + 31, ben(), "isa 53:4-6", "", plain()));
    assert_eq!(aid(&out), kept);
    let (state, out) = go(state, explain(7, T + 32, ben(), "John 3:16", "", plain()));
    assert!(asked(&out).passages.contains("No commentary in the library is on these verses"));
    // The owner has no limit.
    let mut state = state;
    for i in 0..5 {
        let (s, out) = go(state, explain(10 + i, T + 40, owner(), "John 3:16", "Why?", plain()));
        assert!(asked(&out).passages.contains("John 3:16"));
        state = s;
    }
    // A day after the first, the reader may have one more, and only one.
    let (state, out) = go(state, explain(20, T + DAY, ann(), "John 3:16", "Why?", plain()));
    asked(&out);
    let (_, out) = go(state, explain(21, T + DAY + 1, ann(), "John 3:16", "How?", plain()));
    assert!(reply(&out).result.is_err());
}

#[test]
fn bad_references_are_refused() {
    let mut state = State::default();
    for verses in ["the prodigal son", "", &"isa 53 ".repeat(40)] {
        let (s, out) = go(state, explain(7, T, ann(), verses, "", plain()));
        state = s;
        assert_eq!(out.len(), 1, "nothing is asked of the model");
        assert_eq!(reply(&out), &Reply { id: 7, result: Err(format!("Not a Bible reference: '{}'", verses.trim())) });
    }
    // Nor did it count against the reader's day.
    for i in 0..DEFAULT_LIMIT as u64 {
        let (s, out) = go(state, explain(i, T, ann(), "John 3:16", "Why?", plain()));
        asked(&out);
        state = s;
    }
    let (_, out) = go(state, explain(99, T, ann(), "John 3:16", "Why?", plain()));
    assert!(reply(&out).result.unwrap_err_or_default().starts_with("You've had 20 quick explanations today."));
}

trait ErrOr { fn unwrap_err_or_default(&self) -> String; }
impl ErrOr for Result<Answer, String> {
    fn unwrap_err_or_default(&self) -> String { self.clone().err().unwrap_or_default() }
}

#[test]
fn only_the_owner_sets_the_limit() {
    let set = |reader, limit| In::Requests(ExplanationRequest { id: 1, now: T, reader, op: ExplanationOp::SetDailyLimit(limit) });
    let (state, out) = go(State::default(), set(ann(), 0));
    assert_eq!(reply(&out).result, Err("Only the owner can do that.".into()));
    let (state, out) = go(state, set(owner(), 1001));
    assert_eq!(reply(&out).result, Err("Quick explanations a day must be between 0 and 1000.".into()));
    let (state, out) = go(state, set(owner(), 0));
    assert_eq!(reply(&out).result, Ok(Answer::Done));
    let (_, out) = go(state, explain(2, T, ann(), "John 3:16", "", plain()));
    assert!(reply(&out).result.is_err());
}

#[test]
fn readers_waiting_for_the_same_explanation_share_it() {
    let (state, out) = go(State::default(), explain(1, T, ann(), "isa 53:4-6", "", plain()));
    let id = asked(&out).id;
    let (state, out) = go(state, explain(2, T + 1, ben(), "Isaiah 53:4-6", "", plain()));
    assert!(out.is_empty(), "the model is not asked twice");
    let (state, out) = go(state, wrote(id, "He suffered for us."));
    let ids: Vec<u64> = out.iter().map(|o| match o { Out::RequestsReply(r) => { assert!(r.result.is_ok()); r.id } other => panic!("{other:?}") }).collect();
    assert_eq!(ids, vec![1, 2]);
    // A reply nobody is waiting for changes nothing.
    let (state, out) = go(state, wrote(id, "Again."));
    assert!(out.is_empty());
    assert_eq!(state.kept(), 1);
}

#[test]
fn a_failed_writing_is_reported_and_not_kept() {
    let (state, out) = go(State::default(), explain(1, T, ann(), "isa 53:4-6", "", plain()));
    let id = asked(&out).id;
    let (state, out) = go(state, In::WritingReply(WritingResult { id, result: Err("The model could not be reached.".into()) }));
    assert_eq!(reply(&out), &Reply { id: 1, result: Err("The model could not be reached.".into()) });
    assert_eq!(state.kept(), 0);
}

#[test]
fn only_from_what_every_reader_may_see() {
    // The owner asks; the library hands back the owner's own copy and a sermon as well.
    let owner = Reader { id: 9, owner: true };
    let (state, out) = step(State::default(), In::Requests(ExplanationRequest { id: 1, now: T, reader: owner, op: ExplanationOp::Explain { verses: "Isaiah 53:4-6".into(), question: String::new(), settings: Settings::default() } }), &Shelf);
    let asked: Vec<&WritingRequest> = out.iter().filter_map(|o| if let Out::Writing(w) = o { Some(w) } else { None }).collect();
    assert!(asked[0].passages.contains("He bore our griefs."));
    assert!(!asked[0].passages.contains("Owner only") && !asked[0].passages.contains("A sermon"), "{}", asked[0].passages);
    let _ = state;
}
