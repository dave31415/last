use c_conversations__answering__questions::{step, In, Out, State};
use shared::*;

fn reader(id: u64) -> Reader {
    Reader { id, owner: false }
}
fn ask(id: u64, who: u64, chat: &str, q: &str) -> In {
    In::Requests(AskRequest { id, now: 100, reader: reader(who), op: AskOp::Ask { chat: chat.into(), question: q.into() } })
}
fn owner(id: u64, now: u64, op: AskOp) -> In {
    In::Requests(AskRequest { id, now, reader: Reader { id: 1, owner: true }, op })
}
fn ended(chat: &str, who: u64, kind: AskKind, outcome: Outcome, cost: Option<u64>) -> In {
    In::Ended(AnswerEnded { chat: chat.into(), reader: who, at: 200, kind, outcome, cost_micros: cost, timing: took(), reused: Reused::Some })
}
fn took() -> Timing {
    Timing { total_ms: 61_000, start_ms: 900, model_ms: Some(40_000), lookups_ms: 12_000, steps: 5, lookups: 3 }
}
fn is_ending(out: &Out) -> bool {
    matches!(out, Out::Allowance(AllowanceRequest { op: AllowanceOp::Ended { .. }, .. }))
}
/// One step. The note to readers of how an answer ended is left out here: it has a clause and a
/// test of its own (`every_ending_is_reported`), and the other tests are about everything else.
/// Chats is first asked whether it would refuse; here it never would (that it is asked first has
/// a clause and a test of its own, `chats_refusals_come_first`).
fn run(state: State, msg: In) -> (State, Vec<Out>) {
    let (mut state, out) = step(state, msg);
    let mut all = Vec::new();
    for o in out {
        match o {
            Out::Chats(PutRequest { id, op: PutOp::Check(_), .. }) => {
                let (next, more) = run(state, In::ChatsReply(PutReply { id, result: Ok(Put::Free) }));
                state = next;
                all.extend(more);
            }
            o if !is_ending(&o) => all.push(o),
            _ => {}
        }
    }
    (state, all)
}
/// The one request to readers in `out`.
fn allowance(out: &[Out]) -> AllowanceRequest {
    let all: Vec<_> = out.iter().filter_map(|o| if let Out::Allowance(a) = o { Some(a.clone()) } else { None }).collect();
    assert_eq!(all.len(), 1, "{out:?}");
    all[0].clone()
}
fn chats(out: &[Out]) -> PutRequest {
    let all: Vec<_> = out.iter().filter_map(|o| if let Out::Chats(a) = o { Some(a.clone()) } else { None }).collect();
    assert_eq!(all.len(), 1, "{out:?}");
    all[0].clone()
}
fn reply(out: &[Out]) -> Reply {
    let all: Vec<_> = out.iter().filter_map(|o| if let Out::RequestsReply(a) = o { Some(a.clone()) } else { None }).collect();
    assert_eq!(all.len(), 1, "{out:?}");
    all[0].clone()
}
fn yes(id: u64) -> In {
    In::AllowanceReply(AllowanceReply { id, allowed: Ok(Some(3)) })
}
fn put_ok(id: u64, put: Put) -> In {
    In::ChatsReply(PutReply { id, result: Ok(put) })
}
/// Take a question all the way to being answered.
fn start(state: State, id: u64, who: u64, chat: &str, q: &str) -> State {
    let (state, out) = run(state, ask(id, who, chat, q));
    let (state, out) = run(state, yes(allowance(&out).id));
    let (state, out) = run(state, put_ok(chats(&out).id, Put::Asked));
    assert_eq!(reply(&out), Reply { id, result: Ok(Answer::Asking(AskAnswer::Asked)) });
    state
}
fn reports(out: &[Out]) -> Vec<AllowanceOp> {
    out.iter().filter_map(|o| if let Out::Allowance(a) = o { Some(a.op.clone()) } else { None }).collect()
}

#[test]
fn no_question_without_allowance() {
    for op in [
        AskOp::Ask { chat: "c".into(), question: "Why?".into() },
        AskOp::Deeper { chat: "c".into(), question: "Why?".into() },
        AskOp::Fresh { chat: "c".into(), turn: 0, question: "Why?".into(), random: vec![7; 16] },
    ] {
        // Nothing goes to chats until readers has answered.
        let (state, out) = run(State::default(), In::Requests(AskRequest { id: 9, now: 100, reader: reader(4), op: op.clone() }));
        let asked = allowance(&out);
        assert_eq!((asked.reader, asked.op.clone(), asked.now), (4, AllowanceOp::MayAsk, 100));
        assert!(out.iter().all(|o| matches!(o, Out::Allowance(_))), "{out:?}");
        // Refused: the reader gets readers' sentence and chats hears nothing.
        let (state, out) = run(state, In::AllowanceReply(AllowanceReply { id: asked.id, allowed: Err("You've reached today's limit of 20 questions.".into()) }));
        assert_eq!(out.len(), 1);
        assert_eq!(reply(&out), Reply { id: 9, result: Err("You've reached today's limit of 20 questions.".into()) });
        assert_eq!(state.in_progress(), 0);
        // Allowed: only now is it handed on.
        let (state, out) = run(state, In::Requests(AskRequest { id: 10, now: 100, reader: reader(4), op }));
        let (_, out) = run(state, yes(allowance(&out).id));
        assert_eq!(out.len(), 1);
        assert_eq!(chats(&out).reader, reader(4));
    }
    // A reply from chats cannot stand in for readers' yes.
    let (state, out) = run(State::default(), ask(1, 4, "c", "Why?"));
    let (_, out) = run(state, put_ok(allowance(&out).id, Put::Asked));
    assert!(out.is_empty());
}

#[test]
fn answers_at_once_is_enforced() {
    // By default five.
    let mut state = State::default();
    for i in 0..5 {
        state = start(state, i, 10 + i, &format!("c{i}"), "Why?");
    }
    let (state, out) = run(state, ask(50, 3, "x", "Why?"));
    assert_eq!(out.len(), 1);
    assert_eq!(reply(&out).result, Err("Theo is busy answering other questions. Please try again in a minute.".into()));
    // When one ends there is room for one more.
    let (state, _) = run(state, ended("c0", 10, AskKind::Answer, Outcome::Finished, Some(5)));
    let state = start(state, 51, 3, "x", "Why?");
    assert_eq!(state.in_progress(), 5);

    // The owner sets it; nobody else may.
    let (state, out) = run(State::default(), In::Requests(AskRequest { id: 1, now: 100, reader: reader(4), op: AskOp::SetAnswersAtOnce(1) }));
    assert_eq!(reply(&out).result, Err("Only the owner can do that.".into()));
    let (state, out) = run(state, owner(2, 100, AskOp::SetAnswersAtOnce(0)));
    assert!(reply(&out).result.is_err());
    let (state, out) = run(state, owner(3, 100, AskOp::SetAnswersAtOnce(1)));
    assert_eq!(reply(&out).result, Ok(Answer::Done));
    // Two questions arriving together: the first holds the slot before readers has answered.
    let (state, first) = run(state, ask(4, 5, "a", "Why?"));
    let (state, second) = run(state, ask(5, 6, "b", "Why?"));
    assert!(reply(&second).result.is_err());
    assert!(reports(&second).is_empty());
    // Stopping needs no room and no allowance.
    let (state, out) = run(state, In::Requests(AskRequest { id: 6, now: 100, reader: reader(5), op: AskOp::Stop { chat: "a".into() } }));
    assert_eq!(chats(&out).op, PutOp::Stop { chat: "a".into() });
    let (state, out) = run(state, put_ok(chats(&out).id, Put::Stopping));
    assert_eq!(reply(&out), Reply { id: 6, result: Ok(Answer::Asking(AskAnswer::Stopping)) });
    // A refusal by readers frees the slot.
    let (state, _) = run(state, In::AllowanceReply(AllowanceReply { id: allowance(&first).id, allowed: Err("No.".into()) }));
    let (_, out) = run(state, ask(7, 6, "b", "Why?"));
    assert_eq!(allowance(&out).op, AllowanceOp::MayAsk);
}

#[test]
fn refused_questions_cost_nothing() {
    let (state, _) = run(State::default(), owner(1, 100, AskOp::SetAnswersAtOnce(1)));
    // Refused by chats: the reader gets its sentence, nothing is recorded, the slot is free.
    let (state, out) = run(state, ask(2, 4, "c", "Why?"));
    let (state, out) = run(state, yes(allowance(&out).id));
    let (state, out) = run(state, In::ChatsReply(PutReply { id: chats(&out).id, result: Err("Still answering the last question".into()) }));
    assert_eq!(out.len(), 1);
    assert_eq!(reply(&out), Reply { id: 2, result: Err("Still answering the last question".into()) });
    assert_eq!(state.in_progress(), 0);
    // An answer ending in that chat (someone else's doing) is not charged either.
    let (state, out) = run(state, ended("c", 4, AskKind::Answer, Outcome::Finished, Some(900)));
    assert!(out.is_empty());
    // Refused for want of room, and an empty question: readers hears nothing at all.
    let state = start(state, 3, 4, "c", "Why?");
    let (state, out) = run(state, ask(4, 5, "d", "Why?"));
    assert!(reply(&out).result.is_err() && reports(&out).is_empty());
    let (state, out) = run(state, ended("c", 4, AskKind::Answer, Outcome::Finished, None));
    assert_eq!(reports(&out).len(), 1);
    // (An empty question is refused by chats, before anything else: see chats_refusals_come_first.)
    let (state, out) = step(state, ask(5, 5, "d", "  "));
    let (state, out) = run(state, In::ChatsReply(PutReply { id: chats(&out).id, result: Err("Empty message".into()) }));
    assert_eq!(out.len(), 1);
    assert_eq!(reply(&out).result, Err("Empty message".into()));
    // A fresh answer chats refuses costs nothing.
    let (state, out) = run(state, In::Requests(AskRequest { id: 6, now: 100, reader: reader(5), op: AskOp::Fresh { chat: "d".into(), turn: 1, question: "Q".into(), random: vec![1; 16] } }));
    let (state, out) = run(state, yes(allowance(&out).id));
    let (state, out) = run(state, In::ChatsReply(PutReply { id: chats(&out).id, result: Err("This chat has changed on the server.".into()) }));
    assert_eq!(out.len(), 1);
    assert!(reply(&out).result.is_err());
    assert_eq!(state.in_progress(), 0);
}

#[test]
fn cost_is_reported_once() {
    let outcomes = [Outcome::Finished, Outcome::Stopped, Outcome::Empty, Outcome::Failed("The agent broke.".into())];
    for (i, outcome) in outcomes.into_iter().enumerate() {
        let cost = if i == 2 { None } else { Some(1_000 + i as u64) };
        let state = start(State::default(), 1, 4, "c", "Why?");
        let (state, out) = run(state, ended("c", 4, AskKind::Answer, outcome.clone(), cost));
        let told = allowance(&out);
        assert_eq!((told.reader, told.now), (4, 200));
        assert_eq!(told.op, AllowanceOp::Asked { kind: AskKind::Answer, cost_micros: cost });
        assert_eq!(out.len(), 1);
        assert_eq!(state.in_progress(), 0);
        // The same news twice, and readers' acknowledgement, change nothing.
        let (state, out) = run(state, ended("c", 4, AskKind::Answer, outcome, cost));
        assert!(out.is_empty());
        let (_, out) = run(state, In::AllowanceReply(AllowanceReply { id: told.id, allowed: Ok(None) }));
        assert!(out.is_empty());
    }
    // Going deeper is reported as such.
    let (state, out) = run(State::default(), In::Requests(AskRequest { id: 1, now: 100, reader: reader(4), op: AskOp::Deeper { chat: "c".into(), question: "Why?".into() } }));
    let (state, out) = run(state, yes(allowance(&out).id));
    assert_eq!(chats(&out).op, PutOp::Ask { chat: "c".into(), question: "Why?".into(), kind: AskKind::Deeper, step: None });
    let (state, _) = run(state, put_ok(chats(&out).id, Put::Asked));
    let (_, out) = run(state, ended("c", 4, AskKind::Deeper, Outcome::Finished, Some(7)));
    assert_eq!(reports(&out), vec![AllowanceOp::Asked { kind: AskKind::Deeper, cost_micros: Some(7) }]);
}

/// A fresh answer to question 2 of chat "old", up to the new chat "new" with two earlier questions.
fn fresh() -> (State, PutRequest) {
    let op = AskOp::Fresh { chat: "old".into(), turn: 2, question: "Third?".into(), random: vec![9; 16] };
    let (state, out) = run(State::default(), In::Requests(AskRequest { id: 1, now: 100, reader: reader(4), op }));
    let (state, out) = run(state, yes(allowance(&out).id));
    let over = chats(&out);
    assert_eq!(over.op, PutOp::StartOver { chat: "old".into(), turn: 2, question: "Third?".into(), random: vec![9; 16] });
    let (state, out) = run(state, put_ok(over.id, Put::StartedOver { chat: "new".into(), earlier: vec!["First?".into(), "Second?".into()] }));
    assert_eq!(reply(&out), Reply { id: 1, result: Ok(Answer::Asking(AskAnswer::Chat("new".into()))) });
    assert!(reports(&out).is_empty());
    (state, chats(&out))
}
fn asks(chat: &str, q: &str, kind: AskKind, step: Option<(u32, u32)>) -> PutOp {
    PutOp::Ask { chat: chat.into(), question: q.into(), kind, step }
}

#[test]
fn fresh_answer_restores_first() {
    let (state, first) = fresh();
    assert_eq!(first.op, asks("new", "First?", AskKind::Restore, Some((1, 2))));
    assert_eq!(first.reader, reader(4));
    // The next is not put until the one before has ended.
    let (state, out) = run(state, put_ok(first.id, Put::Asked));
    assert!(out.is_empty());
    let (state, out) = run(state, ended("new", 4, AskKind::Restore, Outcome::Finished, Some(0)));
    assert_eq!(out.len(), 1);
    let second = chats(&out);
    assert_eq!((second.op.clone(), second.now), (asks("new", "Second?", AskKind::Restore, Some((2, 2))), 200));
    let (state, _) = run(state, put_ok(second.id, Put::Asked));
    // The owner sees the question being restored.
    let (state, out) = run(state, owner(7, 230, AskOp::BeingAnswered));
    assert_eq!(reply(&out).result, Ok(Answer::Asking(AskAnswer::BeingAnswered(vec![AnswerInProgress { reader: 4, question: "Second?".into(), seconds: 30 }]))));
    let (state, out) = run(state, ended("new", 4, AskKind::Restore, Outcome::Empty, Some(40)));
    assert_eq!(out.len(), 1);
    let third = chats(&out);
    assert_eq!(third.op, asks("new", "Third?", AskKind::Fresh, None));
    let (state, _) = run(state, put_ok(third.id, Put::Asked));
    // The whole sequence held one slot, and is reported once with the summed cost.
    assert_eq!(state.in_progress(), 1);
    let (state, out) = run(state, ended("new", 4, AskKind::Fresh, Outcome::Finished, Some(600)));
    assert_eq!(reports(&out), vec![AllowanceOp::Asked { kind: AskKind::Fresh, cost_micros: Some(640) }]);
    assert_eq!((out.len(), state.in_progress()), (1, 0));

    // Stop pressed, or a failure, while restoring: the fresh answer is not begun.
    for outcome in [Outcome::Stopped, Outcome::Failed("The agent broke.".into())] {
        let (state, first) = fresh();
        let (state, _) = run(state, put_ok(first.id, Put::Asked));
        let (state, out) = run(state, ended("new", 4, AskKind::Restore, outcome, Some(3)));
        assert_eq!(out.len(), 1, "nothing more is put to the chat: {out:?}");
        assert_eq!(reports(&out), vec![AllowanceOp::Asked { kind: AskKind::Fresh, cost_micros: Some(3) }]);
        assert_eq!(state.in_progress(), 0);
        let (_, out) = run(state, ended("new", 4, AskKind::Restore, Outcome::Finished, None));
        assert!(out.is_empty());
    }

    // With no earlier questions the chosen one is put at once.
    let op = AskOp::Fresh { chat: "old".into(), turn: 0, question: "Only?".into(), random: vec![9; 16] };
    let (state, out) = run(State::default(), In::Requests(AskRequest { id: 1, now: 100, reader: reader(4), op }));
    let (state, out) = run(state, yes(allowance(&out).id));
    let (_, out) = run(state, put_ok(chats(&out).id, Put::StartedOver { chat: "new".into(), earlier: vec![] }));
    assert_eq!(chats(&out).op, asks("new", "Only?", AskKind::Fresh, None));
}

#[test]
fn being_answered_is_for_the_owner() {
    let state = start(State::default(), 1, 4, "a", "Why?");
    let (state, out) = run(state, In::Requests(AskRequest { id: 2, now: 160, reader: reader(4), op: AskOp::BeingAnswered }));
    assert_eq!(reply(&out).result, Err("Only the owner can do that.".into()));
    let (_, out) = run(state, owner(3, 160, AskOp::BeingAnswered));
    assert_eq!(reply(&out).result, Ok(Answer::Asking(AskAnswer::BeingAnswered(vec![AnswerInProgress { reader: 4, question: "Why?".into(), seconds: 60 }]))));
}

#[test]
fn a_chat_with_an_answer_under_way_takes_nothing_new() {
    // Between two restoring questions chats sees the new chat as idle; questions must hold it.
    let (state, _first) = fresh();
    let (_, out) = run(state, In::Requests(AskRequest { id: 9, now: 150, reader: reader(4), op: AskOp::Ask { chat: "new".into(), question: "Slip in?".into() } }));
    assert_eq!(reply(&out), Reply { id: 9, result: Err("Still answering the last question".into()) });
}

#[test]
fn every_ending_is_reported() {
    let endings = |out: &[Out]| out.iter().filter(|o| is_ending(o)).map(|o| if let Out::Allowance(a) = o { (a.reader, a.now, a.op.clone()) } else { unreachable!() }).collect::<Vec<_>>();
    let how = |kind, outcome: &Outcome| AllowanceOp::Ended { kind, outcome: outcome.clone(), timing: took(), reused: Reused::Some };
    // However an answer ends, readers is told how, once, with where its time went.
    for outcome in [Outcome::Finished, Outcome::Stopped, Outcome::Empty, Outcome::Failed("The agent broke.".into())] {
        let state = start(State::default(), 1, 4, "c", "Why?");
        let (state, out) = step(state, ended("c", 4, AskKind::Answer, outcome.clone(), Some(9)));
        assert_eq!(endings(&out), [(4, 200, how(AskKind::Answer, &outcome))]);
        // The same news again is not passed on again.
        let (_, out) = step(state, ended("c", 4, AskKind::Answer, outcome, Some(9)));
        assert!(out.is_empty());
    }
    // Each answer of a fresh answer's sequence is told on its own, the restoring ones too.
    let (state, first) = fresh();
    let (state, _) = run(state, put_ok(first.id, Put::Asked));
    let (state, out) = step(state, ended("new", 4, AskKind::Restore, Outcome::Finished, Some(0)));
    assert_eq!(endings(&out), [(4, 200, how(AskKind::Restore, &Outcome::Finished))]);
    let (state, _) = run(state, put_ok(chats(&out).id, Put::Asked));
    let (state, out) = step(state, ended("new", 4, AskKind::Restore, Outcome::Finished, Some(0)));
    assert_eq!(endings(&out).len(), 1);
    let (state, _) = run(state, put_ok(chats(&out).id, Put::Asked));
    let (_, out) = step(state, ended("new", 4, AskKind::Fresh, Outcome::Finished, Some(5)));
    assert_eq!(endings(&out), [(4, 200, how(AskKind::Fresh, &Outcome::Finished))]);
    // An answer that was not started here is no business of this part.
    let (_, out) = step(State::default(), ended("elsewhere", 4, AskKind::Answer, Outcome::Finished, None));
    assert!(out.is_empty());
}

#[test]
fn chats_refusals_come_first() {
    // Every answer slot taken: still, a chat that is not the reader's is refused for that, as the
    // original does, and readers is not asked.
    let mut state = State::default();
    for n in 0..5 {
        state = start(state, n + 1, 1, &format!("busy{n}"), "Why?");
    }
    for op in [
        AskOp::Ask { chat: "gone".into(), question: "".into() },
        AskOp::Deeper { chat: "gone".into(), question: "Why?".into() },
        AskOp::Fresh { chat: "gone".into(), turn: 0, question: "Why?".into(), random: vec![7; 16] },
    ] {
        let (next, out) = step(state, In::Requests(AskRequest { id: 9, now: 100, reader: reader(4), op: op.clone() }));
        let check = chats(&out);
        assert_eq!(check.op, PutOp::Check(Box::new(match op {
            AskOp::Ask { chat, question } => PutOp::Ask { chat, question, kind: AskKind::Answer, step: None },
            AskOp::Deeper { chat, question } => PutOp::Ask { chat, question, kind: AskKind::Deeper, step: None },
            AskOp::Fresh { chat, turn, question, random } => PutOp::StartOver { chat, turn, question, random },
            _ => unreachable!(),
        })));
        let no_chat = "No such chat session (it may have expired). Start a new chat.";
        let (next, out) = step(next, In::ChatsReply(PutReply { id: check.id, result: Err(no_chat.into()) }));
        assert_eq!((out.len(), reply(&out)), (1, Reply { id: 9, result: Err(no_chat.into()) }));
        state = next;
    }
    // Once chats would not refuse, the limit on answers at once is the reason.
    let (_, out) = run(state, ask(10, 4, "mine", "Why?"));
    assert_eq!(reply(&out).result, Err("Theo is busy answering other questions. Please try again in a minute.".into()));
}

#[test]
fn the_limit_enforced_is_the_one_reported() {
    let limit = |state, id| {
        let (state, out) = run(state, owner(id, 100, AskOp::AnswersAtOnce));
        match reply(&out).result {
            Ok(Answer::Limit(l)) => (state, l),
            other => panic!("{other:?}"),
        }
    };
    // Unset, it is the original's default, with the original's words and range.
    let (state, l) = limit(State::default(), 1);
    assert_eq!((l.key.as_str(), l.label.as_str(), l.value, l.default, l.min, l.max), ("max_active", "Answers at once", 5, 5, 1, 50));
    assert!(l.help.starts_with("Answers written at the same moment"));
    // Only the owner may read it, as only the owner may set it.
    let (state, out) = run(state, In::Requests(AskRequest { id: 2, now: 100, reader: reader(4), op: AskOp::AnswersAtOnce }));
    assert_eq!(reply(&out).result, Err("Only the owner can do that.".into()));
    // Out of range, in the original's words, and nothing changes.
    for wrong in [0, 51, -3] {
        let (s, out) = run(State::default(), owner(3, 100, AskOp::SetAnswersAtOnce(wrong)));
        assert_eq!(reply(&out).result, Err("Answers at once must be between 1 and 50.".into()));
        assert_eq!(limit(s, 4).1.value, 5);
    }
    // Set to two: two is what is reported, and two is what is enforced.
    let (state, _) = run(state, owner(5, 100, AskOp::SetAnswersAtOnce(2)));
    let (mut state, l) = limit(state, 6);
    assert_eq!(l.value, 2);
    for i in 0..2 {
        state = start(state, 10 + i, 10 + i, &format!("c{i}"), "Why?");
    }
    let (_, out) = run(state, ask(20, 3, "x", "Why?"));
    assert_eq!(reply(&out).result, Err("Theo is busy answering other questions. Please try again in a minute.".into()));
}
