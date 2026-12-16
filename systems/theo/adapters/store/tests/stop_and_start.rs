//! Theo is stopped and started again from the store's file, in the middle of a reader's work, and
//! nothing is lost. The test plays what is outside Theo, and plays the host: after every message it
//! has the store keep what changed, as the real host must.

use shared::*;
use std::path::PathBuf;
use system::{PARTS, RootIn, RootOut, System};
use theo_store::{Loaded, Store, Wrote};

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
                    | RootOut::SettingsRequestsReply(r) | RootOut::UsageRequestsReply(r) | RootOut::LogRequestsReply(r) | RootOut::CostRequestsReply(r) | RootOut::OverviewRequestsReply(r) => self.people.push(r),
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
    /// Every part's state, as the bytes it would be kept as, with every row of its tables.
    fn everything(&self) -> Vec<(Vec<u8>, Vec<shared::stored::Row>)> {
        (0..PARTS.len()).map(|part| (self.sys.kept(part), self.sys.rows(part))).collect()
    }
    /// Opens a chat for the reader.
    fn chat(&mut self, reader: &Reader, random: u8) -> String {
        let reader = reader.clone();
        let Ok(Answer::Asking(AskAnswer::Chat(chat))) = self.ask(|id, now| RootIn::ChatRequests(ChatRequest { id, now, reader, op: ChatOp::Open { random: vec![random; 16], settings: Settings::default() } })) else { panic!() };
        chat
    }
    /// The agent says something in a chat. Gives back what the store wrote for it.
    fn agent_says(&mut self, chat: &str, report: AgentReport) -> Wrote {
        self.now += 1;
        let outs = self.sys.deliver(RootIn::AgentEvents(AgentEvent { chat: chat.into(), now_ms: self.now * 1000, report }));
        let written = self.store.keep_counting(&mut self.sys).unwrap();
        self.events.extend(outs.into_iter().filter_map(|out| if let RootOut::ChatEvents(e) = out { Some(e) } else { None }));
        written
    }
    fn missed(&mut self, reader: &Reader, chat: &str, after: u32) -> Vec<ChatEvent> {
        let (reader, chat) = (reader.clone(), chat.to_string());
        match self.ask(|id, now| RootIn::MissedRequests(MissedRequest { id, now, reader, chat, after })) { Ok(Answer::Asking(AskAnswer::Pieces(pieces))) => pieces, other => panic!("{other:?}") }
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

const DELIVERY: &str = "conversations/answering/delivery";

#[test]
fn a_piece_of_an_answer_is_kept_as_a_row_of_its_own_and_the_earlier_pieces_are_not_written_again() {
    let mut w = World::new("piece-by-piece");
    w.create("david", Role::Owner, Status::Approved);
    let token = w.sign_in("david");
    let david = w.reader_for(&token).unwrap();
    let chat = w.chat(&david, 3);
    assert_eq!(w.question(&david, &chat, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));

    // A long answer, in two hundred pieces. What is written for a piece stays small however much
    // of the answer has gone before.
    let words = "Grace is unmerited favour. ".repeat(10);
    let (mut first, mut last) = (Wrote::default(), Wrote::default());
    for n in 1..=200 {
        last = w.agent_says(&chat, AgentReport::Words(words.clone()));
        if n == 2 {
            first = last;
        }
    }
    assert_eq!(w.events.len(), 200);
    assert_eq!((last.rows, last.removed), (2, 0), "the piece, and its answer's count of pieces");
    assert!(last.bytes < first.bytes + 100 && last.bytes < 4 * words.len(), "piece 2 wrote {} bytes, piece 200 wrote {}", first.bytes, last.bytes);

    // After a stop and a start every piece is there, and delivery holds exactly what it held.
    let before = w.everything();
    w.stop_and_start();
    assert_eq!(w.everything(), before);
    let pieces = w.missed(&david, &chat, 150);
    assert_eq!(pieces.iter().map(|e| e.number).collect::<Vec<_>>(), (151..=200).collect::<Vec<_>>());
    assert_eq!(pieces, w.events[150..]);

    // The next answer in the chat takes the place of this one: its rows are removed from the file.
    assert_eq!(w.agent_says(&chat, AgentReport::Finished { cost_micros: None, model_ms: None, steps: 1, reused: Reused::None, error: None }).removed, 0);
    let rows_in_file = |w: &World| rusqlite::Connection::open(&w.file.0).unwrap().query_row("SELECT count(*) FROM t_answer_pieces", [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(rows_in_file(&w), 201);
    assert_eq!(w.question(&david, &chat, "And mercy?"), Ok(Answer::Asking(AskAnswer::Asked)));
    let written = w.agent_says(&chat, AgentReport::Words("Mercy is".into()));
    // (Two hundred are removed and one, its first piece, is written over.)
    assert_eq!((written.removed, written.rows), (200, 2));
    assert_eq!(rows_in_file(&w), 1);
    let before = w.everything();
    w.stop_and_start();
    assert_eq!(w.everything(), before);
    assert_eq!(w.missed(&david, &chat, 0).len(), 1);
}

/// A layout for delivery's pieces other than the one Theo declares.
fn pieces(whole: bool, into: Option<&'static str>) -> Vec<system::Layout> {
    vec![system::Layout { part: PARTS.iter().position(|p| *p == DELIVERY).unwrap(), table: "pieces", whole, into }]
}

impl World {
    /// The server stops, and starts again with the store laid out another way.
    fn stop_and_start_laid_out(&mut self, layout: &[system::Layout]) -> Vec<String> {
        self.store = Store::open_laid_out(&self.file.0, layout).unwrap();
        self.sys = System::new(Box::new(NoBooks));
        self.store.load(&mut self.sys).unwrap();
        self.store.moved().to_vec()
    }
    fn count(&self, sql: &str) -> i64 {
        rusqlite::Connection::open(&self.file.0).unwrap().query_row(sql, [], |r| r.get(0)).unwrap()
    }
}

#[test]
fn the_layout_of_the_store_changes_and_no_part_does() {
    let mut w = World::new("laid-out");
    w.create("david", Role::Owner, Status::Approved);
    let token = w.sign_in("david");
    let david = w.reader_for(&token).unwrap();
    let chat = w.chat(&david, 3);
    assert_eq!(w.question(&david, &chat, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
    for _ in 0..30 {
        w.agent_says(&chat, AgentReport::Words("Grace is unmerited favour. ".into()));
    }
    // As Theo declares it: the pieces are rows of a table of their own.
    assert_eq!(w.count("SELECT count(*) FROM t_answer_pieces"), 30);
    let before = w.everything();

    // The same file opened with the pieces kept as one piece. They are moved, every part holds
    // what it held, and delivery, which was not told, carries on.
    let moved = w.stop_and_start_laid_out(&pieces(true, None));
    assert!(matches!(moved.as_slice(), [one] if one.contains(DELIVERY) && one.contains("pieces") && one.contains("30 rows")), "{moved:?}");
    assert_eq!(w.everything(), before);
    assert_eq!(w.count("SELECT count(*) FROM whole_tables"), 1);
    assert_eq!(w.count("SELECT count(*) FROM sqlite_master WHERE name = 't_answer_pieces'"), 0);
    let wrote = w.agent_says(&chat, AgentReport::Words("It is not earned.".into()));
    assert!(wrote.bytes > 30 * 27, "kept as one piece, a new piece writes them all again: {wrote:?}");
    assert_eq!(w.missed(&david, &chat, 29).len(), 2);
    // Opened the same way again, nothing moves.
    let before = w.everything();
    assert_eq!(w.stop_and_start_laid_out(&pieces(true, None)), [] as [String; 0]);
    assert_eq!(w.everything(), before);

    // With nothing said about them: rows of the table every part shares.
    assert_eq!(w.stop_and_start_laid_out(&[]).len(), 1);
    assert_eq!(w.everything(), before);
    assert_eq!((w.count("SELECT count(*) FROM table_rows WHERE name = 'pieces'"), w.count("SELECT count(*) FROM whole_tables"), w.count("SELECT count(*) FROM layouts")), (31, 0, 0));
    w.agent_says(&chat, AgentReport::Words("It is given.".into()));

    // And back to what Theo declares. A new answer then clears the old pieces from where they now are.
    let before = w.everything();
    w.stop_and_start();
    assert_eq!(w.store.moved().len(), 1);
    assert_eq!(w.everything(), before);
    assert_eq!((w.count("SELECT count(*) FROM t_answer_pieces"), w.count("SELECT count(*) FROM table_rows WHERE name = 'pieces'")), (32, 0));
    assert_eq!(w.missed(&david, &chat, 0), w.events);
    w.agent_says(&chat, AgentReport::Finished { cost_micros: None, model_ms: None, steps: 1, reused: Reused::None, error: None });
    assert_eq!(w.question(&david, &chat, "And mercy?"), Ok(Answer::Asking(AskAnswer::Asked)));
    w.agent_says(&chat, AgentReport::Words("Mercy is".into()));
    assert_eq!(w.count("SELECT count(*) FROM t_answer_pieces"), 1);
}

#[test]
fn a_row_that_cannot_be_loaded_stops_the_start_and_names_the_part() {
    let mut w = World::new("damaged-row");
    w.create("david", Role::Owner, Status::Approved);
    let db = rusqlite::Connection::open(&w.file.0).unwrap();
    // A row for a table the part does not have.
    db.execute("INSERT INTO table_rows (path, name, key, bytes) VALUES (?1, 'drafts', x'00', x'00')", [DELIVERY]).unwrap();
    let failed = Store::open(&w.file.0).unwrap().load(&mut System::new(Box::new(NoBooks))).unwrap_err();
    assert!(failed.contains(DELIVERY) && failed.contains("drafts"), "{failed}");
    // A row whose bytes are not what the table holds, in the common table and in a table of its own.
    db.execute("UPDATE table_rows SET name = 'answers', bytes = x'ff'", []).unwrap();
    let failed = Store::open(&w.file.0).unwrap().load(&mut System::new(Box::new(NoBooks))).unwrap_err();
    assert!(failed.contains(DELIVERY) && failed.contains("answers"), "{failed}");
    db.execute("DELETE FROM table_rows", []).unwrap();
    db.execute("INSERT INTO t_answer_pieces (key, bytes) VALUES (x'00', x'ff')", []).unwrap();
    let failed = Store::open(&w.file.0).unwrap().load(&mut System::new(Box::new(NoBooks))).unwrap_err();
    assert!(failed.contains(DELIVERY) && failed.contains("pieces"), "{failed}");
    db.execute("DELETE FROM t_answer_pieces", []).unwrap();
    db.execute("INSERT INTO table_rows (path, name, key, bytes) VALUES ('x', 'pieces', x'00', x'00')", []).unwrap();
    // Rows for a part Theo does not have are reported, once, and left alone.
    db.execute("UPDATE table_rows SET path = 'readers/guestbook'", []).unwrap();
    db.execute("INSERT INTO table_rows (path, name, key, bytes) VALUES ('readers/guestbook', 'pieces', x'01', x'00')", []).unwrap();
    drop(db);
    assert_eq!(w.stop_and_start().unknown, ["readers/guestbook"]);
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

/// Not a promise, a measurement: what the store writes for each piece of one long answer.
#[test]
#[ignore]
fn how_much_is_written_for_each_piece_of_a_long_answer() {
    let mut w = World::new("long-answer");
    w.create("david", Role::Owner, Status::Approved);
    let token = w.sign_in("david");
    let david = w.reader_for(&token).unwrap();
    let chat = w.chat(&david, 3);
    assert_eq!(w.question(&david, &chat, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
    let words = "Grace is unmerited favour. ".repeat(10);
    let mut total = 0;
    let started = std::time::Instant::now();
    for n in 1..=400 {
        let wrote = w.agent_says(&chat, AgentReport::Words(words.clone()));
        total += wrote.bytes;
        if [1, 100, 200, 400].contains(&n) {
            let kept = w.store.sizes().unwrap().into_iter().find(|(path, _)| path == DELIVERY).map_or(0, |(_, n)| n);
            println!("piece {n}: {} bytes written for it ({} parts, {} rows); delivery now keeps {} KB; {} KB written so far, in {:?}", wrote.bytes, wrote.parts, wrote.rows, kept / 1024, total / 1024, started.elapsed());
        }
    }
}
