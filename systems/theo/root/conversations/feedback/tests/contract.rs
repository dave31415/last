use c_conversations__feedback::{step, Caller, In, Out, State, MAX_QUESTION, MAX_TEXT};
use shared::{Answer, AnswerSeen, FeedbackAnswer, FeedbackEntry, FeedbackKind, FeedbackOp, FeedbackRequest, Reader, DAY};

const T: u64 = 5_000 * DAY;
const ANNA: u64 = 2;
const BEN: u64 = 3;
const OWNER: u64 = 1;

fn ask(state: State, who: u64, now: u64, op: FeedbackOp) -> (State, Result<Answer, String>) {
    let (name, username) = match who { ANNA => ("Anna", "anna"), BEN => ("Ben", "ben"), _ => ("The Owner", "owner") };
    let request = FeedbackRequest { id: 77, now, reader: Reader { id: who, owner: who == OWNER }, name: name.into(), username: username.into(), op };
    let (state, out) = step(state, In::Requests(Caller(1), request));
    match out.as_slice() {
        [Out::RequestsReply(Caller(1), r)] => { assert_eq!(r.id, 77); (state, r.result.clone()) }
        other => panic!("expected exactly one reply, got {other:?}"),
    }
}

fn kept(state: State, who: u64, now: u64, op: FeedbackOp) -> (State, u64) {
    match ask(state, who, now, op) {
        (state, Ok(Answer::Feedback(FeedbackAnswer::Kept(n)))) => (state, n),
        (_, other) => panic!("{other:?}"),
    }
}

fn listed(state: State, who: u64, now: u64, op: FeedbackOp) -> (State, Vec<FeedbackEntry>) {
    match ask(state, who, now, op) {
        (state, Ok(Answer::Feedback(FeedbackAnswer::Entries(e)))) => (state, e),
        (_, other) => panic!("{other:?}"),
    }
}

fn numbers(entries: &[FeedbackEntry]) -> Vec<u64> {
    entries.iter().map(|e| e.entry).collect()
}

fn message(text: &str) -> FeedbackOp {
    FeedbackOp::Message { kind: FeedbackKind::Suggestion, text: text.into(), about: None }
}

fn seen(conversation: &str, question: &str) -> AnswerSeen {
    AnswerSeen { conversation: Some(conversation.into()), question: question.into(), answer: "Grace is a gift.".into() }
}

fn note(question: &str, rating: Option<u8>, text: &str) -> FeedbackOp {
    FeedbackOp::Note { about: seen("conv-1", question), rating, text: text.into() }
}

const ALL: FeedbackOp = FeedbackOp::All { days: None, open_only: false };

#[test]
fn feedback_is_private() {
    let s = State::default();
    let (s, a1) = kept(s, ANNA, T, message("Love it."));
    let (s, b1) = kept(s, BEN, T + 1, message("Ben's secret."));
    let (s, a2) = kept(s, ANNA, T + 2, note("What is grace?", Some(2), "Missed Berkhof."));
    // Anna sees her two, newest first, and nothing of Ben's.
    let (s, mine) = listed(s, ANNA, T + 3, FeedbackOp::Mine);
    assert_eq!(numbers(&mine), [a2, a1]);
    assert!(mine.iter().all(|e| e.reader == ANNA));
    let (s, his) = listed(s, BEN, T + 3, FeedbackOp::Mine);
    assert_eq!(numbers(&his), [b1]);
    // Ben asking about the very answer Anna wrote a note on sees nothing of hers.
    let (s, his) = listed(s, BEN, T + 3, FeedbackOp::OnAnswer { question: "What is grace?".into(), conversation: Some("conv-1".into()) });
    assert!(his.is_empty());
    // Even the owner's `Mine` is only the owner's own; someone who sent nothing sees nothing.
    let (s, owners) = listed(s, OWNER, T + 3, FeedbackOp::Mine);
    assert!(owners.is_empty());
    // And a reader cannot get everyone's by asking for it.
    let (_, r) = ask(s, ANNA, T + 3, ALL);
    assert_eq!(r, Err("Only the owner can do that.".into()));
}

#[test]
fn only_the_owner_reviews() {
    let s = State::default();
    let (s, a) = kept(s, ANNA, T, message("It broke"));
    let (s, b) = kept(s, BEN, T + 5, note("What is grace?", Some(5), ""));
    // A reader may do neither, and nothing changes when they try.
    let (s, r) = ask(s, BEN, T + 6, ALL);
    assert_eq!(r, Err("Only the owner can do that.".into()));
    let (s, r) = ask(s, BEN, T + 6, FeedbackOp::MarkDealtWith { entry: a, dealt_with: true });
    assert_eq!(r, Err("Only the owner can do that.".into()));
    // The owner sees everyone's, newest first, with who sent each.
    let (s, all) = listed(s, OWNER, T + 7, ALL);
    assert_eq!(all.iter().map(|e| (e.entry, e.reader, e.name.as_str(), e.username.as_str(), e.dealt_with)).collect::<Vec<_>>(), [(b, BEN, "Ben", "ben", false), (a, ANNA, "Anna", "anna", false)]);
    // The owner marks one dealt with, can list only those still open, and can take the mark off again.
    let (s, r) = ask(s, OWNER, T + 8, FeedbackOp::MarkDealtWith { entry: a, dealt_with: true });
    assert_eq!(r, Ok(Answer::Done));
    let (s, all) = listed(s, OWNER, T + 9, ALL);
    assert_eq!(all.iter().map(|e| (e.entry, e.dealt_with)).collect::<Vec<_>>(), [(b, false), (a, true)]);
    let (s, open) = listed(s, OWNER, T + 9, FeedbackOp::All { days: None, open_only: true });
    assert_eq!(numbers(&open), [b]);
    let (s, r) = ask(s, OWNER, T + 10, FeedbackOp::MarkDealtWith { entry: a, dealt_with: false });
    assert_eq!(r, Ok(Answer::Done));
    let (s, all) = listed(s, OWNER, T + 11, ALL);
    assert!(all.iter().all(|e| !e.dealt_with));
    // An entry that does not exist.
    for entry in [0, 99_999, u64::MAX] {
        let (_, r) = ask(State::default(), OWNER, T, FeedbackOp::MarkDealtWith { entry, dealt_with: true });
        assert_eq!(r, Err("No such feedback.".into()));
    }
    // The owner's list goes back a year unless told otherwise: at least a day, at most ten years.
    let days = |s, now, days| { let (s, all) = listed(s, OWNER, now, FeedbackOp::All { days, open_only: false }); (s, numbers(&all)) };
    let (s, got) = days(s, T + 365 * DAY + 3, None);
    assert_eq!(got, [b]);
    let (s, got) = days(s, T + 365 * DAY + 3, Some(366));
    assert_eq!(got, [b, a]);
    let (s, got) = days(s, T + DAY - 1, Some(0));
    assert_eq!(got, [b, a]);
    let (s, got) = days(s, T + DAY + 3, Some(1));
    assert_eq!(got, [b]);
    let (s, got) = days(s, T + 3650 * DAY - 1, Some(u32::MAX));
    assert_eq!(got, [b, a]);
    let (_, got) = days(s, T + 3650 * DAY + 3, Some(u32::MAX));
    assert_eq!(got, [b]);
}

#[test]
fn feedback_is_kept_as_sent() {
    let s = State::default();
    let text = "Gill is missing.\n  Please add him.  ";
    let about = AnswerSeen { conversation: Some("conv_9".into()), question: "Who wrote\non Job?".into(), answer: " Many did. ".into() };
    let (s, m) = kept(s, ANNA, T, FeedbackOp::Message { kind: FeedbackKind::Content, text: text.into(), about: Some(about) });
    let about = AnswerSeen { conversation: Some("conv-1".into()), question: "What is\ngrace?".into(), answer: "Grace is a gift.\n\nSee Eph 2.".into() };
    let (s, n) = kept(s, ANNA, T + 60, FeedbackOp::Note { about, rating: Some(2), text: " Missed Berkhof. ".into() });
    // Spaces and line breaks in a message, a comment or a question become one space; the copy of
    // the answer is kept exactly.
    let note_entry = FeedbackEntry { entry: n, at: T + 60, reader: ANNA, name: "Anna".into(), username: "anna".into(), kind: FeedbackKind::Answer, conversation: Some("conv-1".into()), question: "What is grace?".into(), answer: "Grace is a gift.\n\nSee Eph 2.".into(), rating: Some(2), text: "Missed Berkhof.".into(), dealt_with: false };
    let message_entry = FeedbackEntry { entry: m, at: T, reader: ANNA, name: "Anna".into(), username: "anna".into(), kind: FeedbackKind::Content, conversation: Some("conv_9".into()), question: "Who wrote on Job?".into(), answer: " Many did. ".into(), rating: None, text: "Gill is missing. Please add him.".into(), dealt_with: false };
    let (s, mine) = listed(s, ANNA, T + 61, FeedbackOp::Mine);
    assert_eq!(mine, [note_entry.clone(), message_entry.clone()]);
    // Marking an entry dealt with changes that mark and nothing else; later requests change nothing.
    let (s, _) = ask(s, OWNER, T + 62, FeedbackOp::MarkDealtWith { entry: m, dealt_with: true });
    let (s, b) = kept(s, BEN, T + 63, message("Mine."));
    let (s, all) = listed(s, OWNER, T + 64, ALL);
    assert_eq!(all[1..], [note_entry, FeedbackEntry { dealt_with: true, ..message_entry }]);
    // A message with no answer open has none; each kind of message is kept as named.
    assert_eq!((all[0].entry, all[0].kind, all[0].conversation.clone(), all[0].question.as_str(), all[0].answer.as_str(), all[0].rating), (b, FeedbackKind::Suggestion, None, "", "", None));
    assert_eq!(s.count(), 3);
    // A question asked about is tidied the same way before it is looked for.
    let (_, found) = listed(s, ANNA, T + 65, FeedbackOp::OnAnswer { question: " What  is\ngrace? ".into(), conversation: None });
    assert_eq!(found.iter().map(|e| e.entry).collect::<Vec<_>>(), [n]);
}

#[test]
fn the_few_things_that_are_tidied() {
    // A message cannot be a note on an answer: that kind is kept as `Other`.
    let (s, _) = kept(State::default(), ANNA, T, FeedbackOp::Message { kind: FeedbackKind::Answer, text: "x".into(), about: None });
    // A rating off the scale counts as none, so the comment alone is kept; with no comment it is refused.
    let (s, _) = kept(s, ANNA, T, note("q", Some(9), "A comment."));
    let (s, r) = ask(s, ANNA, T, note("q", Some(0), ""));
    assert_eq!(r, Err("Choose how useful it was, or write a comment.".into()));
    // An ill-formed conversation name is dropped, and the entry is still kept.
    let (s, _) = kept(s, ANNA, T, FeedbackOp::Note { about: seen("x\n### forged", "q"), rating: Some(1), text: "".into() });
    let (s, _) = kept(s, ANNA, T, FeedbackOp::Note { about: seen(&"c".repeat(101), "q"), rating: Some(5), text: "".into() });
    let (_, mine) = listed(s, ANNA, T, FeedbackOp::Mine);
    assert_eq!(mine.iter().rev().map(|e| (e.kind, e.rating, e.conversation.clone())).collect::<Vec<_>>(), [
        (FeedbackKind::Other, None, None),
        (FeedbackKind::Answer, None, Some("conv-1".into())),
        (FeedbackKind::Answer, Some(1), None),
        (FeedbackKind::Answer, Some(5), None),
    ]);
}

#[test]
fn notes_on_one_answer() {
    let on = |s, who, question: &str, conversation: Option<&str>| {
        let (s, e) = listed(s, who, T + 100, FeedbackOp::OnAnswer { question: question.into(), conversation: conversation.map(String::from) });
        (s, numbers(&e))
    };
    let s = State::default();
    let (s, first) = kept(s, ANNA, T, note("What is grace?", Some(2), "Missed Berkhof."));
    let (s, second) = kept(s, ANNA, T + 1, note("What is grace?", None, "Also no Spurgeon."));
    let (s, elsewhere) = kept(s, ANNA, T + 2, FeedbackOp::Note { about: seen("conv-2", "What is grace?"), rating: Some(4), text: "".into() });
    let (s, _other_question) = kept(s, ANNA, T + 3, note("What is faith?", Some(5), ""));
    let (s, _bens) = kept(s, BEN, T + 4, note("What is grace?", Some(1), ""));
    // A general message written with that answer open is not a note on it.
    let (s, _message) = kept(s, ANNA, T + 5, FeedbackOp::Message { kind: FeedbackKind::Problem, text: "Odd.".into(), about: Some(seen("conv-1", "What is grace?")) });
    // Oldest first; within the conversation named, or across all of them when none is.
    let (s, got) = on(s, ANNA, "What is grace?", Some("conv-1"));
    assert_eq!(got, [first, second]);
    let (s, got) = on(s, ANNA, "What is grace?", None);
    assert_eq!(got, [first, second, elsewhere]);
    let (s, got) = on(s, ANNA, "What is grace?", Some("conv-3"));
    assert!(got.is_empty());
    let (s, got) = on(s, ANNA, "what is grace?", Some("conv-1"));
    assert!(got.is_empty());
    let (_, got) = on(s, OWNER, "What is grace?", None);
    assert!(got.is_empty());
}

#[test]
fn what_cannot_be_kept_is_refused_and_not_kept() {
    let long = |n: usize| "é".repeat(n);
    let about = |question: String, answer: String| AnswerSeen { conversation: None, question, answer };
    let refused = [
        message(""),
        message(&long(MAX_TEXT + 1)),
        FeedbackOp::Message { kind: FeedbackKind::Other, text: "x".into(), about: Some(about(long(MAX_QUESTION + 1), "".into())) },
        FeedbackOp::Message { kind: FeedbackKind::Other, text: "x".into(), about: Some(about("".into(), long(MAX_TEXT + 1))) },
        note("", Some(3), "x"),
        note("What is grace?", None, "  \n "),
        note(&long(MAX_QUESTION + 1), Some(3), ""),
        note("What is grace?", Some(3), &long(MAX_TEXT + 1)),
        FeedbackOp::Note { about: about("q".into(), long(MAX_TEXT + 1)), rating: Some(3), text: "".into() },
    ];
    let mut s = State::default();
    for op in refused {
        let (next, r) = ask(s, ANNA, T, op.clone());
        assert!(r.is_err(), "{op:?}");
        s = next;
    }
    assert_eq!(s.count(), 0);
    // Exactly at the limits (counted in characters), and a rating alone or a comment alone, are kept.
    let (s, _) = kept(s, ANNA, T, FeedbackOp::Message { kind: FeedbackKind::Feature, text: long(MAX_TEXT), about: Some(about(long(MAX_QUESTION), long(MAX_TEXT))) });
    let (s, _) = kept(s, ANNA, T, note(&long(MAX_QUESTION), Some(3), ""));
    let (s, _) = kept(s, ANNA, T, note("q", None, &long(MAX_TEXT)));
    assert_eq!(s.count(), 3);
}
