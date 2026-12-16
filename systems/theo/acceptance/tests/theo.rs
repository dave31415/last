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
    fn listed_on(&self, _: &[Reference]) -> Vec<OnPassage> {
        vec![OnPassage { place: "calvin-rom.8".into(), work: "calvin-rom".into(), sermon: false, author: "John Calvin".into(), title: "Commentary on Romans".into(), span: "Romans 8".into(), citation: "Calvin on Romans 8".into(), words: 4, marks: Marks::default() }]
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

/// A library of two works, one of them kept to the owner, for the agent's lookups. It leaves out
/// what it is told to and names every work its text drew on; `leak` stands for a fault in it,
/// where a work comes back although it was to be left out.
struct TwoWorks;
impl TwoWorks {
    const WORKS: [(&'static str, bool); 2] = [("wcf", false), ("hodge", true)];
    fn marks(owner_only: bool) -> Marks { Marks { owner_only, others_only: false, not_for_models: false } }
}
impl Library for TwoWorks {
    fn works(&self) -> Vec<Work> {
        Self::WORKS.iter().map(|(place, owners)| Work { place: place.to_string(), shelf: "standards".into(), title: place.to_string(), author: String::new(), covers: String::new(), marks: Self::marks(*owners) }).collect()
    }
    fn agent_lookup(&self, words: &[String], leave_out: &[String]) -> AgentFound {
        let leak = words.first().is_some_and(|w| w == "leak");
        let drawn: Vec<(String, Marks)> = Self::WORKS.iter().filter(|(place, _)| leak || !leave_out.iter().any(|w| w == place)).map(|(place, owners)| (place.to_string(), Self::marks(*owners))).collect();
        AgentFound { text: drawn.iter().map(|(place, _)| format!("- `{place}.1` on {}\n", words.join(" "))).collect(), works: drawn }
    }
}

impl World {
    fn new() -> Self {
        Self::with(Box::new(Shelf))
    }
    fn with(library: Box<dyn Library>) -> Self {
        World { sys: System::new(library), now: T, last_id: 0, people: vec![], replies: vec![], events: vec![], agent: vec![] }
    }
    /// The agent asks for a lookup in a chat; what it is handed back.
    fn agent_asks(&mut self, chat: &str, lookup: u64, command: &str) -> String {
        self.now += 1;
        let before = self.agent.len();
        self.deliver(RootIn::AgentEvents(AgentEvent { chat: chat.into(), now_ms: self.now * 1000, report: AgentReport::Asks { lookup, command: command.into() } }));
        match &self.agent[before..] {
            [AgentCommand::Found { chat: to, lookup: n, text }] if to == chat && *n == lookup => text.clone(),
            other => panic!("one answer to the lookup, and nothing else: {other:?}"),
        }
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
                    | RootOut::SettingsRequestsReply(r) | RootOut::UsageRequestsReply(r) | RootOut::LogRequestsReply(r) | RootOut::CostRequestsReply(r) | RootOut::OverviewRequestsReply(r) => self.people.push(r),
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
    fn agent_fails(&mut self, chat: &str, why: &str) {
        self.now += 1;
        let report = AgentReport::Finished { cost_micros: None, model_ms: None, steps: 0, reused: Reused::None, error: Some(why.into()) };
        self.deliver(RootIn::AgentEvents(AgentEvent { chat: chat.into(), now_ms: self.now * 1000, report }));
    }
    fn open_chat(&mut self, reader: &Reader, seed: u8) -> String {
        let reader = reader.clone();
        match self.ask(|id, now| RootIn::ChatRequests(ChatRequest { id, now, reader, op: ChatOp::Open { random: vec![seed; 16], settings: Settings::default() } })) { Ok(Answer::Asking(AskAnswer::Chat(chat))) => chat, other => panic!("{other:?}") }
    }
    /// One of the owner's pages that draws on several parts.
    fn overview(&mut self, reader: &Reader, op: OverviewOp) -> Result<PeopleAnswer, String> {
        let reader = reader.clone();
        self.people(|id, now| RootIn::OverviewRequests(OverviewRequest { id, now, reader, op }))
    }
    fn attention(&mut self, reader: &Reader, op: OverviewOp) -> AttentionReport {
        match self.overview(reader, op) { Ok(PeopleAnswer::Attention(a)) => a, other => panic!("{other:?}") }
    }
    fn usage(&mut self, op: UsageOp) -> Result<PeopleAnswer, String> {
        self.people(|id, now| RootIn::UsageRequests(UsageRequest { id, now, op }))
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
    // She is told which writing to follow; by the time she looks, the model (which answers at once here) has finished it.
    let Ok(Answer::Study(StudyAnswer::Writing(writing))) = summary else { panic!("{summary:?}") };
    let reader = ann.clone();
    let followed = w.ask(|id, now| RootIn::ChapterSummaryRequests(ChapterSummaryRequest { id, now, reader, op: ChapterSummaryOp::Follow { writing, after: 0 } }));
    assert!(matches!(followed, Ok(Answer::Study(StudyAnswer::SoFar(so_far))) if so_far.more == "Notes on the chapter." && so_far.ended && so_far.error.is_none()));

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

/// The owner's pages cut across the parts: the chats and feedback and public links are kept by
/// conversations, the names, the sign-in log and the money by readers. Nothing outside Theo puts
/// them together: each page is one request and one reply.
#[test]
fn the_owners_pages_are_put_together_inside_theo() {
    let mut w = World::new();
    w.create("david", Role::Owner, Status::Approved);
    w.create("ann", Role::Friend, Status::Trial);
    let (david, ann) = (w.sign_in("david"), w.sign_in("ann"));
    assert!(w.usage(UsageOp::SetLimits(vec![("trial_questions".into(), 1)])).is_ok());
    // Nothing is waiting in a new Theo.
    assert_eq!(w.attention(&david, OverviewOp::Attention).total(), 0);

    // ---- who is using Theo now: the chats are conversations', the names readers'.
    let anns = w.open_chat(&ann, 3);
    let davids = w.open_chat(&david, 4);
    assert_eq!(w.question(&ann, &anns, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
    w.now += 20;
    let Ok(PeopleAnswer::HappeningNow(now)) = w.overview(&david, OverviewOp::HappeningNow) else { panic!() };
    assert_eq!(now.answering, [NowAnswering { name: "ann Smith".into(), question: "What is grace?".into(), seconds: 20 }]);
    assert_eq!(now.open, [NowOpen { name: "david Smith".into(), idle_seconds: 20, questions: 0, asleep: true }]);
    // Both signed in at the same moment, so either may come first.
    let mut recent: Vec<&str> = now.recent.iter().map(|p| p.account.name.as_str()).collect();
    recent.sort();
    assert_eq!(recent, ["ann Smith", "david Smith"]);
    // Ann is refused all of it, and the refusal changes nothing.
    for op in [OverviewOp::Attention, OverviewOp::MarkSeen(SeenList::Answers), OverviewOp::HappeningNow, OverviewOp::PublicLinks] {
        assert_eq!(w.overview(&ann, op), Err("Only the owner can do that.".into()));
    }

    // ---- how answers ended: Ann's finishes, the owner's own fails.
    w.agent_answers(&anns, "Grace is unmerited favour.", 80_000);
    assert_eq!(w.question(&david, &davids, "And mercy?"), Ok(Answer::Asking(AskAnswer::Asked)));
    w.agent_fails(&davids, "The agent broke.");
    let reader = david.clone();
    let Ok(PeopleAnswer::AnswerReport(answers)) = w.usage(UsageOp::Answers { reader, days: 7 }) else { panic!() };
    assert_eq!(answers.counts, AnswerCounts { finished: 1, failed: 1, stopped: 0, empty: 0 });
    assert_eq!(answers.problems.iter().map(|p| (p.who.as_str(), p.kind, p.outcome.clone())).collect::<Vec<_>>(), [("david Smith", AskKind::Answer, Outcome::Failed("The agent broke.".into()))]);
    let reader = ann.clone();
    assert_eq!(w.usage(UsageOp::Answers { reader, days: 7 }), Err("Only the owner can do that.".into()));

    // ---- what is waiting: Ann has used her one free question, sends feedback, and someone fails to sign in.
    let reader = ann.clone();
    let op = FeedbackOp::Message { kind: FeedbackKind::Suggestion, text: "More maps, please.".into(), about: None };
    assert!(w.ask(|id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name: "ann Smith".into(), username: "ann".into(), op })).is_ok());
    assert!(w.people(|id, now| RootIn::LogRequests(LogRequest { id, now, op: LogOp::Record { kind: EventKind::LoginFailed, address: "1.2.3.4".into(), who: "ann".into(), detail: String::new() } })).is_ok());
    assert!(w.people(|id, now| RootIn::LogRequests(LogRequest { id, now, op: LogOp::Record { kind: EventKind::SignUp, address: "1.2.3.4".into(), who: "bob".into(), detail: String::new() } })).is_ok());
    let a = w.attention(&david, OverviewOp::Attention);
    assert_eq!(a, AttentionReport { waiting: 1, feedback: 1, answers: 1, signins: 1, signups: 1, seen_answers: None, seen_signins: None, seen_signups: None });
    // It agrees with each part asked on its own.
    let Ok(PeopleAnswer::People(people)) = w.usage(UsageOp::People) else { panic!() };
    assert_eq!(people.iter().filter(|p| p.waiting).count(), 1);
    let reader = david.clone();
    let Ok(Answer::Feedback(FeedbackAnswer::Entries(open))) = w.ask(|id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name: String::new(), username: String::new(), op: FeedbackOp::All { days: None, open_only: true } })) else { panic!() };
    assert_eq!(open.len(), 1);
    // The owner looks at the answers, and deals with the feedback: neither is counted any more.
    w.now += 5;
    let seen_at = w.now;
    let a = w.attention(&david, OverviewOp::MarkSeen(SeenList::Answers));
    assert_eq!((a.answers, a.seen_answers, a.total()), (0, Some(seen_at), 4));
    let reader = david.clone();
    assert!(w.ask(|id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name: String::new(), username: String::new(), op: FeedbackOp::MarkDealtWith { entry: open[0].entry, dealt_with: true } })).is_ok());
    let a = w.attention(&david, OverviewOp::Attention);
    assert_eq!((a.feedback, a.answers, a.total()), (0, 0, 3));

    // ---- every public link, with who made it.
    let reader = Some(ann.clone());
    let made = w.ask(|id, now| RootIn::LinkRequests(LinkRequest { id, now, reader, op: LinkOp::Make { conversation: anns.clone(), question: "What is grace?".into(), earlier: true, extended: false, random: vec![5; 16] } }));
    let Ok(Answer::Link(LinkAnswer::Made(key))) = made else { panic!("{made:?}") };
    for _ in 0..2 {
        let key = key.clone();
        assert!(w.ask(|id, now| RootIn::LinkRequests(LinkRequest { id, now, reader: None, op: LinkOp::Page { key, draw: true } })).is_ok());
    }
    let Ok(PeopleAnswer::PublicLinks(links)) = w.overview(&david, OverviewOp::PublicLinks) else { panic!() };
    assert_eq!(links.iter().map(|l| (l.key.as_str(), l.title.as_str(), l.questions, l.views, l.name.as_deref())).collect::<Vec<_>>(), [(key.as_str(), "What is grace?", 1, 2, Some("ann Smith"))]);

    // ---- what it cost, day by day, with names; and Ann's own.
    let reader = david.clone();
    let Ok(PeopleAnswer::CostReport(report)) = w.usage(UsageOp::Costs { reader, days: 7 }) else { panic!() };
    assert_eq!(report.total, CostSum { count: 2, unpriced: 1, cost_micros: 80_000 });
    assert_eq!(report.readers.iter().map(|r| (r.name.as_str(), r.username.as_deref(), r.questions, r.sum.cost_micros)).collect::<Vec<_>>(), [("ann Smith", Some("ann"), 1, 80_000), ("david Smith", Some("david"), 1, 0)]);
    assert_eq!(report.daily, [(w.now / DAY, report.total)]);
    assert_eq!(report.speed.iter().map(|s| (s.kind, s.answers)).collect::<Vec<_>>(), [(AskKind::Answer, 1)], "the failed answer is left out");
    let reader = ann.clone();
    let Ok(PeopleAnswer::MyUsage(mine)) = w.usage(UsageOp::MyCosts { reader, days: 30 }) else { panic!() };
    assert_eq!((mine.questions, mine.report.total.cost_micros, mine.allowance), (1, 80_000, Allowance { kind: AllowanceKind::Trial, used: 1, limit: Some(1) }));
    assert_eq!(mine.report.readers.len(), 1, "only her own");
}

/// A lookup the agent asks for goes in at Theo's border as a report from the agent and comes
/// back out as an instruction to it; which works it may draw on is decided in between, by the
/// reader the chat belongs to.
#[test]
fn a_lookup_the_agent_asks_for_is_answered_for_the_chats_reader() {
    let mut w = World::with(Box::new(TwoWorks));
    w.create("david", Role::Owner, Status::Approved);
    w.create("ann", Role::Friend, Status::Approved);
    let (david, ann) = (w.sign_in("david"), w.sign_in("ann"));
    let (anns, davids) = (w.open_chat(&ann, 3), w.open_chat(&david, 4));

    // Before a question is asked no answer is being written, so nothing is looked up.
    assert_eq!(w.agent_asks(&anns, 1, "st search grace"), "Error: No answer is being written in this chat, so nothing was looked up.\n");

    assert_eq!(w.question(&ann, &anns, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
    assert_eq!(w.question(&david, &davids, "What is grace?"), Ok(Answer::Asking(AskAnswer::Asked)));
    assert!(matches!(w.agent.last(), Some(AgentCommand::Ask { chat, reader, .. }) if *chat == davids && reader.owner));

    // Ann's agent is given the work she may see; the owner's work is left out of what it is handed.
    assert_eq!(w.agent_asks(&anns, 2, "st search grace -k 1"), "- `wcf.1` on search grace -k 1\n");
    // The owner's agent, asking the same, is given both.
    assert_eq!(w.agent_asks(&davids, 2, "st search grace -k 1"), "- `wcf.1` on search grace -k 1\n- `hodge.1` on search grace -k 1\n");
    // If the library hands back a work it was told to leave out, none of the text reaches Ann's agent.
    let leaked = w.agent_asks(&anns, 3, "st leak");
    assert_eq!(leaked, "Error: Nothing in this library answers that lookup.\n");
    assert!(w.agent_asks(&davids, 3, "st leak").contains("hodge.1"));

    // The lookups disturb nothing: both answers still end as usual.
    w.agent_answers(&anns, "Grace is unmerited favour.", 80_000);
    assert!(matches!(&w.events.last().unwrap().what, PieceKind::Closed(c) if c.answer == "Grace is unmerited favour."));
    // Once the answer has ended, a late lookup in that chat is refused again.
    assert!(w.agent_asks(&anns, 4, "st search grace").starts_with("Error: No answer is being written"));
}
