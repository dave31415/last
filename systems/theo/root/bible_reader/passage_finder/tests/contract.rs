use c_bible_reader__passage_finder::{step, In, Out, State, DEFAULT_LIMIT, INSTRUCTIONS};
use shared::*;

const T: u64 = 1_800_000_000;
const NOT_FOUND: &str = "Couldn't find a passage for \u{201c}the prodigal son\u{201d}. Try a reference such as John 3:16.";

/// Stands in for the library: the two passages it understands, however they are typed.
struct Bible;
impl Library for Bible {
    fn understand(&self, typed: &str) -> Option<Reference> {
        match typed {
            "Luke 15:11-32" | "luke 15.11-32" => Some(Reference { book: "Luke".into(), from: (15, 11), to: (15, 32), written: "Luke 15:11–32".into() }),
            "1 Corinthians 13" => Some(Reference { book: "1 Corinthians".into(), from: (13, 0), to: (13, 0), written: "1 Corinthians 13".into() }),
            _ => None,
        }
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn bob() -> Reader { Reader { id: 2, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

fn find(id: u64, now: u64, reader: Reader, description: &str) -> In {
    In::Requests(FindPassageRequest { id, now, reader, op: FindPassageOp::Find { description: description.into() } })
}
fn set_limit(state: State, reader: Reader, limit: i64) -> (State, Result<Answer, String>) {
    let (state, out) = step(state, In::Requests(FindPassageRequest { id: 77, now: T, reader, op: FindPassageOp::SetDailyLimit(limit) }), &Bible);
    (state, reply(&out).result.clone())
}
fn reply(out: &[Out]) -> &Reply {
    match out { [Out::RequestsReply(r)] => r, other => panic!("expected one reply, got {other:?}") }
}
fn asked(out: &[Out]) -> &WritingRequest {
    match out { [Out::Writing(w)] => w, other => panic!("expected one request to writing, got {other:?}") }
}
fn wrote(id: u64, text: &str) -> In {
    In::WritingReply(WritingResult { id, result: Ok(Written { text: text.into(), cost_micros: 300, model: "small".into() }) })
}
/// A whole find: the request, and the model's reply to it. Err if refused before the model is asked.
fn found(state: State, id: u64, now: u64, reader: Reader, model_says: &str) -> (State, Result<Answer, String>) {
    let (state, out) = step(state, find(id, now, reader, "the prodigal son"), &Bible);
    if let [Out::RequestsReply(r)] = &out[..] {
        return (state, r.result.clone());
    }
    let ask = asked(&out).id;
    let (state, out) = step(state, wrote(ask, model_says), &Bible);
    assert_eq!(reply(&out).id, id);
    (state, reply(&out).result.clone())
}

#[test]
fn only_real_passages() {
    // The model is asked once, with the description and for this reader.
    let (state, out) = step(State::default(), find(5, T, ann(), "  the   prodigal son "), &Bible);
    let ask = asked(&out).clone();
    assert_eq!((ask.now, ask.reader, ask.kind), (T, Some(1), WritingKind::FindPassage));
    assert_eq!((ask.instructions.as_str(), ask.passages.as_str()), (INSTRUCTIONS, "the prodigal son"));
    // A real passage is passed on, as it is properly written.
    let (state, out) = step(state, wrote(ask.id, " \"luke 15.11-32\".\n"), &Bible);
    assert_eq!(*reply(&out), Reply { id: 5, result: Ok(Answer::Study(StudyAnswer::Passage("Luke 15:11–32".into()))) });
    // A second reply to the same request is ignored.
    let (state, out) = step(state, wrote(ask.id, "1 Corinthians 13"), &Bible);
    assert!(out.is_empty());

    // Anything that is not a real passage is not: a book that does not exist, a chapter that
    // does not, chatter, nothing at all, or the model saying it found none.
    let mut state = state;
    for (n, says) in ["Hezekiah 3:16", "Luke 99", "I think you mean Luke 15:11-32", "", "NONE", "none."].into_iter().enumerate() {
        let (next, result) = found(state, 10 + n as u64, T, ann(), says);
        assert_eq!(result, Err(NOT_FOUND.to_string()), "the model said {says:?}");
        state = next;
    }
    // If the model could not be reached, the reader is told what writing said.
    let (state, out) = step(state, find(30, T, ann(), "the love chapter"), &Bible);
    let (_, out) = step(state, In::WritingReply(WritingResult { id: asked(&out).id, result: Err("The model is busy.".into()) }), &Bible);
    assert_eq!(*reply(&out), Reply { id: 30, result: Err("The model is busy.".into()) });
}

#[test]
fn daily_limit_is_enforced() {
    const REFUSED: &str = "That's as many passages as can be looked up by description today. References such as John 3:16 still work.";
    // The default is the original's 50, counted whether or not a passage was found.
    let mut state = State::default();
    for n in 0..DEFAULT_LIMIT as u64 {
        let (next, result) = found(state, n, T + n, ann(), if n % 2 == 0 { "Luke 15:11-32" } else { "NONE" });
        assert!(result != Err(REFUSED.to_string()));
        state = next;
    }
    assert_eq!(DEFAULT_LIMIT, 50);
    let (state, out) = step(state, find(100, T + 60, ann(), "the prodigal son"), &Bible);
    assert_eq!(*reply(&out), Reply { id: 100, result: Err(REFUSED.to_string()) }, "refused, and the model is not asked");
    // Another reader has their own count, and the owner has no limit.
    let (state, result) = found(state, 101, T + 60, bob(), "Luke 15:11-32");
    assert!(result.is_ok());

    // Only the owner sets the limit, within the original's range.
    let (state, result) = set_limit(state, ann(), 5);
    assert_eq!(result, Err("Only the owner can do that.".to_string()));
    let (state, result) = set_limit(state, owner(), 10_001);
    assert_eq!(result, Err("Bible-reader lookups a day must be between 0 and 10000.".to_string()));
    let (state, result) = set_limit(state, owner(), 2);
    assert_eq!(result, Ok(Answer::Done));
    let (state, result) = found(state, 102, T + 70, bob(), "Luke 15:11-32");
    assert!(result.is_ok(), "bob's second of two");
    let (mut state, result) = found(state, 103, T + 80, bob(), "Luke 15:11-32");
    assert_eq!(result, Err(REFUSED.to_string()));
    for n in 0..5 {
        let (next, result) = found(state, 200 + n, T + 90, owner(), "Luke 15:11-32");
        assert!(result.is_ok(), "the owner has no limit");
        state = next;
    }
    // A day after bob's first, he may ask one more; a day after his second, another.
    let (state, result) = found(state, 104, T + 60 + DAY - 1, bob(), "Luke 15:11-32");
    assert_eq!(result, Err(REFUSED.to_string()));
    let (state, result) = found(state, 105, T + 60 + DAY, bob(), "Luke 15:11-32");
    assert!(result.is_ok());
    let (state, result) = found(state, 106, T + 60 + DAY + 1, bob(), "Luke 15:11-32");
    assert_eq!(result, Err(REFUSED.to_string()));
    // A limit of none refuses every reader.
    let (state, _) = set_limit(state, owner(), 0);
    let (_, result) = found(state, 107, T + 3 * DAY, ann(), "Luke 15:11-32");
    assert_eq!(result, Err(REFUSED.to_string()));
}

#[test]
fn descriptions_are_not_kept() {
    // While the model is asked, what was typed is held, because the reply may repeat it.
    let (state, out) = step(State::default(), find(1, T, ann(), "the prodigal son"), &Bible);
    let first = asked(&out).id;
    let (state, out) = step(state, find(2, T, bob(), "the love chapter"), &Bible);
    let second = asked(&out).id;
    assert_eq!(state.typed_kept(), ["the prodigal son", "the love chapter"]);
    // Once each reader has their reply, found or not or failed, nothing of it is left.
    let (state, _) = step(state, wrote(second, "NONE"), &Bible);
    assert_eq!(state.typed_kept(), ["the prodigal son"]);
    let (state, _) = step(state, wrote(first, "Luke 15:11-32"), &Bible);
    assert!(state.typed_kept().is_empty());
    let (state, out) = step(state, find(3, T, ann(), "the love chapter"), &Bible);
    let (state, _) = step(state, In::WritingReply(WritingResult { id: asked(&out).id, result: Err("The model is busy.".into()) }), &Bible);
    assert!(state.typed_kept().is_empty());
    // A request refused at once holds nothing either.
    let (state, _) = set_limit(state, owner(), 0);
    let (state, out) = step(state, find(4, T, ann(), "the prodigal son"), &Bible);
    assert!(reply(&out).result.is_err());
    assert!(state.typed_kept().is_empty());
}

#[test]
fn the_limit_read_is_the_one_enforced() {
    let read = |state, reader| {
        let (state, out) = step(state, In::Requests(FindPassageRequest { id: 78, now: T, reader, op: FindPassageOp::DailyLimit }), &Bible);
        (state, reply(&out).result.clone())
    };
    // Unset: the original's default, key, words and range.
    let (state, result) = read(State::default(), owner());
    let Ok(Answer::Limit(l)) = result else { panic!("{result:?}") };
    assert_eq!((l.key.as_str(), l.label.as_str(), l.value, l.default, l.min, l.max), ("lookups_per_day", "Bible-reader lookups a day", 50, 50, 0, 10_000));
    assert!(l.help.starts_with("Passages found from a description"));
    // The owner's only, as setting it is.
    let (state, result) = read(state, ann());
    assert_eq!(result, Err("Only the owner can do that.".to_string()));
    // Out of range either way, in the original's words, and nothing changes.
    let (state, result) = set_limit(state, owner(), -1);
    assert_eq!(result, Err("Bible-reader lookups a day must be between 0 and 10000.".to_string()));
    // Set to one: one is read back, and one is what a reader is allowed.
    let (state, _) = set_limit(state, owner(), 1);
    let (state, result) = read(state, owner());
    assert!(matches!(result, Ok(Answer::Limit(LimitValue { value: 1, .. }))), "{result:?}");
    let (state, first) = found(state, 1, T, ann(), "Luke 15:11-32");
    assert!(first.is_ok());
    let (_, second) = found(state, 2, T + 1, ann(), "Luke 15:11-32");
    assert!(second.is_err());
}
