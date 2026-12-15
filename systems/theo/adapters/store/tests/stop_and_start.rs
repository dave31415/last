//! Theo is stopped and started again from the store's file, in the middle of a reader's work, and
//! nothing is lost. The test plays what is outside Theo, and plays the host: after every message it
//! has the store keep what changed, as the real host must.

use shared::*;
use std::path::PathBuf;
use system::{PARTS, RootIn, RootOut, System};
use theo_store::{Loaded, Store};

const T: u64 = 1_000 * DAY;
const GOOD: &str = "correct horse battery";

struct NoBooks;
impl Library for NoBooks {}

/// A file of its own for one test, removed when the test ends.
struct TempFile(PathBuf);
impl TempFile {
    fn new(name: &str) -> TempFile {
        let file = std::env::temp_dir().join(format!("theo-store-{}-{name}.db", std::process::id()));
        let made = TempFile(file);
        made.remove();
        made
    }
    fn remove(&self) {
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", self.0.display()));
        }
    }
}
impl Drop for TempFile {
    fn drop(&mut self) {
        self.remove();
    }
}

struct World {
    file: TempFile,
    store: Store,
    sys: System,
    now: u64,
    last_id: u64,
    people: Vec<PeopleReply>,
    replies: Vec<Reply>,
    events: Vec<ChatEvent>,
    agent: Vec<AgentCommand>,
    /// How many parts the store wrote for the last message.
    written: usize,
}

impl World {
    fn new(name: &str) -> World {
        let file = TempFile::new(name);
        let store = Store::open(&file.0).unwrap();
        World { file, store, sys: System::new(Box::new(NoBooks)), now: T, last_id: 0, people: vec![], replies: vec![], events: vec![], agent: vec![], written: 0 }
    }
    /// The server stops: everything in memory is gone. It starts again from the file.
    fn stop_and_start(&mut self) -> Loaded {
        self.store = Store::open(&self.file.0).unwrap();
        self.sys = System::new(Box::new(NoBooks));
        self.store.load(&mut self.sys).unwrap()
    }
    /// Delivers one message as the host does, playing the hasher and the small model.
    fn deliver(&mut self, msg: RootIn) {
        let mut pending = vec![msg];
        while let Some(msg) = pending.pop() {
            let outs = self.sys.deliver(msg);
            self.written = self.store.keep(&mut self.sys).unwrap();
            for out in outs {
                match out {
                    RootOut::Hasher(req) => {
                        let result = match req.op {
                            HashOp::Hash { password } => HashResult::Hash(format!("hashed<{password}>")),
                            HashOp::Verify { hash, password } => HashResult::Matches(hash == format!("hashed<{password}>")),
                        };
                        pending.push(RootIn::HasherReply(HasherAnswer { id: req.id, result }));
                    }
                    RootOut::Summarizer(req) => pending.push(RootIn::SummarizerReply(WritingResult { id: req.id, result: Ok(Written { text: "In short: favour.".into(), cost_micros: 900, model: "small".into() }) })),
                    RootOut::Writer(req) => pending.push(RootIn::WriterReply(WritingResult { id: req.id, result: Ok(Written { text: "Notes.".into(), cost_micros: 700, model: "small".into() }) })),
                    RootOut::AgentCommands(c) => self.agent.push(c),
                    RootOut::ChatEvents(e) => self.events.push(e),
                    RootOut::AccountRequestsReply(r) | RootOut::SessionRequestsReply(r) | RootOut::JoiningRequestsReply(r) | RootOut::PreferenceRequestsReply(r)
                    | RootOut::SettingsRequestsReply(r) | RootOut::UsageRequestsReply(r) | RootOut::LogRequestsReply(r) | RootOut::CostRequestsReply(r) => self.people.push(r),
                    RootOut::ChatRequestsReply(r) | RootOut::AskRequestsReply(r) | RootOut::MissedRequestsReply(r) | RootOut::SavedRequestsReply(r) | RootOut::SearchRequestsReply(r)
                    | RootOut::ExportRequestsReply(r) | RootOut::LinkRequestsReply(r) | RootOut::SummaryRequestsReply(r) | RootOut::FeedbackRequestsReply(r)
                    | RootOut::ChapterSummaryRequestsReply(r) | RootOut::ExplanationRequestsReply(r) | RootOut::IntroductionRequestsReply(r) | RootOut::FinderRequestsReply(r)
                    | RootOut::WorksRequestsReply(r) | RootOut::BibleRequestsReply(r) | RootOut::NamesRequestsReply(r) | RootOut::LibrarySearchRequestsReply(r) => self.replies.push(r),
                }
            }
        }
    }
    fn id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
    fn people(&mut self, make: impl FnOnce(u64, u64) -> RootIn) -> Result<PeopleAnswer, String> {
        let id = self.id();
        self.deliver(make(id, self.now));
        let at = self.people.iter().position(|r| r.id == id).expect("a reply");
        self.people.remove(at).result
    }
    fn ask(&mut self, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Answer, String> {
        let id = self.id();
        self.deliver(make(id, self.now));
        let at = self.replies.iter().position(|r| r.id == id).expect("a reply");
        self.replies.remove(at).result
    }
    fn create(&mut self, username: &str, role: Role, status: Status) {
        let op = AccountOp::Create { username: username.into(), name: format!("{username} Smith"), password: GOOD.into(), role, status };
        assert!(self.people(|id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![7; 32], op })).is_ok());
    }
    fn password_is_right(&mut self, username: &str, password: &str) -> Option<Account> {
        let op = AccountOp::Authenticate { username: username.into(), password: password.into() };
        match self.people(|id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![], op })) { Ok(PeopleAnswer::MaybeAccount(a)) => a, other => panic!("{other:?}") }
    }
    /// Sign in, and get the token the browser keeps.
    fn sign_in(&mut self, username: &str) -> String {
        let account = self.password_is_right(username, GOOD).expect("the right password");
        let Ok(PeopleAnswer::Text(token)) = self.people(|id, now| RootIn::SessionRequests(SessionRequest { id, now, random: vec![account.id as u8; 32], op: SessionOp::SignIn { user: account.id } })) else { panic!() };
        token
    }
    /// Who a browser's token stands for, if it still stands for anyone.
    fn reader_for(&mut self, token: &str) -> Option<Reader> {
        let token = token.to_string();
        match self.people(|id, now| RootIn::SessionRequests(SessionRequest { id, now, random: vec![], op: SessionOp::UserFor { token } })) {
            Ok(PeopleAnswer::MaybeAccount(who)) => who.map(|who| Reader { id: who.id, owner: who.is_owner() }),
            other => panic!("{other:?}"),
        }
    }
    fn question(&mut self, reader: &Reader, chat: &str, question: &str) -> Result<Answer, String> {
        let (reader, op) = (reader.clone(), AskOp::Ask { chat: chat.into(), question: question.into() });
        self.ask(|id, now| RootIn::AskRequests(AskRequest { id, now, reader, op }))
    }
    fn saved(&mut self, reader: &Reader) -> usize {
        let reader = reader.clone();
        match self.ask(|id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op: SavedOp::List })) { Ok(Answer::Saved(SavedAnswer::List(list))) => list.len(), other => panic!("{other:?}") }
    }
    fn costs(&mut self, reader: &Reader) -> Vec<CostLine> {
        let reader = reader.clone();
        match self.people(|id, now| RootIn::CostRequests(CostRequest { id, now, reader, op: CostOp::Totals { days: 7 } })) { Ok(PeopleAnswer::Costs(lines)) => lines, other => panic!("{other:?}") }
    }
    /// Every part's state, as the bytes it would be kept as.
    fn everything(&self) -> Vec<Vec<u8>> {
        (0..PARTS.len()).map(|part| self.sys.kept(part)).collect()
    }
}

#[test]
fn theo_stops_in_the_middle_of_a_readers_work_and_carries_on_from_the_file() {
    let mut w = World::new("carries-on");
    w.create("david", Role::Owner, Status::Approved);
    w.create("ann", Role::Friend, Status::Trial);
    let (davids_token, anns_token) = (w.sign_in("david"), w.sign_in("ann"));
    assert!(w.people(|id, now| RootIn::UsageRequests(UsageRequest { id, now, op: UsageOp::SetLimits(vec![("trial_questions".into(), 1)]) })).is_ok());

    // A stop and a start. Both are still signed in, with the tokens their browsers hold.
    let before = w.everything();
    let loaded = w.stop_and_start();
    assert!(loaded.unknown.is_empty());
    assert!(!loaded.restored.is_empty());
    assert_eq!(w.everything(), before, "every part holds what it held");
    let (david, ann) = (w.reader_for(&davids_token).expect("david is still signed in"), w.reader_for(&anns_token).expect("ann is still signed in"));
    assert!(david.owner && !ann.owner);
    // Passwords still check, right and wrong.
    assert!(w.password_is_right("ann", GOOD).is_some());
    assert!(w.password_is_right("ann", "not her password").is_none());

    // Ann opens a chat and asks. The agent is put to work.
    let reader = ann.clone();
    let Ok(Answer::Asking(AskAnswer::Chat(chat))) = w.ask(|id, now| RootIn::ChatRequests(ChatRequest { id, now, reader, op: ChatOp::Open { random: vec![3; 16], settings: Settings::default() } })) else { panic!() };
    assert_eq!(w.question(&ann, &chat, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
    assert!(matches!(w.agent.last(), Some(AgentCommand::Ask { question, .. }) if question == "What is grace?"));

    // Theo stops while the agent is still writing. The agent's words arrive after the start: they are
    // still Ann's answer, in her chat, and it is saved for her.
    w.stop_and_start();
    for report in [AgentReport::Said("Grace is unmerited favour.".into()), AgentReport::Finished { cost_micros: Some(80_000), model_ms: None, steps: 1, reused: Reused::None, error: None }] {
        w.now += 1;
        w.deliver(RootIn::AgentEvents(AgentEvent { chat: chat.clone(), now_ms: w.now * 1000, report }));
    }
    assert!(matches!(&w.events.last().unwrap().what, PieceKind::Closed(c) if c.answer == "Grace is unmerited favour."));
    assert_eq!(w.saved(&ann), 1);

    // Another stop and start. Her conversation is still saved, what it cost is still counted against
    // her, and her one free question is still used up.
    w.stop_and_start();
    assert_eq!(w.saved(&ann), 1);
    assert_eq!(w.costs(&david), [CostLine { reader: Some(ann.id), what: CostFor::Answers, count: 1, unpriced: 0, cost_micros: 80_000 }]);
    let asked_of_agent = w.agent.len();
    assert!(w.question(&ann, &chat, "And mercy?").unwrap_err().starts_with("You've used your 1 free questions."));
    assert_eq!(w.agent.len(), asked_of_agent);
}

#[test]
fn only_the_parts_a_message_reached_are_written() {
    let mut w = World::new("only-changed");
    w.create("david", Role::Owner, Status::Approved);
    let token = w.sign_in("david");
    // Asking who a token stands for reaches a few parts of readers, and none of the other three boxes.
    // (The random bytes for a token come from outside; here each reader is given different ones.)
    w.reader_for(&token);
    assert!(w.written >= 1 && w.written < PARTS.len() / 2, "{} parts written", w.written);
    let sizes = w.store.sizes().unwrap();
    assert!(sizes.iter().all(|(path, _)| path.starts_with("readers/")), "{sizes:?}");
    // With nothing delivered there is nothing to write.
    assert_eq!(w.store.keep(&mut w.sys), Ok(0));
}

#[test]
fn a_start_from_a_new_file_is_an_empty_theo() {
    let mut w = World::new("empty");
    assert_eq!(w.stop_and_start(), Loaded::default());
    assert!(w.password_is_right("david", GOOD).is_none());
}

#[test]
fn what_cannot_be_loaded_stops_the_start_and_names_the_part() {
    let mut w = World::new("damaged");
    w.create("david", Role::Owner, Status::Approved);
    let db = rusqlite::Connection::open(&w.file.0).unwrap();
    db.execute("UPDATE parts SET bytes = x'ff' WHERE path = 'readers/membership/accounts'", []).unwrap();
    drop(db);
    let store = Store::open(&w.file.0).unwrap();
    let mut sys = System::new(Box::new(NoBooks));
    let failed = store.load(&mut sys).unwrap_err();
    assert!(failed.contains("readers/membership/accounts"), "{failed}");
}

#[test]
fn a_row_for_a_part_theo_no_longer_has_is_reported_and_left_alone() {
    let mut w = World::new("unknown");
    w.create("david", Role::Owner, Status::Approved);
    let db = rusqlite::Connection::open(&w.file.0).unwrap();
    db.execute("INSERT INTO parts (path, bytes, messages) VALUES ('readers/guestbook', x'00', 1)", []).unwrap();
    drop(db);
    let loaded = w.stop_and_start();
    assert_eq!(loaded.unknown, ["readers/guestbook"]);
    assert!(w.password_is_right("david", GOOD).is_some());
    assert_eq!(w.stop_and_start().unknown, ["readers/guestbook"]);
}

#[cfg(unix)]
#[test]
fn only_the_owner_of_the_file_may_read_it() {
    use std::os::unix::fs::PermissionsExt;
    let mut w = World::new("private");
    w.create("david", Role::Owner, Status::Approved);
    for end in ["", "-wal"] {
        let file = format!("{}{end}", w.file.0.display());
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600, "{file}");
    }
}

/// Not a promise, a measurement: run it by name with `--ignored --nocapture` to see what keeping
/// costs as one reader's saved conversations grow. Each part's state is written whole.
#[test]
#[ignore]
fn how_long_keeping_takes_as_saved_conversations_grow() {
    let mut w = World::new("growth");
    w.create("david", Role::Owner, Status::Approved);
    let token = w.sign_in("david");
    let david = w.reader_for(&token).unwrap();
    let answer = "Grace is unmerited favour. ".repeat(80);
    for round in 1..=2000u32 {
        let reader = david.clone();
        let Ok(Answer::Asking(AskAnswer::Chat(chat))) = w.ask(|id, now| RootIn::ChatRequests(ChatRequest { id, now, reader, op: ChatOp::Open { random: round.to_le_bytes().repeat(4), settings: Settings::default() } })) else { panic!() };
        assert_eq!(w.question(&david, &chat, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
        let started = std::time::Instant::now();
        for report in [AgentReport::Said(answer.clone()), AgentReport::Finished { cost_micros: Some(80_000), model_ms: None, steps: 1, reused: Reused::None, error: None }] {
            w.now += 1;
            w.deliver(RootIn::AgentEvents(AgentEvent { chat: chat.clone(), now_ms: w.now * 1000, report }));
        }
        if round % 250 == 0 {
            let sizes = w.store.sizes().unwrap();
            let total: u64 = sizes.iter().map(|(_, n)| n).sum();
            let largest: Vec<String> = sizes.iter().take(3).map(|(path, n)| format!("{path} {} KB", n / 1024)).collect();
            println!("{round} conversations: {} KB kept in all ({}); the last answer took {:?} to deliver and keep", total / 1024, largest.join(", "), started.elapsed());
        }
    }
}
