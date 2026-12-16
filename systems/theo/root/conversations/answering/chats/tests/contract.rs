use c_conversations__answering__chats::{step, Caller, In, Out, State, IDLE, SUSPEND};
use shared::{
    AgentOrder, Answer, AnswerEnded, AskAnswer, AskKind, ChatOp, ChatRequest, LiveChat, LiveChatOp, LiveChatReply,
    LiveChatRequest, OpenChat, Outcome, Put, PutOp, PutReply, PutRequest, Reader, Reply, Reused, RightNow, Settings, Timing,
};

const T: u64 = 1_000_000;
const NO_CHAT: &str = "No such chat session (it may have expired). Start a new chat.";
const STILL: &str = "Still answering the last question";

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn bob() -> Reader { Reader { id: 2, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }
fn settings() -> Settings { Settings(vec![("audience".into(), "student".into()), ("shelves".into(), "fathers;nonsense".into())]) }
/// The same settings as the chat keeps them: in the Settings page's own words.
fn described() -> Settings {
    let rows = [("About you", "A student of theology, or a serious reader"), ("Church background", "Not set"), ("Answers centre on", "Reformed theology"), ("Bible", "King James Version"), ("More attention to", "the Church Fathers")];
    Settings(rows.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect())
}
fn random(seed: u8) -> Vec<u8> { vec![seed; 16] }

fn orders(out: &[Out]) -> Vec<AgentOrder> {
    out.iter().filter_map(|o| if let Out::Orders(x) = o { Some(x.clone()) } else { None }).collect()
}

fn open(s: State, now: u64, reader: Reader, seed: u8) -> (State, String) {
    let (s, out) = step(s, In::Requests(Caller(0), ChatRequest { id: 7, now, reader, op: ChatOp::Open { random: random(seed), settings: settings() } }));
    match out.as_slice() {
        [Out::RequestsReply(Caller(0), Reply { id: 7, result: Ok(Answer::Asking(AskAnswer::Chat(c))) })] => (s, c.clone()),
        other => panic!("{other:?}"),
    }
}

fn put(s: State, now: u64, reader: Reader, op: PutOp) -> (State, Result<Put, String>, Vec<AgentOrder>) {
    let (s, out) = step(s, In::Questions(PutRequest { id: 8, now, reader, op }));
    match out.last() {
        Some(Out::QuestionsReply(PutReply { id: 8, result })) => (s, result.clone(), orders(&out)),
        other => panic!("{other:?}"),
    }
}

fn ask(s: State, now: u64, reader: Reader, chat: &str, q: &str) -> (State, Result<Put, String>, Vec<AgentOrder>) {
    put(s, now, reader, PutOp::Ask { chat: chat.into(), question: q.into(), kind: AskKind::Answer, step: None })
}

fn saved(s: State, now: u64, reader: Reader, op: LiveChatOp) -> (State, Result<LiveChat, String>, Vec<AgentOrder>) {
    let (s, out) = step(s, In::SavedChats(LiveChatRequest { id: 9, now, reader, op }));
    match out.last() {
        Some(Out::SavedChatsReply(LiveChatReply { id: 9, result })) => (s, result.clone(), orders(&out)),
        other => panic!("{other:?}"),
    }
}

fn resume(s: State, now: u64, conversation: &str, seed: u8) -> (State, Result<LiveChat, String>, Vec<AgentOrder>) {
    saved(s, now, ann(), LiveChatOp::Continue { conversation: conversation.into(), random: random(seed), settings: settings() })
}

fn ended(chat: &str, at: u64) -> AnswerEnded {
    AnswerEnded { chat: chat.into(), reader: 1, at, kind: AskKind::Answer, outcome: Outcome::Finished, cost_micros: Some(5), timing: Timing::default(), reused: Reused::None }
}

fn end(s: State, chat: &str, at: u64) -> (State, Vec<Out>) {
    step(s, In::AnswerEnded(ended(chat, at)))
}

fn open_chats(s: State, now: u64) -> (State, Vec<OpenChat>) {
    let (s, out) = step(s, In::Requests(Caller(0), ChatRequest { id: 3, now, reader: owner(), op: ChatOp::OpenChats }));
    match out.last() {
        Some(Out::RequestsReply(Caller(0), Reply { result: Ok(Answer::Asking(AskAnswer::OpenChats(c))), .. })) => (s, c.clone()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn chats_are_private() {
    let (s, chat) = open(State::default(), T, ann(), 1);
    assert_eq!(chat, "01".repeat(16));
    // Another reader, even the owner, cannot ask, stop or start over in it, and is told only what a
    // stranger to a chat that does not exist is told.
    for who in [bob(), owner()] {
        let (s, r, o) = ask(State::default(), T, who.clone(), "nothing", "Hi?");
        assert_eq!((r, o.len(), s.open()), (Err(NO_CHAT.into()), 0, 0));
    }
    let (s, r, o) = ask(s, T + 1, bob(), &chat, "What is grace?");
    assert_eq!((r, o), (Err(NO_CHAT.into()), vec![]));
    let (s, r, o) = put(s, T + 1, owner(), PutOp::Stop { chat: chat.clone() });
    assert_eq!((r, o), (Err(NO_CHAT.into()), vec![]));
    // Its own reader can.
    let (s, r, o) = ask(s, T + 2, ann(), &chat, "What is grace?");
    assert_eq!(r, Ok(Put::Asked));
    assert_eq!(o, vec![AgentOrder::Ask { now: T + 2, chat: chat.clone(), conversation: chat.clone(), continues: false, reader: ann(), settings: described(), question: "What is grace?".into(), kind: AskKind::Answer, step: None }]);
    let (s, r, o) = put(s, T + 3, bob(), PutOp::Stop { chat: chat.clone() });
    assert_eq!((r, o), (Err(NO_CHAT.into()), vec![]));
    let (s, r, o) = put(s, T + 3, ann(), PutOp::Stop { chat: chat.clone() });
    assert_eq!((r, o), (Ok(Put::Stopping), vec![AgentOrder::Stop { chat: chat.clone() }]));
    let (s, _) = end(s, &chat, T + 4);
    let over = |_: ()| PutOp::StartOver { chat: chat.clone(), turn: 0, question: "What is grace?".into(), random: random(2) };
    let (s, r, _) = put(s, T + 5, bob(), over(()));
    assert_eq!(r, Err(NO_CHAT.into()));
    let (s, r, _) = put(s, T + 5, ann(), over(()));
    assert!(matches!(r, Ok(Put::StartedOver { .. })));
    // Only the owner sees the list of open chats.
    let (_, out) = step(s, In::Requests(Caller(0), ChatRequest { id: 3, now: T + 6, reader: ann(), op: ChatOp::OpenChats }));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Caller(0), Reply { id: 3, result: Err(_) })]));
}

#[test]
fn one_question_at_a_time() {
    let (s, chat) = open(State::default(), T, ann(), 1);
    let (s, r, _) = ask(s, T + 1, ann(), &chat, "One?");
    assert_eq!(r, Ok(Put::Asked));
    let (s, r, o) = ask(s, T + 2, ann(), &chat, "Two?");
    assert_eq!((r, o), (Err(STILL.into()), vec![]));
    let (s, r, _) = put(s, T + 2, ann(), PutOp::StartOver { chat: chat.clone(), turn: 0, question: "One?".into(), random: random(2) });
    assert_eq!(r, Err(STILL.into()));
    // When the answer ends the news is passed on unchanged and the chat is free again.
    let (s, out) = end(s, &chat, T + 30);
    assert!(matches!(out.as_slice(), [Out::Ended(e)] if *e == ended(&chat, T + 30)));
    let (s, r, o) = ask(s, T + 31, ann(), &chat, "Two?");
    assert_eq!(r, Ok(Put::Asked));
    assert!(matches!(o.as_slice(), [AgentOrder::Ask { continues: true, question, .. }] if question == "Two?"));
    let (s, _) = end(s, &chat, T + 40);
    let (_, list) = open_chats(s, T + 50);
    assert_eq!(list, vec![OpenChat { reader: 1, idle_seconds: 10, questions: 2, asleep: false }]);
}

#[test]
fn one_answer_per_conversation() {
    // Ann continues the same saved conversation on two devices.
    let (s, r, _) = resume(State::default(), T, "conv", 1);
    let Ok(LiveChat::Opened(first)) = r else { panic!("{r:?}") };
    let (s, r, o) = resume(s, T, "conv", 2);
    let Ok(LiveChat::Opened(second)) = r else { panic!("{r:?}") };
    assert_eq!(o, vec![]);
    let (s, r, o) = ask(s, T + 1, ann(), &first, "One?");
    assert_eq!(r, Ok(Put::Asked));
    assert!(matches!(o.as_slice(), [AgentOrder::Ask { conversation, continues: true, .. }] if conversation == "conv"));
    // While the first is answering, the second is refused, and so is a third chat on it.
    let (s, r, o) = ask(s, T + 2, ann(), &second, "Two?");
    assert!(matches!(&r, Err(e) if e.contains("another device")), "{r:?}");
    assert_eq!(o, vec![]);
    let (s, r, _) = resume(s, T + 2, "conv", 3);
    assert!(matches!(&r, Err(e) if e.contains("another device")), "{r:?}");
    assert_eq!(s.open(), 2);
    // Once the first is idle, the second may ask, and the first is put to sleep before it does.
    let (s, _) = end(s, &first, T + 10);
    let (s, r, o) = ask(s, T + 11, ann(), &second, "Two?");
    assert_eq!(r, Ok(Put::Asked));
    assert!(matches!(o.as_slice(), [AgentOrder::Sleep { chat }, AgentOrder::Ask { chat: asked, .. }] if *chat == first && *asked == second), "{o:?}");
    // A chat on a different conversation is not disturbed and not refused.
    let (s, other) = open(s, T + 12, ann(), 4);
    let (s, r, o) = ask(s, T + 12, ann(), &other, "Else?");
    assert_eq!((r, o.len()), (Ok(Put::Asked), 1));
    // The sleeping chat is not ordered to sleep twice.
    let (s, _) = end(s, &second, T + 20);
    let (_, r, o) = resume(s, T + 21, "conv", 5);
    assert!(r.is_ok());
    assert_eq!(o, vec![AgentOrder::Sleep { chat: second }]);
}

#[test]
fn busy_chats_are_left_alone() {
    let (s, busy) = open(State::default(), T, ann(), 1);
    let (s, idle) = open(s, T, bob(), 2);
    let (s, _, _) = ask(s, T, ann(), &busy, "A long one?");
    let (s, _, _) = ask(s, T, bob(), &idle, "A short one?");
    let (s, _) = end(s, &idle, T + 5);
    // Just short of the suspend time nothing happens; after it the idle chat sleeps, once.
    let (s, list) = open_chats(s, T + 5 + SUSPEND);
    assert_eq!(list, vec![OpenChat { reader: 2, idle_seconds: SUSPEND, questions: 1, asleep: false }]);
    let (s, out) = step(s, In::Requests(Caller(0), ChatRequest { id: 3, now: T + 6 + SUSPEND, reader: owner(), op: ChatOp::OpenChats }));
    assert_eq!(orders(&out), vec![AgentOrder::Sleep { chat: idle.clone() }]);
    let (s, out) = step(s, In::Requests(Caller(0), ChatRequest { id: 3, now: T + 9 + SUSPEND, reader: owner(), op: ChatOp::OpenChats }));
    assert_eq!(orders(&out), vec![]);
    // Half a day on, the idle chat is closed; the one still answering is neither slept nor closed.
    let (s, list) = open_chats(s, T + 5 + IDLE);
    assert_eq!((list.len(), list[0].asleep, s.open()), (1, true, 2));
    let (s, out) = step(s, In::Requests(Caller(0), ChatRequest { id: 3, now: T + 6 + IDLE, reader: owner(), op: ChatOp::OpenChats }));
    assert_eq!((orders(&out), s.open()), (vec![], 1));
    let (s, r, _) = ask(s, T + 7 + IDLE, bob(), &idle, "Again?");
    assert_eq!(r, Err(NO_CHAT.into()));
    let (s, r, _) = ask(s, T + 2 * IDLE, ann(), &busy, "Another?");
    assert_eq!(r, Err(STILL.into()), "it is still there and still answering");
    // Its time is counted from when its answer ends.
    let (s, out) = end(s, &busy, T + 3 * IDLE);
    assert_eq!((out.len(), s.open()), (1, 1));
    let (s, r, o) = ask(s, T + 3 * IDLE + SUSPEND, ann(), &busy, "Another?");
    assert_eq!((r, o.len()), (Ok(Put::Asked), 1));
    let (s, _) = end(s, &busy, T + 4 * IDLE);
    let (s, out) = end(s, "unknown", T + 5 * IDLE + 1);
    assert_eq!(orders(&out), vec![AgentOrder::Sleep { chat: busy }]);
    assert_eq!(s.open(), 0);
}

#[test]
fn letting_go_closes_and_forgets() {
    let (s, r, _) = resume(State::default(), T, "conv", 1);
    let Ok(LiveChat::Opened(first)) = r else { panic!("{r:?}") };
    let (s, _, _) = resume(s, T, "conv", 2);
    let (s, other) = open(s, T, ann(), 3);
    let (s, _, _) = ask(s, T + 1, ann(), &first, "One?");
    let let_go = |c: &str| LiveChatOp::LetGo { conversation: c.into() };
    let (s, r, o) = saved(s, T + 2, ann(), let_go("conv"));
    assert_eq!(r, Err("Theo is answering in this conversation right now. Let it finish, or press Stop, then delete it.".into()));
    assert_eq!((o, s.open()), (vec![], 3));
    let (s, _) = end(s, &first, T + 3);
    let (s, r, o) = saved(s, T + 4, ann(), let_go("conv"));
    assert_eq!(r, Ok(LiveChat::LetGo));
    assert_eq!(o.last(), Some(&AgentOrder::Forget { conversation: "conv".into() }));
    assert_eq!(s.open(), 1, "both chats on it are closed, the other chat is not");
    let (s, r, _) = ask(s, T + 5, ann(), &first, "Two?");
    assert_eq!(r, Err(NO_CHAT.into()));
    let (s, r, _) = ask(s, T + 5, ann(), &other, "Two?");
    assert_eq!(r, Ok(Put::Asked));
    // With no chat open on it, the agent is still told to forget it.
    let (_, r, o) = saved(s, T + 6, ann(), let_go("gone"));
    assert_eq!((r, o), (Ok(LiveChat::LetGo), vec![AgentOrder::Forget { conversation: "gone".into() }]));
}

#[test]
fn starting_over_replaces_the_chat() {
    let (s, chat) = open(State::default(), T, ann(), 1);
    let mut s = s;
    for (i, q) in ["One?", "Two?", "Three?"].iter().enumerate() {
        let (t, r, _) = ask(s, T + i as u64, ann(), &chat, q);
        assert_eq!(r, Ok(Put::Asked));
        s = end(t, &chat, T + i as u64).0;
    }
    let over = |turn, q: &str, seed| PutOp::StartOver { chat: chat.clone(), turn, question: q.into(), random: random(seed) };
    let (s, r, _) = put(s, T + 9, ann(), over(1, "Three?", 2));
    assert!(matches!(&r, Err(e) if e.contains("changed on the server")));
    let (s, r, _) = put(s, T + 9, ann(), over(3, "Three?", 2));
    assert!(r.is_err());
    let (s, r, _) = put(s, T + 9, ann(), PutOp::StartOver { chat: chat.clone(), turn: 1, question: "Two?".into(), random: vec![1; 15] });
    assert!(r.is_err());
    assert_eq!(s.open(), 1);
    let (s, r, o) = put(s, T + 9, ann(), over(1, "Two?", 2));
    let new = "02".repeat(16);
    assert_eq!(r, Ok(Put::StartedOver { chat: new.clone(), earlier: vec!["One?".into()] }));
    assert_eq!(o, vec![AgentOrder::Sleep { chat: chat.clone() }]);
    assert_eq!(s.open(), 1);
    let (s, r, _) = ask(s, T + 10, ann(), &chat, "Four?");
    assert_eq!(r, Err(NO_CHAT.into()));
    // The new chat is a new conversation with the same settings.
    let (s, _, o) = put(s, T + 10, ann(), PutOp::Ask { chat: new.clone(), question: "One?".into(), kind: AskKind::Restore, step: Some((1, 1)) });
    assert!(matches!(o.as_slice(), [AgentOrder::Ask { conversation, continues: false, settings: st, kind: AskKind::Restore, .. }] if *conversation == new && *st == described()));
    // A continued conversation cannot be started over; too few random bytes open nothing.
    let (s, r, _) = resume(s, T + 11, "conv", 3);
    let Ok(LiveChat::Opened(cont)) = r else { panic!("{r:?}") };
    let (s, r, _) = put(s, T + 12, ann(), PutOp::StartOver { chat: cont, turn: 0, question: "x".into(), random: random(4) });
    assert_eq!(r, Err("Answers in a continued conversation can't be refreshed yet.".into()));
    let (s, out) = step(s, In::Requests(Caller(0), ChatRequest { id: 1, now: T + 13, reader: ann(), op: ChatOp::Open { random: vec![1; 15], settings: settings() } }));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Caller(0), Reply { id: 1, result: Err(_) })]));
    assert_eq!(s.open(), 2);
}

#[test]
fn only_the_owner_sees_the_chats() {
    let now = |s: State, at: u64, reader: Reader| {
        let (s, out) = step(s, In::Requests(Caller(4), ChatRequest { id: 5, now: at, reader, op: ChatOp::RightNow }));
        match out.last() {
            Some(Out::RequestsReply(Caller(4), Reply { id: 5, result })) => (s, result.clone()),
            other => panic!("{other:?}"),
        }
    };
    let (s, anns) = open(State::default(), T, ann(), 1);
    let (s, bobs) = open(s, T + 1, bob(), 2);
    let (s, idle) = open(s, T + 2, bob(), 3);
    let ask = |s: State, at: u64, who: Reader, chat: &str, question: &str| put(s, at, who, PutOp::Ask { chat: chat.into(), question: question.into(), kind: AskKind::Answer, step: None }).0;
    let s = ask(s, T + 10, ann(), &anns, "What is grace?");
    let s = ask(s, T + 30, bob(), &bobs, "Who was Melchizedek?");
    // Anyone but the owner is refused.
    let (s, refused) = now(s, T + 40, ann());
    assert_eq!(refused, Err("Only the owner can do that.".to_string()));
    // The owner: the answers under way, the longest first, and apart from them the chats that are only open.
    let (s, got) = now(s, T + 40, owner());
    let Ok(Answer::Asking(AskAnswer::RightNow(RightNow { answering, open }))) = got else { panic!("{got:?}") };
    assert_eq!(answering.iter().map(|a| (a.reader, a.question.as_str(), a.seconds)).collect::<Vec<_>>(), [(1, "What is grace?", 30), (2, "Who was Melchizedek?", 10)]);
    assert_eq!(open, [OpenChat { reader: 2, idle_seconds: 38, questions: 0, asleep: true }]);
    // When an answer ends its chat moves to the other list, and none of its words go with it.
    let (s, _) = end(s, &anns, T + 50);
    let (_, got) = now(s, T + 60, owner());
    let Ok(Answer::Asking(AskAnswer::RightNow(RightNow { answering, open }))) = got else { panic!("{got:?}") };
    assert_eq!(answering.iter().map(|a| a.reader).collect::<Vec<_>>(), [2]);
    assert_eq!(open, [OpenChat { reader: 1, idle_seconds: 10, questions: 1, asleep: false }, OpenChat { reader: 2, idle_seconds: 58, questions: 0, asleep: true }]);
    let _ = idle;
}

#[test]
fn settings_are_kept_in_the_settings_pages_words() {
    // As the browser sends them: kept in the original's words, a choice not known as the default.
    let (s, chat) = open(State::default(), T, ann(), 1);
    let (s, _, o) = ask(s, T + 1, ann(), &chat, "What is grace?");
    assert!(matches!(o.as_slice(), [AgentOrder::Ask { settings, .. }] if *settings == described()));
    // No settings at all: the defaults, in words, as the original shows them.
    let (s, out) = step(s, In::Requests(Caller(0), ChatRequest { id: 7, now: T + 2, reader: bob(), op: ChatOp::Open { random: random(2), settings: Settings::default() } }));
    let Some(Out::RequestsReply(_, Reply { result: Ok(Answer::Asking(AskAnswer::Chat(other))), .. })) = out.last() else { panic!("{out:?}") };
    let (_, _, o) = ask(s, T + 3, bob(), other, "And mercy?");
    let defaults = [("About you", "A Christian who wants to understand the faith better"), ("Church background", "Not set"), ("Answers centre on", "Reformed theology"), ("Bible", "King James Version")];
    assert!(matches!(o.as_slice(), [AgentOrder::Ask { settings, .. }] if *settings == Settings(defaults.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect())), "{o:?}");
    // Words already described are chosen again the same: a continued chat keeps them as they were.
    assert_eq!(shared::reader_wording::chosen(&described()).describe(), described());
}

#[test]
fn a_check_refuses_as_the_question_would_and_changes_nothing() {
    let check = |s: State, reader: Reader, op: PutOp| put(s, T + 5, reader, PutOp::Check(Box::new(op)));
    let asking = |chat: &str, q: &str| PutOp::Ask { chat: chat.into(), question: q.into(), kind: AskKind::Answer, step: None };
    let (s, chat) = open(State::default(), T, ann(), 1);
    // Not the reader's chat comes before no words; no words before anything else.
    let (s, r, o) = check(s, bob(), asking(&chat, " "));
    assert_eq!((r, o.len()), (Err(NO_CHAT.into()), 0));
    let (s, r, _) = check(s, ann(), asking(&chat, " "));
    assert_eq!(r, Err("Empty message".into()));
    // Go deeper may have no words, as the original's.
    let (s, r, _) = check(s, ann(), PutOp::Ask { chat: chat.clone(), question: "".into(), kind: AskKind::Deeper, step: None });
    assert_eq!(r, Ok(Put::Free));
    let (s, r, o) = check(s, ann(), asking(&chat, "Why?"));
    assert_eq!((r, o.len()), (Ok(Put::Free), 0), "a check puts nothing to the agent");
    // Still answering.
    let (s, _, _) = ask(s, T + 6, ann(), &chat, "Why?");
    let (s, r, _) = check(s, ann(), asking(&chat, "And?"));
    assert_eq!(r, Err(STILL.into()));
    // A fresh answer: the chat is answering, then (once free) the question has changed.
    let fresh = |turn: u32, q: &str| PutOp::StartOver { chat: chat.clone(), turn, question: q.into(), random: random(9) };
    let (s, r, _) = check(s, ann(), fresh(0, "Why?"));
    assert_eq!(r, Err(STILL.into()));
    let (s, _) = step(s, In::AnswerEnded(AnswerEnded { chat: chat.clone(), reader: 1, at: T + 7, kind: AskKind::Answer, outcome: Outcome::Finished, cost_micros: None, timing: Timing::default(), reused: Reused::None }));
    let (s, r, _) = check(s, ann(), fresh(0, "Not that"));
    assert!(r.unwrap_err().starts_with("This chat has changed on the server"));
    let (s, r, _) = check(s, ann(), fresh(0, "Why?"));
    assert_eq!(r, Ok(Put::Free));
    assert_eq!(s.open(), 1, "a check opens no chat");
    // Go deeper is counted as a question of the chat, as the original counts it, so the page's
    // numbering of the next question agrees.
    let (s, _, o) = put(s, T + 8, ann(), PutOp::Ask { chat: chat.clone(), question: "Why?".into(), kind: AskKind::Deeper, step: None });
    assert_eq!(o.len(), 1);
    let (s, _) = step(s, In::AnswerEnded(AnswerEnded { chat: chat.clone(), reader: 1, at: T + 9, kind: AskKind::Deeper, outcome: Outcome::Finished, cost_micros: None, timing: Timing::default(), reused: Reused::None }));
    let (_, r, _) = check(s, ann(), fresh(1, &shared::go_deeper("Why?")));
    assert_eq!(r, Ok(Put::Free));
}
