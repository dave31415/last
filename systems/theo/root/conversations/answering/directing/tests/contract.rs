use c_conversations__answering__directing::{step, text, In, Out, State};
use shared::*;

const T: u64 = 1_800_000_000;

/// Stands in for the library: two passages it knows, by citation and by source line.
struct Shelf;
impl Library for Shelf {
    fn citation(&self, place: &str) -> Option<String> {
        (place == "inst.3.11.2").then(|| "Calvin, Institutes 3.11.2".to_string())
    }
    fn source_line(&self, place: &str) -> Option<String> {
        match place {
            "inst.3.11.2" => Some("John Calvin, *Institutes* 3.11.2 — “Justification defined”".to_string()),
            "wcf.11.1" => Some("Westminster Confession 11.1".to_string()),
            _ => None,
        }
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }

fn ask(kind: AskKind, step: Option<(u32, u32)>) -> In {
    In::Orders(AgentOrder::Ask { now: T, chat: "c".into(), conversation: "c".into(), continues: false, reader: ann(), settings: Settings::default(), question: "What is justification?".into(), kind, step })
}
fn says(ms: u64, report: AgentReport) -> In {
    In::AgentEvents(AgentEvent { chat: "c".into(), now_ms: T * 1000 + ms, report })
}
fn finished(ms: u64, error: Option<&str>) -> In {
    says(ms, AgentReport::Finished { cost_micros: Some(90_000), model_ms: Some(4_000), steps: 3, reused: Reused::None, error: error.map(String::from) })
}
/// Stands in for briefing: says what it was asked, so the tests can see it was asked.
fn briefed(r: &BriefingRequest) -> BriefingReply {
    let answer = match &r.op {
        BriefingOp::Brief { .. } => Briefed::Told(format!("told for {}", if r.reader.owner { "the owner" } else { "a reader" })),
        BriefingOp::Lookup { lookup, command } => Briefed::Found { lookup: *lookup, text: format!("found for reader {}: {command}", r.reader.id), note: command.starts_with("log-improvement").then(|| "an entry\n".to_string()) },
    };
    BriefingReply { id: r.id, chat: r.chat.clone(), answer }
}
/// Deliver the messages in turn; each request to briefing is answered before the next message.
fn run(state: State, msgs: Vec<In>) -> (State, Vec<Out>) {
    msgs.into_iter().fold((state, vec![]), |(mut s, mut all), m| {
        let mut todo = vec![m];
        while let Some(m) = todo.pop() {
            let (next, out) = step(s, m, &Shelf);
            s = next;
            for o in out {
                if let Out::Briefing(r) = &o { todo.push(In::BriefingReply(briefed(r))); }
                all.push(o);
            }
        }
        (s, all)
    })
}
fn pieces(out: &[Out]) -> Vec<&Piece> { out.iter().filter_map(|o| if let Out::Pieces(p) = o { Some(p) } else { None }).collect() }
fn closings(out: &[Out]) -> Vec<&Closing> { pieces(out).into_iter().filter_map(|p| if let PieceKind::Closed(c) = &p.what { Some(c) } else { None }).collect() }
fn kept(out: &[Out]) -> Vec<&FinishedAnswer> { out.iter().filter_map(|o| if let Out::Finished(f) = o { Some(f) } else { None }).collect() }
fn ended(out: &[Out]) -> Vec<&AnswerEnded> { out.iter().filter_map(|o| if let Out::Ended(e) = o { Some(e) } else { None }).collect() }
fn commands(out: &[Out]) -> Vec<&AgentCommand> { out.iter().filter_map(|o| if let Out::AgentCommands(c) = o { Some(c) } else { None }).collect() }

/// An ordinary answer: a progress note, a reading, the citing, then the answer itself.
fn answer() -> Vec<In> {
    vec![
        ask(AskKind::Answer, None),
        says(900, AgentReport::Words("Let me look.".into())),
        says(1_000, AgentReport::Said("Let me look.".into())),
        says(1_100, AgentReport::LookupBegun { lookup: 1, command: "uv run st read inst.3.11.2 2>&1 | head -40".into() }),
        says(1_600, AgentReport::LookupDone { lookup: 1, output: "To be justified...".into() }),
        says(1_700, AgentReport::LookupBegun { lookup: 2, command: "uv run st sources inst.3.11.2 wcf.11.1".into() }),
        says(1_900, AgentReport::LookupDone { lookup: 2, output: "- John Calvin...".into() }),
        says(2_000, AgentReport::Words("Justification is".into())),
        says(5_000, AgentReport::Said("Justification is by faith.\n\n**Sources**\n- John Calvin, Institutes 3.11.2 - \"Justification defined\"\n- Westminster Confession 11.1\n- A book the library lacks".into())),
    ]
}

#[test]
fn every_answer_ends_once() {
    for (ending, want) in [
        (vec![finished(6_000, None)], Outcome::Finished),
        (vec![finished(6_000, Some("the model failed"))], Outcome::Failed("the model failed".into())),
        (vec![In::Orders(AgentOrder::Stop { chat: "c".into() }), finished(6_000, None)], Outcome::Stopped),
    ] {
        let mut msgs = answer();
        msgs.extend(ending);
        msgs.push(finished(7_000, None)); // a second "finished" from the agent changes nothing
        msgs.push(says(7_100, AgentReport::Words("late".into())));
        let (state, out) = run(State::default(), msgs);
        let closing = closings(&out);
        assert_eq!(closing.len(), 1);
        assert_eq!(closing[0].outcome, want);
        assert!(matches!(pieces(&out).last().unwrap().what, PieceKind::Closed(_)), "nothing follows the closing piece");
        assert_eq!(ended(&out).len(), 1, "questions is told exactly once");
        assert_eq!(state.in_progress(), 0);
    }
    // An answer with no words at all still ends, as empty.
    let (_, out) = run(State::default(), vec![ask(AskKind::Answer, None), finished(500, None)]);
    assert_eq!(closings(&out)[0].outcome, Outcome::Empty);
    // And if a question is ever ordered in a chat that is still answering, the first answer ends too.
    let (state, out) = run(State::default(), vec![ask(AskKind::Answer, None), ask(AskKind::Answer, None)]);
    assert_eq!((closings(&out).len(), ended(&out).len(), state.in_progress()), (1, 1, 1));
}

#[test]
fn finished_answers_are_handed_on_once() {
    let mut msgs = answer();
    msgs.push(finished(6_000, None));
    let (_, out) = run(State::default(), msgs);
    let keep = kept(&out);
    assert_eq!(keep.len(), 1);
    let f = keep[0];
    assert_eq!((f.reader, f.conversation.as_str(), f.question.as_str(), f.kind, f.asked_at), (1, "c", "What is justification?", AskKind::Answer, T));
    assert_eq!((f.cost_micros, &f.outcome, f.lookups.len()), (Some(90_000), &Outcome::Finished, 2));
    assert_eq!(f.timing, Timing { total_ms: 6_000, start_ms: 900, model_ms: Some(4_000), lookups_ms: 700, steps: 3, lookups: 2 });
    assert_eq!(f.read, vec![PassageRead { place: "inst.3.11.2".into(), citation: "John Calvin, *Institutes* 3.11.2 — “Justification defined”".into() }]);
    // Failed and stopped answers are handed on as well, and one made wholly from kept answers costs nothing.
    let (_, out) = run(State::default(), vec![ask(AskKind::Answer, None), finished(100, Some("boom"))]);
    assert_eq!(kept(&out).len(), 1);
    let reused = says(100, AgentReport::Finished { cost_micros: Some(90_000), model_ms: None, steps: 1, reused: Reused::All, error: None });
    let (_, out) = run(State::default(), vec![ask(AskKind::Answer, None), reused]);
    assert_eq!((kept(&out)[0].cost_micros, ended(&out)[0].cost_micros), (Some(0), Some(0)));
}

#[test]
fn progress_notes_are_not_the_answer() {
    let mut msgs = answer();
    msgs.push(finished(6_000, None));
    let (_, out) = run(State::default(), msgs);
    assert!(!kept(&out)[0].answer.contains("Let me look"), "{}", kept(&out)[0].answer);
    assert!(kept(&out)[0].answer.starts_with("Justification is by faith."));
    // The reader saw the note as it was written, and was then told to start the text again.
    let shown: Vec<&PieceKind> = pieces(&out).iter().map(|p| &p.what).collect();
    assert_eq!(shown[0], &PieceKind::Words("Let me look.".into()));
    assert_eq!(shown[1], &PieceKind::StartAgain);
    assert_eq!(shown[2], &PieceKind::Lookup(Lookup { label: "Reading Calvin, Institutes 3.11.2".into(), detail: "uv run st read inst.3.11.2 2>&1 | head -40".into() }));
    assert_eq!(shown[3], &PieceKind::Found("To be justified...".into()));
    assert!(pieces(&out)[0].first && pieces(&out)[1..].iter().all(|p| !p.first), "only the first piece of an answer is marked first");
}

#[test]
fn sources_are_linked() {
    let mut msgs = answer();
    msgs.push(finished(6_000, None));
    let (_, out) = run(State::default(), msgs);
    let answer = &closings(&out)[0].answer;
    // Retyped with straight quotes, a hyphen and no stars, it is still recognised.
    assert!(answer.contains("- [John Calvin, Institutes 3.11.2 - \"Justification defined\"](#node:inst.3.11.2)"), "{answer}");
    assert!(answer.contains("- [Westminster Confession 11.1](#node:wcf.11.1)"), "{answer}");
    assert!(answer.contains("\n- A book the library lacks"), "a source the agent did not look up is left as it is");
    assert_eq!(&kept(&out)[0].answer, answer, "what is kept is what the reader was shown");
}

#[test]
fn a_failed_reading_is_not_a_passage_read() {
    // The library has a source line for both places, but the agent's reader was not given the second.
    let msgs = vec![
        ask(AskKind::Answer, None),
        says(1_000, AgentReport::LookupBegun { lookup: 1, command: "st read inst.3.11.2".into() }),
        says(1_100, AgentReport::LookupDone { lookup: 1, output: "To be justified...".into() }),
        says(1_200, AgentReport::LookupBegun { lookup: 2, command: "st read wcf.11.1".into() }),
        says(1_300, AgentReport::LookupDone { lookup: 2, output: "Error: No such node: wcf.11.1\n".into() }),
        says(2_000, AgentReport::Said("Justification is by faith.".into())),
        finished(3_000, None),
    ];
    let (_, out) = run(State::default(), msgs);
    let read: Vec<&str> = closings(&out)[0].read.iter().map(|p| p.place.as_str()).collect();
    assert_eq!(read, ["inst.3.11.2"]);
    assert_eq!(kept(&out)[0].read, closings(&out)[0].read, "what is kept lists the same passages");
    // The same reading, when it worked, is listed.
    let outputs = |second: &str| vec![("st read inst.3.11.2".to_string(), "To be justified...".to_string()), ("st read wcf.11.1".to_string(), second.to_string())];
    let commands = vec!["st read inst.3.11.2".to_string(), "st read wcf.11.1".to_string()];
    assert_eq!(text::passages_read(&commands, &outputs("# Chapter 11")), ["inst.3.11.2", "wcf.11.1"]);
    assert_eq!(text::passages_read(&commands, &outputs("Error: No such node: wcf.11.1\n")), ["inst.3.11.2"]);
}

#[test]
fn stopped_is_not_failed() {
    let mut msgs = answer();
    msgs.push(In::Orders(AgentOrder::Stop { chat: "c".into() }));
    msgs.push(finished(6_000, None));
    let (_, out) = run(State::default(), msgs);
    assert!(commands(&out).iter().any(|c| matches!(c, AgentCommand::Stop { chat } if chat == "c")));
    assert_eq!((&closings(&out)[0].outcome, &kept(&out)[0].outcome, &ended(&out)[0].outcome), (&Outcome::Stopped, &Outcome::Stopped, &Outcome::Stopped));
}

#[test]
fn a_restoring_question_shows_a_note_and_the_fresh_answer_carries_on() {
    let quiet = vec![
        ask(AskKind::Restore, Some((1, 2))),
        says(500, AgentReport::Words("Earlier answer".into())),
        says(600, AgentReport::LookupBegun { lookup: 1, command: "uv run st search grace".into() }),
        says(700, AgentReport::LookupDone { lookup: 1, output: "hits".into() }),
        says(800, AgentReport::Said("Earlier answer.".into())),
        finished(900, None),
    ];
    let (state, out) = run(State::default(), quiet);
    let shown = pieces(&out);
    assert_eq!(shown.len(), 1, "only the note: {shown:?}");
    assert_eq!((&shown[0].what, shown[0].first), (&PieceKind::Lookup(Lookup { label: "Restoring the conversation (1 of 2)".into(), detail: "What is justification?".into() }), true));
    assert_eq!((kept(&out).len(), ended(&out).len()), (1, 1), "it is still kept, and questions still hears it ended");
    // The fresh answer that follows is part of the same run of pieces for the browser.
    let (_, out) = run(state, vec![ask(AskKind::Fresh, None), says(1_000, AgentReport::Words("New".into())), says(1_100, AgentReport::Said("New.".into())), finished(1_200, None)]);
    assert!(pieces(&out).iter().all(|p| !p.first));
    assert!(matches!(commands(&out)[0], AgentCommand::Ask { fresh: true, .. }));
    assert_eq!(closings(&out).len(), 1);
}

#[test]
fn a_restore_that_is_stopped_or_fails_tells_the_reader() {
    let stopped = vec![ask(AskKind::Restore, Some((1, 2))), In::Orders(AgentOrder::Stop { chat: "c".into() }), finished(900, None)];
    let (_, out) = run(State::default(), stopped);
    assert_eq!(closings(&out)[0].outcome, Outcome::Failed("Stopped before the answer was refreshed.".into()));
    assert_eq!(ended(&out)[0].outcome, Outcome::Stopped, "questions is told what really happened");
    let (_, out) = run(State::default(), vec![ask(AskKind::Restore, Some((1, 2))), finished(900, Some("boom"))]);
    assert_eq!(closings(&out)[0].outcome, Outcome::Failed("RuntimeError: while restoring the conversation: boom".into()));
}

#[test]
fn going_deeper_asks_the_agent_at_length_but_keeps_the_readers_question() {
    let (_, out) = run(State::default(), vec![ask(AskKind::Deeper, None), says(100, AgentReport::Said("At length.".into())), finished(200, None)]);
    assert!(matches!(commands(&out)[0], AgentCommand::Ask { question, .. } if question.starts_with("Go deeper on my question: \"What is justification?\"")));
    assert_eq!((kept(&out)[0].question.as_str(), kept(&out)[0].kind), ("What is justification?", AskKind::Deeper));
}

#[test]
fn sleep_and_forget_are_passed_to_the_agent() {
    let (_, out) = run(State::default(), vec![In::Orders(AgentOrder::Sleep { chat: "c".into() }), In::Orders(AgentOrder::Forget { conversation: "k".into() })]);
    assert_eq!(commands(&out), [&AgentCommand::Sleep { chat: "c".into() }, &AgentCommand::Forget { conversation: "k".into() }]);
}

#[test]
fn lookups_are_labelled_as_the_original_does() {
    let cite = |place: &str| (place == "wcf.11.1").then(|| "Westminster Confession 11.1".to_string());
    for (command, want) in [
        ("uv run st search \"union with Christ\" -k 5", "Searching “union with Christ”"),
        ("uv run st read wcf.11.1 && uv run st sources wcf.11.1", "Reading Westminster Confession 11.1"),
        ("uv run st read unknown.1", "Reading unknown.1"),
        ("uv run st toc -d 2 wcf.11.1", "Browsing the contents of Westminster Confession 11.1"),
        ("uv run st find 'effectual calling' --within wcf", "Looking for “effectual calling”"),
        ("uv run st verse Rom 8:28 2>/dev/null", "Looking up Rom"),
        ("uv run st sources wcf.11.1", "Listing the sources"),
        ("uv run st topic", "Listing the topics"),
        ("echo ----", "Looking something up"),
    ] {
        assert_eq!(text::label(command, &cite), want, "{command}");
    }
}

#[test]
fn every_command_has_a_label_of_its_own() {
    let cite = |place: &str| (place == "wcf.11.1").then(|| "Westminster Confession 11.1".to_string());
    let labels: Vec<(&str, &str)> = vec![
        ("st search grace --keyword", "Searching “grace”"),
        ("st topic justification -k 2", "Looking up the topic “justification”"),
        ("st topic", "Listing the topics"),
        ("st works", "Checking the library"),
        ("st toc wcf.11.1", "Browsing the contents of Westminster Confession 11.1"),
        ("st read wcf.11.1 -m 400", "Reading Westminster Confession 11.1"),
        ("st find \"alone instrument\" -i wcf.11 -n 3", "Looking for “alone instrument”"),
        ("st near wcf.11.1", "Looking near Westminster Confession 11.1"),
        ("st sources wcf.11.1 wcf.11.2", "Listing the sources"),
        ("st cite wcf.11.1", "Checking a citation"),
        ("st term", "Listing the glossary"),
        ("st term supralapsarian", "Looking up the term “supralapsarian”"),
        ("st verse \"Rom 8:28\" -v bsb", "Looking up Rom 8:28"),
        ("st commentary \"Rom 8:28\" -k 1", "Finding commentary on Rom 8:28"),
        ("st cited \"Rom 8:28\" --kind proof", "Finding where the books cite Rom 8:28"),
        ("st proofs wcf.11.1 --refs-only", "Looking up the proof texts of Westminster Confession 11.1"),
        ("st intros Romans", "Finding introductions to Romans"),
        ("st bible-search \"living water\"", "Searching the Bible for “living water”"),
        ("st bibles", "Listing the Bibles"),
        ("st places \"Acts 16\"", "Finding the places named in Acts 16"),
        ("st place philippi --page", "Looking up the place philippi"),
        ("st people \"Genesis 25\"", "Finding the people named in Genesis 25"),
        ("st person Abraham", "Looking up the person Abraham"),
        ("st events -k church 1500..1650", "Finding the events of 1500..1650"),
        ("st event council-of-nicaea", "Looking up the event council-of-nicaea"),
        ("st xref \"Rom 8:28\"", "Finding cross-references for Rom 8:28"),
        ("st harmony wcf.11.1 lbcf.11.1", "Comparing the confessions"),
        ("st log-improvement --kind tool-gap --what \"x\" --suggestion \"y\" --evidence \"z\"", "Noting something for the developers"),
        ("skill research-question", "Doing a thorough lookup across the library"),
    ];
    // Each has words of its own: none is the vague one, and no two commands share theirs.
    let mut seen: Vec<(&str, String)> = Vec::new();
    for (command, want) in &labels {
        let label = text::label(command, &cite);
        assert_eq!(&label, want, "{command}");
        assert!(!label.starts_with("Looking something up"), "{command}");
        let name = command.split(' ').nth(1).unwrap();
        let verb: String = label.split([' ', '“']).take(3).collect::<Vec<_>>().join(" ");
        assert!(!seen.iter().any(|(other, v)| *other != name && *v == label && *v == verb), "{command}");
        seen.push((name, label));
    }
    // A command this Theo does not know is still shown, vaguely.
    assert_eq!(text::label("st frobnicate x", &cite), "Looking something up x");
}

#[test]
fn the_agent_is_asked_only_once_briefed() {
    // The order alone asks briefing, not the agent.
    let (state, out) = step(State::default(), ask(AskKind::Answer, None), &Shelf);
    assert!(commands(&out).is_empty());
    let asked: Vec<&BriefingRequest> = out.iter().filter_map(|o| if let Out::Briefing(r) = o { Some(r) } else { None }).collect();
    assert_eq!(asked, [&BriefingRequest { id: 0, now: T, chat: "c".into(), reader: ann(), op: BriefingOp::Brief { settings: Settings::default() } }]);
    // Briefing's words go to the agent as they are, with the question.
    let (state, out) = step(state, In::BriefingReply(BriefingReply { id: 0, chat: "c".into(), answer: Briefed::Told("Write for a child.".into()) }), &Shelf);
    assert_eq!(commands(&out), [&AgentCommand::Ask { chat: "c".into(), conversation: "c".into(), continues: false, reader: ann(), settings: Settings::default(), question: "What is justification?".into(), fresh: false, told: "Write for a child.".into() }]);
    // Said twice, it is asked once; said for a chat with no question, nothing is asked.
    let (state, out) = step(state, In::BriefingReply(BriefingReply { id: 0, chat: "c".into(), answer: Briefed::Told("Again.".into()) }), &Shelf);
    assert!(out.is_empty());
    let (_, out) = step(state, In::BriefingReply(BriefingReply { id: 0, chat: "other".into(), answer: Briefed::Told("x".into()) }), &Shelf);
    assert!(out.is_empty());
}

#[test]
fn every_lookup_asked_for_is_answered() {
    let asks = |chat: &str, lookup: u64, command: &str| In::AgentEvents(AgentEvent { chat: chat.into(), now_ms: T * 1000 + 500, report: AgentReport::Asks { lookup, command: command.into() } });
    let (_, out) = run(State::default(), vec![ask(AskKind::Answer, None), asks("c", 4, "read wcf.11.1"), asks("c", 5, "log-improvement --kind tool-gap --what x"), asks("nobody", 6, "read wcf.11.1")]);
    let requests: Vec<&BriefingRequest> = out.iter().filter_map(|o| if let Out::Briefing(r) = o { Some(r) } else { None }).collect();
    // Briefing is told whose chat it is: that is what it decides by.
    assert_eq!(requests[1], &BriefingRequest { id: 4, now: T, chat: "c".into(), reader: ann(), op: BriefingOp::Lookup { lookup: 4, command: "read wcf.11.1".into() } });
    assert_eq!(requests.len(), 3, "a lookup in a chat with no answer under way is not looked up");
    assert_eq!(commands(&out)[1..], [
        &AgentCommand::Found { chat: "c".into(), lookup: 4, text: "found for reader 1: read wcf.11.1".into() },
        &AgentCommand::NoteForDevelopers { entry: "an entry\n".into() },
        &AgentCommand::Found { chat: "c".into(), lookup: 5, text: "found for reader 1: log-improvement --kind tool-gap --what x".into() },
        &AgentCommand::Found { chat: "nobody".into(), lookup: 6, text: "Error: No answer is being written in this chat, so nothing was looked up.\n".into() },
    ]);
    // Asking for a lookup shows the reader nothing by itself: the note comes from the agent's own report of it.
    assert!(pieces(&out).is_empty());
}

#[test]
fn a_find_counts_as_read_only_where_the_answer_cited_it() {
    let commands = vec!["uv run st find 'justified' --within inst".to_string(), "uv run st sources inst.3.11.2".to_string()];
    let outputs = vec![(commands[0].clone(), "- `inst.3.11.2.4` — to be justified\n- `inst.4.1.1` — elsewhere\n".to_string())];
    assert_eq!(text::passages_read(&commands, &outputs), ["inst.3.11.2.4"]);
    assert_eq!(text::covered(&[(0, 500), (200, 700), (900, 1_000)]), 800);
}
