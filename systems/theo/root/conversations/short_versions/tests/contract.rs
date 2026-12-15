use c_conversations__short_versions::{instructions_for, step, unknown_citations, In, Out, State, INSTRUCTIONS};
use shared::{Answer, Reader, Reply, ShortVersion, SummaryAnswer, SummaryRequest, UsageReport, WritingKind, WritingRequest, WritingResult, Written};

const ANSWER: &str = "Adoption is an act of God's free grace [WSC Q. 34]. Hodge agrees [Hodge,\n ST 3:118].";

fn request(id: u64, answer: &str, kept_with: Option<(&str, &str)>) -> In {
    In::Requests(SummaryRequest {
        id,
        now: 1000 + id,
        reader: Reader { id: 7, owner: false },
        answer: answer.to_string(),
        audience: "child".to_string(),
        kept_with: kept_with.map(|(c, q)| (c.to_string(), q.to_string())),
    })
}

/// Sends a request and returns the one request made of the model.
fn asked(state: State, msg: In) -> (State, WritingRequest) {
    let (state, out) = step(state, msg);
    match out.as_slice() {
        [Out::Summarizer(w)] => (state, w.clone()),
        other => panic!("expected one request to the model, got {other:?}"),
    }
}

fn written(id: u64, text: &str, cost_micros: u64) -> In {
    In::SummarizerReply(WritingResult { id, result: Ok(Written { text: text.to_string(), cost_micros, model: "small".to_string() }) })
}

fn summary(out: &[Out]) -> (u64, SummaryAnswer) {
    match out.iter().find_map(|o| if let Out::RequestsReply(r) = o { Some(r.clone()) } else { None }) {
        Some(Reply { id, result: Ok(Answer::Summary(s)) }) => (id, s),
        other => panic!("expected a short version, got {other:?}"),
    }
}

#[test]
fn unknown_citations_are_reported() {
    let (state, ask) = asked(State::default(), request(1, ANSWER, None));
    // One citation as in the original (spacing aside), one invented, and one too short to be a citation.
    let short = "  God adopts us freely [WSC Q. 34], says Hodge [Hodge, ST 3:118]; see also [Calvin, Inst. 3.1] [1].\n";
    let (state, out) = step(state, written(ask.id, short, 5));
    let (id, s) = summary(&out);
    assert_eq!(id, 1);
    assert_eq!(s.text, short.trim());
    assert_eq!(s.unknown_citations, vec!["[Calvin, Inst. 3.1]".to_string()]);
    assert_eq!(state.waiting(), 0);

    // Nothing unknown: nothing reported.
    let (state, ask) = asked(state, request(2, ANSWER, None));
    let (_, out) = step(state, written(ask.id, "Grace [WSC Q. 34].", 5));
    assert!(summary(&out).1.unknown_citations.is_empty());

    assert_eq!(unknown_citations("[ab] [a] [[cd]] [x\ny]", "[cd] [x  y]"), vec!["[ab]".to_string()]);
    let long = format!("[{}]", "a".repeat(121));
    assert!(unknown_citations(&long, "").is_empty());
    assert_eq!(unknown_citations(&format!("[{}]", "a".repeat(120)), "").len(), 1);
}

#[test]
fn cost_is_reported_once() {
    let (state, ask) = asked(State::default(), request(1, ANSWER, Some(("conv", "What is adoption?"))));
    assert_eq!(ask.reader, Some(7));
    assert_eq!(ask.kind, WritingKind::ShortVersion);
    assert_eq!(ask.passages, ANSWER);
    assert_eq!(ask.now, 1001);
    assert_eq!(ask.instructions, format!("{INSTRUCTIONS}\n- Write for a child: short sentences and everyday words."));
    assert_eq!(instructions_for("student"), INSTRUCTIONS);

    let (state, out) = step(state, written(ask.id, "Short.", 4200));
    let reports: Vec<&UsageReport> = out.iter().filter_map(|o| if let Out::Usage(u) = o { Some(u) } else { None }).collect();
    assert_eq!(reports, vec![&UsageReport { at: 1001, reader: Some(7), kind: WritingKind::ShortVersion, cost_micros: 4200 }]);

    // The same result arriving again is not reported again, nor answered again.
    let (state, out) = step(state, written(ask.id, "Short.", 4200));
    assert!(out.is_empty());

    // A failure is answered with its sentence and nothing is reported or kept.
    let (state, ask) = asked(state, request(2, ANSWER, Some(("conv", "What is adoption?"))));
    let (state, out) = step(state, In::SummarizerReply(WritingResult { id: ask.id, result: Err("The model is unavailable.".to_string()) }));
    match out.as_slice() {
        [Out::RequestsReply(Reply { id: 2, result: Err(why) })] => assert_eq!(why, "The model is unavailable."),
        other => panic!("{other:?}"),
    }
    assert_eq!(state.waiting(), 0);
}

#[test]
fn kept_only_when_the_answer_is_named() {
    let kept = |out: &[Out]| -> Vec<ShortVersion> { out.iter().filter_map(|o| if let Out::Kept(k) = o { Some(k.clone()) } else { None }).collect() };

    let (state, ask) = asked(State::default(), request(1, ANSWER, None));
    let (state, out) = step(state, written(ask.id, "Short [Nowhere 1].", 1));
    assert!(kept(&out).is_empty());

    let (state, ask) = asked(state, request(2, ANSWER, Some(("conv", " What is adoption? "))));
    let (state, out) = step(state, written(ask.id, "Short [Nowhere 1].", 1));
    assert_eq!(kept(&out), vec![ShortVersion {
        reader: 7,
        conversation: "conv".to_string(),
        question: "What is adoption?".to_string(),
        text: "Short [Nowhere 1].".to_string(),
        unknown_citations: vec!["[Nowhere 1]".to_string()],
    }]);

    // An empty short version is answered and its cost reported, but not kept.
    let (state, ask) = asked(state, request(3, ANSWER, Some(("conv", "What is adoption?"))));
    let (_, out) = step(state, written(ask.id, "  ", 1));
    assert_eq!(summary(&out).1.text, "");
    assert_eq!(out.iter().filter(|o| matches!(o, Out::Usage(_))).count(), 1);
    assert!(kept(&out).is_empty());
}

#[test]
fn nothing_to_shorten_is_refused() {
    for empty in ["", "  \n\t"] {
        let (state, out) = step(State::default(), request(9, empty, Some(("conv", "Q"))));
        match out.as_slice() {
            [Out::RequestsReply(Reply { id: 9, result: Err(why) })] => assert_eq!(why, "Nothing to summarize"),
            other => panic!("{other:?}"),
        }
        assert_eq!(state.waiting(), 0);
    }
}

#[test]
fn replies_in_any_order_go_to_their_own_requests() {
    let (state, a) = asked(State::default(), request(1, "First [A 1].", None));
    let (state, b) = asked(state, request(2, "Second [B 2].", None));
    assert_ne!(a.id, b.id);
    let (state, out) = step(state, written(b.id, "[B 2] [A 1]", 1));
    assert_eq!(summary(&out), (2, SummaryAnswer { text: "[B 2] [A 1]".to_string(), unknown_citations: vec!["[A 1]".to_string()] }));
    let (_, out) = step(state, written(a.id, "[A 1]", 1));
    assert_eq!(summary(&out).0, 1);
}
