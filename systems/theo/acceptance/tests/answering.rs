//! The whole of `answering` (questions, chats, directing, delivery) through its real wiring.
//! The test plays everything outside it: the browser, readers (the allowance), the AI agent and
//! saved.

use g_conversations__answering::{RootIn, RootOut, System};
use shared::*;

const T: u64 = 1_800_000_000;

struct NoBooks;
impl Library for NoBooks {}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn bob() -> Reader { Reader { id: 2, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

struct World {
    sys: System,
    now: u64,
    last_id: u64,
    seed: u8,
    /// What readers says when asked whether a reader may ask.
    allowed: bool,
    /// Everything that left answering, in order, except the allowance questions this world answered.
    events: Vec<ChatEvent>,
    commands: Vec<AgentCommand>,
    kept: Vec<FinishedAnswer>,
    /// (reader, kind, cost) of each question reported to readers as asked.
    counted: Vec<(u64, AskKind, Option<u64>)>,
    replies: Vec<Reply>,
    saved_replies: Vec<LiveChatReply>,
}

impl World {
    fn new() -> Self {
        World { sys: System::new(Box::new(NoBooks)), now: T, last_id: 0, seed: 0, allowed: true, events: vec![], commands: vec![], kept: vec![], counted: vec![], replies: vec![], saved_replies: vec![] }
    }
    fn id(&mut self) -> u64 { self.last_id += 1; self.last_id }
    fn random(&mut self) -> Vec<u8> { self.seed += 1; vec![self.seed; 16] }

    /// Delivers one message and plays readers for as long as answering keeps asking.
    fn deliver(&mut self, msg: RootIn) {
        let mut pending = vec![msg];
        while let Some(msg) = pending.pop() {
            for out in self.sys.deliver(msg) {
                match out {
                    RootOut::Allowance(req) => match req.op {
                        AllowanceOp::MayAsk => {
                            let allowed = if self.allowed { Ok(Some(3)) } else { Err("You've reached today's limit of 5 questions.".to_string()) };
                            pending.push(RootIn::AllowanceReply(AllowanceReply { id: req.id, allowed }));
                        }
                        AllowanceOp::Asked { kind, cost_micros } => self.counted.push((req.reader, kind, cost_micros)),
                        // How each answer ended is readers' to keep; the whole of Theo is tested with it in theo.rs.
                        AllowanceOp::Ended { .. } => {}
                    },
                    RootOut::Events(e) => self.events.push(e),
                    RootOut::AgentCommands(c) => self.commands.push(c),
                    RootOut::Finished(f) => self.kept.push(f),
                    RootOut::ChatRequestsReply(r) | RootOut::QuestionRequestsReply(r) | RootOut::MissedRequestsReply(r) => self.replies.push(r),
                    RootOut::SavedChatsReply(r) => self.saved_replies.push(r),
                }
            }
        }
    }
    /// One request from a browser, and its reply.
    fn request(&mut self, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Answer, String> {
        let id = self.id();
        self.deliver(make(id, self.now));
        let at = self.replies.iter().position(|r| r.id == id).unwrap_or_else(|| panic!("no reply to request {id}"));
        self.replies.remove(at).result
    }
    fn open(&mut self, reader: Reader) -> ChatId {
        let random = self.random();
        match self.request(|id, now| RootIn::ChatRequests(ChatRequest { id, now, reader, op: ChatOp::Open { random, settings: Settings::default() } })) {
            Ok(Answer::Asking(AskAnswer::Chat(chat))) => chat,
            other => panic!("{other:?}"),
        }
    }
    fn ask_op(&mut self, reader: Reader, op: AskOp) -> Result<Answer, String> {
        self.request(|id, now| RootIn::QuestionRequests(AskRequest { id, now, reader, op }))
    }
    fn ask(&mut self, reader: Reader, chat: &str, question: &str) -> Result<Answer, String> {
        self.ask_op(reader, AskOp::Ask { chat: chat.into(), question: question.into() })
    }
    fn agent(&mut self, chat: &str, report: AgentReport) {
        self.now += 1;
        self.deliver(RootIn::AgentEvents(AgentEvent { chat: chat.into(), now_ms: self.now * 1000, report }));
    }
    /// The agent writes a short answer and finishes.
    fn agent_answers(&mut self, chat: &str, words: &str, cost: u64) {
        self.agent(chat, AgentReport::Words(words.into()));
        self.agent(chat, AgentReport::Said(words.into()));
        self.agent(chat, AgentReport::Finished { cost_micros: Some(cost), model_ms: Some(900), steps: 1, reused: Reused::None, error: None });
    }
    fn missed(&mut self, reader: Reader, chat: &str, after: u32) -> Result<Vec<ChatEvent>, String> {
        let chat = chat.to_string();
        self.request(|id, now| RootIn::MissedRequests(MissedRequest { id, now, reader, chat, after })).map(|a| match a {
            Answer::Asking(AskAnswer::Pieces(pieces)) => pieces,
            other => panic!("{other:?}"),
        })
    }
    fn asked_of_agent(&self) -> Vec<(&str, &str, bool, bool)> {
        self.commands.iter().filter_map(|c| if let AgentCommand::Ask { chat, question, continues, fresh, .. } = c { Some((chat.as_str(), question.as_str(), *continues, *fresh)) } else { None }).collect()
    }
}

#[test]
fn a_question_goes_all_the_way_through() {
    let mut w = World::new();
    let chat = w.open(ann());
    assert_eq!(w.ask(ann(), &chat, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
    assert_eq!(w.asked_of_agent(), [(chat.as_str(), "What is grace?", false, false)]);
    assert!(w.counted.is_empty(), "nothing is counted until the answer ends");

    w.agent(&chat, AgentReport::Words("Looking.".into()));
    w.agent(&chat, AgentReport::LookupBegun { lookup: 1, command: "uv run st search grace".into() });
    w.agent(&chat, AgentReport::LookupDone { lookup: 1, output: "three hits".into() });
    w.agent_answers(&chat, "Grace is unmerited favour.", 80_000);

    // The browser was sent every piece, numbered from 1 with no gaps, ending with the closing piece.
    assert_eq!(w.events.iter().map(|e| e.number).collect::<Vec<_>>(), (1..=6).collect::<Vec<_>>());
    assert!(w.events.iter().all(|e| e.chat == chat && e.reader == 1));
    assert_eq!(w.events[2].what, PieceKind::Lookup(Lookup { label: "Searching “grace”".into(), detail: "uv run st search grace".into() }));
    let PieceKind::Closed(closing) = &w.events[5].what else { panic!("{:?}", w.events[5]) };
    assert_eq!((closing.answer.as_str(), &closing.outcome, closing.conversation.as_str()), ("Grace is unmerited favour.", &Outcome::Finished, chat.as_str()));

    // It was handed on to be kept once, and counted against the reader once, with its cost.
    assert_eq!(w.kept.len(), 1);
    assert_eq!((w.kept[0].reader, w.kept[0].question.as_str(), w.kept[0].conversation.as_str()), (1, "What is grace?", chat.as_str()));
    assert_eq!(w.counted, [(1, AskKind::Answer, Some(80_000))]);

    // A browser that lost its connection after piece 2 can fetch the rest.
    let rest = w.missed(ann(), &chat, 2).unwrap();
    assert_eq!(rest, w.events[2..].to_vec());

    // The chat is free again, and its next question continues the same conversation.
    assert_eq!(w.ask(ann(), &chat, "And mercy?"), Ok(Answer::Asking(AskAnswer::Asked)));
    assert_eq!(w.asked_of_agent()[1], (chat.as_str(), "And mercy?", true, false));
    w.agent_answers(&chat, "Mercy withholds what is deserved.", 70_000);
    assert_eq!(w.events.last().unwrap().number, 2, "numbering starts again with each answer: words, then the closing piece");
    assert_eq!(w.kept.len(), 2);
}

#[test]
fn a_reader_with_no_questions_left_never_reaches_the_agent() {
    let mut w = World::new();
    let chat = w.open(ann());
    w.allowed = false;
    assert_eq!(w.ask(ann(), &chat, "What is grace?"), Err("You've reached today's limit of 5 questions.".into()));
    assert!(w.commands.is_empty() && w.counted.is_empty() && w.events.is_empty());
    // The refusal held no slot and left the chat free.
    w.allowed = true;
    assert_eq!(w.ask(ann(), &chat, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
}

#[test]
fn a_chat_and_its_pieces_belong_to_one_reader() {
    let mut w = World::new();
    let chat = w.open(ann());
    assert!(w.ask(bob(), &chat, "May I?").is_err());
    assert!(w.commands.is_empty(), "Bob's question never reached the agent");
    assert!(w.counted.is_empty(), "and was not counted against him");
    w.ask(ann(), &chat, "What is grace?").unwrap();
    w.agent_answers(&chat, "Favour.", 1);
    assert!(w.missed(bob(), &chat, 0).is_err(), "Bob cannot fetch Ann's answer");
    assert_eq!(w.missed(ann(), &chat, 0).unwrap().len(), 2);
}

#[test]
fn one_answer_at_a_time_in_a_chat_and_no_more_at_once_than_allowed() {
    let mut w = World::new();
    assert_eq!(w.ask_op(owner(), AskOp::SetAnswersAtOnce(1)), Ok(Answer::Done));
    assert!(w.ask_op(ann(), AskOp::SetAnswersAtOnce(9)).is_err(), "only the owner sets the limit");
    let (a, b) = (w.open(ann()), w.open(bob()));
    w.ask(ann(), &a, "First?").unwrap();
    assert!(w.ask(ann(), &a, "Second, too soon?").is_err());
    assert!(w.ask(bob(), &b, "Is there room?").unwrap_err().contains("busy"), "one answer at once is all the owner allows");
    let Ok(Answer::Asking(AskAnswer::BeingAnswered(now))) = w.ask_op(owner(), AskOp::BeingAnswered) else { panic!() };
    assert_eq!(now.iter().map(|a| (a.reader, a.question.as_str())).collect::<Vec<_>>(), [(1, "First?")]);
    w.agent_answers(&a, "Yes.", 1);
    assert_eq!(w.ask(bob(), &b, "Is there room?"), Ok(Answer::Asking(AskAnswer::Asked)));
    assert_eq!(w.asked_of_agent().len(), 2);
}

#[test]
fn stop_ends_the_answer_as_stopped_and_it_is_still_kept_and_counted() {
    let mut w = World::new();
    let chat = w.open(ann());
    w.ask(ann(), &chat, "A long one?").unwrap();
    w.agent(&chat, AgentReport::Words("Well".into()));
    assert!(w.ask_op(bob(), AskOp::Stop { chat: chat.clone() }).is_err(), "Bob cannot stop Ann's answer");
    assert_eq!(w.ask_op(ann(), AskOp::Stop { chat: chat.clone() }), Ok(Answer::Asking(AskAnswer::Stopping)));
    assert!(matches!(w.commands.last(), Some(AgentCommand::Stop { chat: c }) if *c == chat));
    w.agent(&chat, AgentReport::Finished { cost_micros: Some(5), model_ms: None, steps: 1, reused: Reused::None, error: None });
    assert!(matches!(&w.events.last().unwrap().what, PieceKind::Closed(c) if c.outcome == Outcome::Stopped));
    assert_eq!((w.kept.len(), &w.kept[0].outcome), (1, &Outcome::Stopped));
    assert_eq!(w.counted, [(1, AskKind::Answer, Some(5))]);
}

#[test]
fn a_fresh_answer_restores_the_chat_first_then_answers_and_is_counted_once() {
    let mut w = World::new();
    let old = w.open(ann());
    for (q, a) in [("One?", "First."), ("Two?", "Second."), ("Three?", "Third.")] {
        w.ask(ann(), &old, q).unwrap();
        w.agent_answers(&old, a, 10);
    }
    let (before, random) = (w.events.len(), w.random());
    w.counted.clear();
    w.commands.clear();
    let new = match w.ask_op(ann(), AskOp::Fresh { chat: old.clone(), turn: 2, question: "Three?".into(), random }) {
        Ok(Answer::Asking(AskAnswer::Chat(chat))) => chat,
        other => panic!("{other:?}"),
    };
    assert_ne!(new, old);
    // The first earlier question is put at once, and the reader is shown only a note.
    assert_eq!(w.asked_of_agent().last().unwrap(), &(new.as_str(), "One?", false, false));
    assert_eq!(w.events[before..].iter().map(|e| (e.number, &e.what)).collect::<Vec<_>>(), [(1, &PieceKind::Lookup(Lookup { label: "Restoring the conversation (1 of 2)".into(), detail: "One?".into() }))]);
    // While that is going on, the new chat takes nothing else, and the old chat is gone.
    assert!(w.ask(ann(), &new, "Slip in?").is_err());
    assert!(w.ask(ann(), &old, "Still here?").is_err());

    w.agent_answers(&new, "First.", 0);
    assert_eq!(w.asked_of_agent().last().unwrap(), &(new.as_str(), "Two?", true, false));
    w.agent_answers(&new, "Second.", 0);
    assert_eq!(w.asked_of_agent().last().unwrap(), &(new.as_str(), "Three?", true, true), "the chosen question is asked fresh");
    assert!(w.counted.is_empty(), "nothing is counted until the fresh answer ends");
    w.agent_answers(&new, "Third, anew.", 40);

    // For the browser it was one run of pieces: two notes, the words, one closing piece.
    let run: Vec<(u32, &PieceKind)> = w.events[before..].iter().map(|e| (e.number, &e.what)).collect();
    assert_eq!(run.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert_eq!(run[1].1, &PieceKind::Lookup(Lookup { label: "Restoring the conversation (2 of 2)".into(), detail: "Two?".into() }));
    assert_eq!(run[2].1, &PieceKind::Words("Third, anew.".into()));
    assert!(matches!(run[3].1, PieceKind::Closed(c) if c.answer == "Third, anew." && c.conversation == new));
    assert_eq!(w.counted, [(1, AskKind::Fresh, Some(40))], "one question, counted once");
    // The new conversation was handed on whole, so saved has all three of its questions.
    let handed: Vec<(&str, AskKind)> = w.kept.iter().filter(|f| f.conversation == new).map(|f| (f.question.as_str(), f.kind)).collect();
    assert_eq!(handed, [("One?", AskKind::Restore), ("Two?", AskKind::Restore), ("Three?", AskKind::Fresh)]);
    assert_eq!(w.ask(ann(), &new, "Four?"), Ok(Answer::Asking(AskAnswer::Asked)), "the new chat is an ordinary chat afterwards");
}

#[test]
fn saved_can_continue_a_conversation_and_must_wait_to_delete_one() {
    let mut w = World::new();
    let random = w.random();
    w.deliver(RootIn::SavedChats(LiveChatRequest { id: 50, now: T, reader: ann(), op: LiveChatOp::Continue { conversation: "old-talk".into(), random, settings: Settings::default() } }));
    let Ok(LiveChat::Opened(chat)) = w.saved_replies.pop().unwrap().result else { panic!() };
    w.ask(ann(), &chat, "Where were we?").unwrap();
    assert!(matches!(w.commands.last(), Some(AgentCommand::Ask { conversation, continues: true, .. }) if conversation == "old-talk"));

    let let_go = |id| RootIn::SavedChats(LiveChatRequest { id, now: T, reader: ann(), op: LiveChatOp::LetGo { conversation: "old-talk".into() } });
    w.deliver(let_go(51));
    assert!(w.saved_replies.pop().unwrap().result.is_err(), "not while an answer is being written in it");
    w.agent_answers(&chat, "Here.", 1);
    assert_eq!(w.kept.last().unwrap().conversation, "old-talk");
    w.deliver(let_go(52));
    assert_eq!(w.saved_replies.pop().unwrap().result, Ok(LiveChat::LetGo));
    assert!(matches!(w.commands.last(), Some(AgentCommand::Forget { conversation }) if conversation == "old-talk"));
    assert!(w.ask(ann(), &chat, "Hello?").is_err(), "its chat was closed");
}

#[test]
fn an_idle_chat_is_put_to_sleep_and_wakes_on_its_next_question() {
    let mut w = World::new();
    let (a, b) = (w.open(ann()), w.open(bob()));
    w.ask(ann(), &a, "One?").unwrap();
    w.agent_answers(&a, "Yes.", 1);
    w.commands.clear();
    w.now += 11 * 60;
    w.open(bob()); // any request carrying the time is enough to notice
    assert_eq!(w.commands, [AgentCommand::Sleep { chat: a.clone() }]);
    w.now += 60;
    assert_eq!(w.ask(ann(), &a, "Two?"), Ok(Answer::Asking(AskAnswer::Asked)));
    assert_eq!(w.asked_of_agent().last().unwrap(), &(a.as_str(), "Two?", true, false));
    let _ = b;
}
