use c_bible_reader__writing::{step, Caller, In, Out, State};
use shared::{UsageReport, WritingKind, WritingRequest, WritingResult, Written};

fn request(id: u64, now: u64, reader: Option<u64>, kind: WritingKind) -> WritingRequest {
    WritingRequest { id, now, reader, kind, instructions: "Explain plainly.".to_string(), passages: "In the beginning".to_string() }
}

fn written(text: &str, cost_micros: u64) -> Result<Written, String> {
    Ok(Written { text: text.to_string(), cost_micros, model: "small".to_string() })
}

/// Sends a request and returns the id the model was asked with.
fn ask(state: State, caller: Caller, req: WritingRequest) -> (State, u64) {
    let (state, out) = step(state, In::Pieces(caller, req.clone()));
    match &out[..] {
        [Out::Writer(sent)] => {
            assert_eq!(WritingRequest { id: req.id, ..sent.clone() }, req, "only the id may change on the way to the model");
            (state, sent.id)
        }
        other => panic!("expected one request to the model, got {other:?}"),
    }
}

fn usage(out: &[Out]) -> Vec<UsageReport> {
    out.iter().filter_map(|o| if let Out::Usage(u) = o { Some(u.clone()) } else { None }).collect()
}

fn replies(out: &[Out]) -> Vec<(Caller, WritingResult)> {
    out.iter().filter_map(|o| if let Out::PiecesReply(c, r) = o { Some((*c, r.clone())) } else { None }).collect()
}

#[test]
fn cost_is_reported_once() {
    let (state, a) = ask(State::default(), Caller(0), request(7, 1000, Some(42), WritingKind::Explanation));
    // Asking costs nothing yet; a piece written ahead of time by the owner has no reader.
    let (state, b) = ask(state, Caller(1), request(7, 2000, None, WritingKind::Introduction));

    let (state, out) = step(state, In::WriterReply(WritingResult { id: a, result: written("It means this.", 350) }));
    assert_eq!(usage(&out), vec![UsageReport { at: 1000, reader: Some(42), kind: WritingKind::Explanation, cost_micros: 350 }]);

    let (state, out) = step(state, In::WriterReply(WritingResult { id: b, result: written("Genesis is", 9000) }));
    assert_eq!(usage(&out), vec![UsageReport { at: 2000, reader: None, kind: WritingKind::Introduction, cost_micros: 9000 }]);

    // The same result arriving again is not reported, or passed on, a second time.
    let (state, out) = step(state, In::WriterReply(WritingResult { id: a, result: written("It means this.", 350) }));
    assert!(out.is_empty());
    assert_eq!(state.waiting(), 0);
}

#[test]
fn results_go_back_to_the_asker() {
    // Two askers that happen to use the same id of their own.
    let (state, a) = ask(State::default(), Caller(0), request(5, 10, Some(1), WritingKind::ChapterSummary));
    let (state, b) = ask(state, Caller(3), request(5, 11, Some(2), WritingKind::FindPassage));
    assert_ne!(a, b, "the model must be able to tell the two apart");

    // The model answers out of order.
    let (state, out) = step(state, In::WriterReply(WritingResult { id: b, result: written("John 3", 20) }));
    assert_eq!(replies(&out), vec![(Caller(3), WritingResult { id: 5, result: written("John 3", 20) })]);

    let (state, out) = step(state, In::WriterReply(WritingResult { id: a, result: written("The commentators agree", 800) }));
    assert_eq!(replies(&out), vec![(Caller(0), WritingResult { id: 5, result: written("The commentators agree", 800) })]);

    // A result nobody asked for goes to nobody.
    let (state, out) = step(state, In::WriterReply(WritingResult { id: 999, result: written("stray", 1) }));
    assert!(out.is_empty());
    assert_eq!(state.waiting(), 0);
}

#[test]
fn failures_are_passed_back() {
    let (state, a) = ask(State::default(), Caller(2), request(31, 500, Some(42), WritingKind::Explanation));
    let failure: Result<Written, String> = Err("The model did not answer.".to_string());
    let (state, out) = step(state, In::WriterReply(WritingResult { id: a, result: failure.clone() }));
    assert_eq!(replies(&out), vec![(Caller(2), WritingResult { id: 31, result: failure })]);
    assert!(usage(&out).is_empty(), "a piece that fails costs the reader nothing");
    assert_eq!(out.len(), 1);
    assert_eq!(state.waiting(), 0);
}

#[test]
fn words_go_to_the_part_that_asked() {
    use shared::WritingWords;
    let words = |id: u64, text: &str| In::Words(WritingWords { id, text: text.to_string() });
    let (state, summary) = ask(State::default(), Caller(0), request(7, 1000, Some(42), WritingKind::ChapterSummary));
    let (state, explanation) = ask(state, Caller(1), request(7, 1000, Some(42), WritingKind::Explanation));
    let (state, intro) = ask(state, Caller(2), request(3, 1000, None, WritingKind::Introduction));
    // Each under the asker's own number (both are 7), and on the asker's own line.
    let (state, out) = step(state, words(summary, "Paul "));
    assert!(matches!(&out[..], [Out::SummaryWords(w)] if *w == WritingWords { id: 7, text: "Paul ".into() }), "{out:?}");
    let (state, out) = step(state, words(explanation, "It means"));
    assert!(matches!(&out[..], [Out::ExplanationWords(w)] if *w == WritingWords { id: 7, text: "It means".into() }), "{out:?}");
    // An introduction is not shown while it is written; words for nothing awaited go nowhere.
    let (state, out) = step(state, words(intro, "Romans is"));
    assert!(out.is_empty());
    let (state, out) = step(state, words(999, "?"));
    assert!(out.is_empty());
    // Words cost nothing and end nothing: the piece is still awaited, and words after its end are dropped.
    assert_eq!(state.waiting(), 3);
    let (state, _) = step(state, In::WriterReply(WritingResult { id: summary, result: written("Paul writes.", 10) }));
    let (_, out) = step(state, words(summary, "late"));
    assert!(out.is_empty());
}
