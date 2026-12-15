//! The whole of Theo, from its outermost border. The test plays only what is truly outside: the
//! browser, the password hasher, the AI agent, the small AI model and the library.

use shared::*;
use system::{RootIn, RootOut, System};

const T: u64 = 1_000 * DAY;
const GOOD: &str = "correct horse battery";

/// A library with one chapter and one commentary on it.
struct Shelf;
impl Library for Shelf {
    fn understand(&self, typed: &str) -> Option<Reference> {
        (typed == "Romans 8").then(|| Reference { book: "Romans".into(), from: (8, 0), to: (8, 0), written: "Romans 8".into() })
    }
    fn written_on(&self, _: &Reference) -> Vec<WrittenOn> {
        vec![WrittenOn { place: "calvin-rom.8".into(), work: "Commentary on Romans".into(), author: "Calvin".into(), citation: "Calvin on Romans 8".into(), on: "Romans 8".into(), text: "The Spirit bears witness.".into(), kind: WrittenKind::Commentary, marks: Marks::default() }]
    }
}

struct World {
    sys: System,
    now: u64,
    last_id: u64,
    people: Vec<PeopleReply>,
    replies: Vec<Reply>,
    events: Vec<ChatEvent>,
    agent: Vec<AgentCommand>,
}

impl World {
    fn new() -> Self {
        World { sys: System::new(Box::new(Shelf)), now: T, last_id: 0, people: vec![], replies: vec![], events: vec![], agent: vec![] }
    }
    /// Delivers one message, playing the hasher and the small model as they are called on.
    fn deliver(&mut self, msg: RootIn) {
        let mut pending = vec![msg];
        while let Some(msg) = pending.pop() {
            for out in self.sys.deliver(msg) {
                match out {
                    RootOut::Hasher(req) => {
                        let result = match req.op {
                            HashOp::Hash { password } => HashResult::Hash(format!("hashed<{password}>")),
                            HashOp::Verify { hash, password } => HashResult::Matches(hash == format!("hashed<{password}>")),
                        };
                        pending.push(RootIn::HasherReply(HasherAnswer { id: req.id, result }));
                    }
                    RootOut::Summarizer(req) => pending.push(RootIn::SummarizerReply(WritingResult { id: req.id, result: Ok(Written { text: "In short: favour.".into(), cost_micros: 900, model: "small".into() }) })),
                    RootOut::Writer(req) => pending.push(RootIn::WriterReply(WritingResult { id: req.id, result: Ok(Written { text: "Notes on the chapter.".into(), cost_micros: 700, model: "small".into() }) })),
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
    fn id(&mut self) -> u64 { self.last_id += 1; self.last_id }
    /// A request to readers, and its reply.
    fn people(&mut self, make: impl FnOnce(u64, u64) -> RootIn) -> Result<PeopleAnswer, String> {
        let id = self.id();
        self.deliver(make(id, self.now));
        let at = self.people.iter().position(|r| r.id == id).expect("a reply");
        self.people.remove(at).result
    }
    /// A request to any other part, and its reply.
    fn ask(&mut self, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Answer, String> {
        let id = self.id();
        self.deliver(make(id, self.now));
        let at = self.replies.iter().position(|r| r.id == id).expect("a reply");
        self.replies.remove(at).result
    }
    fn create(&mut self, username: &str, role: Role, status: Status) -> Account {
        let op = AccountOp::Create { username: username.into(), name: format!("{username} Smith"), password: GOOD.into(), role, status };
        match self.people(|id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![7; 32], op })) { Ok(PeopleAnswer::Account(a)) => a, other => panic!("{other:?}") }
    }
    /// Sign in as the web pages do, and get the reader the token stands for.
    fn sign_in(&mut self, username: &str) -> Reader {
        let op = AccountOp::Authenticate { username: username.into(), password: GOOD.into() };
        let Ok(PeopleAnswer::MaybeAccount(Some(account))) = self.people(|id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![], op })) else { panic!("wrong password") };
        let Ok(PeopleAnswer::Text(token)) = self.people(|id, now| RootIn::SessionRequests(SessionRequest { id, now, random: vec![9; 32], op: SessionOp::SignIn { user: account.id } })) else { panic!() };
        let Ok(PeopleAnswer::MaybeAccount(Some(who))) = self.people(|id, now| RootIn::SessionRequests(SessionRequest { id, now, random: vec![], op: SessionOp::UserFor { token } })) else { panic!() };
        Reader { id: who.id, owner: who.is_owner() }
    }
    fn question(&mut self, reader: &Reader, chat: &str, question: &str) -> Result<Answer, String> {
        let (reader, op) = (reader.clone(), AskOp::Ask { chat: chat.into(), question: question.into() });
        self.ask(|id, now| RootIn::AskRequests(AskRequest { id, now, reader, op }))
    }
    fn agent_answers(&mut self, chat: &str, words: &str, cost: u64) {
        for report in [AgentReport::Said(words.into()), AgentReport::Finished { cost_micros: Some(cost), model_ms: None, steps: 1, reused: Reused::None, error: None }] {
            self.now += 1;
            self.deliver(RootIn::AgentEvents(AgentEvent { chat: chat.into(), now_ms: self.now * 1000, report }));
        }
    }
    fn costs(&mut self, reader: &Reader) -> Result<Vec<CostLine>, String> {
        let reader = reader.clone();
        self.people(|id, now| RootIn::CostRequests(CostRequest { id, now, reader, op: CostOp::Totals { days: 7 } })).map(|a| match a { PeopleAnswer::Costs(lines) => lines, other => panic!("{other:?}") })
    }
}

#[test]
fn a_new_reader_signs_in_asks_reads_and_runs_out_and_the_owner_sees_what_it_cost() {
    let mut w = World::new();
    w.create("david", Role::Owner, Status::Approved);
    w.create("ann", Role::Friend, Status::Trial);
    let (david, ann) = (w.sign_in("david"), w.sign_in("ann"));
    assert!(david.owner && !ann.owner);
    assert!(w.people(|id, now| RootIn::UsageRequests(UsageRequest { id, now, op: UsageOp::SetLimits(vec![("trial_questions".into(), 1)]) })).is_ok());

    // Ann opens a chat and asks. Readers allows it; the agent is put to work; the answer comes back.
    let reader = ann.clone();
    let Ok(Answer::Asking(AskAnswer::Chat(chat))) = w.ask(|id, now| RootIn::ChatRequests(ChatRequest { id, now, reader, op: ChatOp::Open { random: vec![3; 16], settings: Settings::default() } })) else { panic!() };
    assert_eq!(w.question(&ann, &chat, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
    assert!(matches!(w.agent.last(), Some(AgentCommand::Ask { question, .. }) if question == "What is grace?"));
    w.agent_answers(&chat, "Grace is unmerited favour.", 80_000);
    assert!(matches!(&w.events.last().unwrap().what, PieceKind::Closed(c) if c.answer == "Grace is unmerited favour."));

    // It was saved for her.
    let reader = ann.clone();
    let Ok(Answer::Saved(SavedAnswer::List(list))) = w.ask(|id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op: SavedOp::List })) else { panic!() };
    assert_eq!(list.len(), 1);

    // That was her one free question. The next is refused by readers, in its own words, and never reaches the agent.
    let asked_of_agent = w.agent.len();
    let refused = w.question(&ann, &chat, "And mercy?").unwrap_err();
    assert_eq!(refused, "You've used your 1 free questions. david Smith has been asked to approve your account; you can carry on asking once that's done.");
    assert_eq!(w.agent.len(), asked_of_agent);

    // She can still have the answer shortened and read a chapter's summary; each has its own cost.
    let reader = ann.clone();
    let kept_with = Some((chat.clone(), "What is grace?".to_string()));
    assert!(w.ask(|id, now| RootIn::SummaryRequests(SummaryRequest { id, now, reader, answer: "Grace is unmerited favour.".into(), audience: String::new(), kept_with })).is_ok());
    let reader = ann.clone();
    let summary = w.ask(|id, now| RootIn::ChapterSummaryRequests(ChapterSummaryRequest { id, now, reader, op: ChapterSummaryOp::Get { book: "Romans".into(), chapter: 8 } }));
    assert!(matches!(summary, Ok(Answer::Study(StudyAnswer::Aid(aid))) if aid.text == "Notes on the chapter."));

    // The owner sees all three, each against Ann; Ann may not look.
    assert_eq!(w.costs(&david).unwrap(), [
        CostLine { reader: Some(ann.id), what: CostFor::Answers, count: 1, unpriced: 0, cost_micros: 80_000 },
        CostLine { reader: Some(ann.id), what: CostFor::ShortVersions, count: 1, unpriced: 0, cost_micros: 900 },
        CostLine { reader: Some(ann.id), what: CostFor::StudyAids, count: 1, unpriced: 0, cost_micros: 700 },
    ]);
    assert!(w.costs(&ann).is_err());

    // The owner approves her, and she may ask again.
    assert!(w.people(|id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![], op: AccountOp::SetStatus { user: ann.id, status: Status::Approved } })).is_ok());
    assert_eq!(w.question(&ann, &chat, "And mercy?"), Ok(Answer::Asking(AskAnswer::Asked)));
}
