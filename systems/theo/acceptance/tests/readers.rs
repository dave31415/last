//! The whole of readers (membership, site, usage, log, costs) through its real wiring. The test plays the outside world: it stamps the time
//! and random bytes on each request, and stands in for the password hasher.

use shared::*;
use g_readers::{RootIn, RootOut, System};

const GOOD: &str = "correct horse battery";
const T: u64 = 1_000 * DAY;

struct World {
    sys: System,
    now: u64,
    last_id: u64,
    seed: u8,
    hasher_calls: u32,
    /// Replies to conversations, which this test also plays.
    allowed: Vec<AllowanceReply>,
}

impl World {
    fn new() -> Self {
        World { sys: System::new(), now: T, last_id: 0, seed: 0, hasher_calls: 0, allowed: vec![] }
    }
    fn id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
    fn random(&mut self) -> Vec<u8> {
        self.seed = self.seed.wrapping_add(17);
        (0..32u8).map(|i| i.wrapping_mul(31).wrapping_add(self.seed)).collect()
    }
    /// Delivers one request and returns its reply, answering the hasher along the way.
    fn send(&mut self, id: u64, msg: RootIn) -> Result<PeopleAnswer, String> {
        let mut pending = self.sys.deliver(msg);
        let mut replies = Vec::new();
        while let Some(out) = pending.pop() {
            match out {
                RootOut::Hasher(req) => {
                    self.hasher_calls += 1;
                    let result = match req.op {
                        HashOp::Hash { password } => HashResult::Hash(format!("hashed<{password}>")),
                        HashOp::Verify { hash, password } => HashResult::Matches(hash == format!("hashed<{password}>")),
                    };
                    pending.extend(self.sys.deliver(RootIn::HasherReply(HasherAnswer { id: req.id, result })));
                }
                RootOut::AccountRequestsReply(r) | RootOut::SessionRequestsReply(r) | RootOut::JoiningRequestsReply(r) | RootOut::PreferenceRequestsReply(r)
                | RootOut::SettingsRequestsReply(r) | RootOut::UsageRequestsReply(r) | RootOut::LogRequestsReply(r) | RootOut::CostRequestsReply(r) | RootOut::OverviewRequestsReply(r) => replies.push(r),
                RootOut::ChatAllowanceReply(r) => self.allowed.push(r),
                // The overview asks conversations, which this test plays: two pieces of feedback wait, no chat is open, there are no links.
                RootOut::Feedback(req) => {
                    let entry = |entry| FeedbackEntry { entry, at: 0, reader: 0, name: String::new(), username: String::new(), kind: FeedbackKind::Other, conversation: None, question: String::new(), answer: String::new(), rating: None, text: "?".into(), dealt_with: false };
                    pending.extend(self.sys.deliver(RootIn::FeedbackReply(Reply { id: req.id, result: Ok(Answer::Feedback(FeedbackAnswer::Entries(vec![entry(1), entry(2)]))) })));
                }
                RootOut::OpenChats(req) => pending.extend(self.sys.deliver(RootIn::OpenChatsReply(Reply { id: req.id, result: Ok(Answer::Asking(AskAnswer::RightNow(RightNow::default()))) }))),
                RootOut::PublicLinks(req) => pending.extend(self.sys.deliver(RootIn::PublicLinksReply(AllLinksReply { id: req.id, result: Ok(vec![]) }))),
            }
        }
        assert_eq!(replies.len(), 1, "every request gets exactly one reply");
        assert_eq!(replies[0].id, id, "and the reply carries the request's number");
        replies.remove(0).result
    }
    fn account(&mut self, op: AccountOp) -> Result<PeopleAnswer, String> {
        let (id, now, random) = (self.id(), self.now, self.random());
        self.send(id, RootIn::AccountRequests(AccountRequest { id, now, random, op }))
    }
    fn session(&mut self, op: SessionOp) -> Result<PeopleAnswer, String> {
        let (id, now, random) = (self.id(), self.now, self.random());
        self.send(id, RootIn::SessionRequests(SessionRequest { id, now, random, op }))
    }
    fn join(&mut self, op: JoinOp) -> Result<PeopleAnswer, String> {
        let (id, now, random) = (self.id(), self.now, self.random());
        self.send(id, RootIn::JoiningRequests(JoinRequest { id, now, random, op }))
    }
    fn usage(&mut self, op: UsageOp) -> Result<PeopleAnswer, String> {
        let (id, now) = (self.id(), self.now);
        self.send(id, RootIn::UsageRequests(UsageRequest { id, now, op }))
    }
    fn prefs(&mut self, op: PrefOp) -> Result<PeopleAnswer, String> {
        let (id, now) = (self.id(), self.now);
        self.send(id, RootIn::PreferenceRequests(PreferenceRequest { id, now, op }))
    }
    fn log(&mut self, op: LogOp) -> Result<PeopleAnswer, String> {
        let (id, now) = (self.id(), self.now);
        self.send(id, RootIn::LogRequests(LogRequest { id, now, op }))
    }
    fn site(&mut self, op: SiteOp) -> Result<PeopleAnswer, String> {
        let (id, now) = (self.id(), self.now);
        self.send(id, RootIn::SettingsRequests(SiteRequest { id, now, op }))
    }

    // What the web pages would do, in terms of the above.
    fn create(&mut self, username: &str, role: Role, status: Status) -> Account {
        match self.account(AccountOp::Create { username: username.into(), name: "Some Person".into(), password: GOOD.into(), role, status }) {
            Ok(PeopleAnswer::Account(a)) => a,
            other => panic!("{other:?}"),
        }
    }
    /// Check the password, then start a session: the two steps the sign-in page takes.
    fn sign_in(&mut self, username: &str, password: &str) -> Option<String> {
        let Ok(PeopleAnswer::MaybeAccount(Some(account))) = self.account(AccountOp::Authenticate { username: username.into(), password: password.into() }) else { return None };
        match self.session(SessionOp::SignIn { user: account.id }) {
            Ok(PeopleAnswer::Text(token)) => Some(token),
            other => panic!("{other:?}"),
        }
    }
    fn whose(&mut self, token: &str) -> Option<Account> {
        match self.session(SessionOp::UserFor { token: token.into() }) {
            Ok(PeopleAnswer::MaybeAccount(a)) => a,
            other => panic!("{other:?}"),
        }
    }
    fn allowance(&mut self, user: u64) -> Allowance {
        match self.usage(UsageOp::Allowance { user }) {
            Ok(PeopleAnswer::Allowance(a)) => a,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn an_invitation_becomes_an_account_that_can_sign_in() {
    let mut w = World::new();
    let Ok(PeopleAnswer::Text(code)) = w.join(JoinOp::Invite { role: Role::Friend, note: "for Ann".into(), days: None }) else { panic!() };
    let Ok(PeopleAnswer::Account(ann)) = w.join(JoinOp::Accept { code: code.to_lowercase(), username: "ann".into(), name: "Ann  Lee".into(), password: GOOD.into(), country: String::new() }) else { panic!() };
    assert_eq!((ann.name.as_str(), ann.status, ann.role), ("Ann Lee", Status::Approved, Role::Friend));
    assert_eq!(w.join(JoinOp::Invitation { code: code.clone() }), Ok(PeopleAnswer::Invitation(None)), "the invitation is used up");
    assert!(matches!(w.join(JoinOp::Accept { code, username: "bea".into(), name: "Bea".into(), password: GOOD.into(), country: String::new() }), Ok(PeopleAnswer::Refused(_))));

    assert_eq!(w.sign_in("ann", "wrong password"), None);
    let token = w.sign_in("ann", GOOD).expect("signs in");
    assert_eq!(w.whose(&token).map(|a| a.username), Some("ann".into()));
    // Usage learned of the new account without being asked to look it up.
    assert_eq!(w.allowance(ann.id), Allowance { kind: AllowanceKind::Daily, used: 0, limit: Some(10) });
}

#[test]
fn an_accept_that_fails_leaves_the_invitation_usable() {
    let mut w = World::new();
    w.create("ann", Role::Friend, Status::Approved);
    let Ok(PeopleAnswer::Text(code)) = w.join(JoinOp::Invite { role: Role::Friend, note: String::new(), days: None }) else { panic!() };
    let taken = w.join(JoinOp::Accept { code: code.clone(), username: "ann".into(), name: "Other Ann".into(), password: GOOD.into(), country: String::new() });
    assert!(matches!(taken, Ok(PeopleAnswer::Refused(r)) if r.why == "That username is taken."));
    let weak = w.join(JoinOp::Accept { code: code.clone(), username: "bea".into(), name: "Bea".into(), password: "password12345".into(), country: String::new() });
    assert!(matches!(weak, Ok(PeopleAnswer::Refused(r)) if r.why == TOO_EASY));
    assert!(matches!(w.join(JoinOp::Invitation { code: code.clone() }), Ok(PeopleAnswer::Invitation(Some(_)))));
    assert!(w.join(JoinOp::Accept { code, username: "bea".into(), name: "Bea".into(), password: GOOD.into(), country: String::new() }).is_ok());
}

#[test]
fn a_new_password_signs_out_every_device() {
    let mut w = World::new();
    w.create("ann", Role::Friend, Status::Approved);
    w.create("bea", Role::Friend, Status::Approved);
    let phone = w.sign_in("ann", GOOD).unwrap();
    let laptop = w.sign_in("ann", GOOD).unwrap();
    let other = w.sign_in("bea", GOOD).unwrap();
    assert_eq!(w.account(AccountOp::SetPassword { username: "ann".into(), password: "another fine phrase".into() }), Ok(PeopleAnswer::Done));
    assert!(w.whose(&phone).is_none() && w.whose(&laptop).is_none(), "both of Ann's devices are signed out");
    assert!(w.whose(&other).is_some(), "Bea is not");
    assert_eq!(w.sign_in("ann", GOOD), None, "the old password no longer works");
    assert!(w.sign_in("ann", "another fine phrase").is_some());
}

#[test]
fn a_disabled_account_is_signed_out_and_cannot_sign_in() {
    let mut w = World::new();
    w.create("ann", Role::Friend, Status::Approved);
    let token = w.sign_in("ann", GOOD).unwrap();
    assert_eq!(w.account(AccountOp::SetDisabled { username: "ann".into(), disabled: true }), Ok(PeopleAnswer::Done));
    assert!(w.whose(&token).is_none());
    assert_eq!(w.sign_in("ann", GOOD), None);
    w.account(AccountOp::SetDisabled { username: "ann".into(), disabled: false }).unwrap();
    assert!(w.whose(&token).is_none(), "enabling the account again does not bring old sign-ins back");
    assert!(w.sign_in("ann", GOOD).is_some());
}

#[test]
fn sign_up_gives_a_trial_and_approval_starts_the_daily_allowance() {
    let mut w = World::new();
    w.create("dave", Role::Owner, Status::Approved);
    w.join(JoinOp::SetQuestion { question: String::new(), answer: "Main Street".into() }).unwrap();
    w.usage(UsageOp::SetLimits(vec![("trial_questions".into(), 2), ("daily_questions".into(), 5)])).unwrap();
    let Ok(PeopleAnswer::Account(bea)) = w.join(JoinOp::SignUp { email: "Bea@Example.org".into(), name: "Bea".into(), password: GOOD.into(), answer: "99 main st".into(), address: "1.2.3.4".into(), country: String::new() }) else { panic!() };
    assert_eq!((bea.username.as_str(), bea.status), ("bea@example.org", Status::Trial));
    assert_eq!(w.join(JoinOp::SignUp { email: "bea@example.org".into(), name: "Bea".into(), password: GOOD.into(), answer: "main".into(), address: "1.2.3.4".into(), country: String::new() }).map(|a| match a { PeopleAnswer::Refused(r) => r.why, other => format!("{other:?}") }), Ok("There's already an account with that email address. Sign in instead.".into()));

    for _ in 0..2 {
        w.usage(UsageOp::UseQuestion { user: bea.id, kind: "answer".into() }).unwrap();
    }
    assert_eq!(w.allowance(bea.id), Allowance { kind: AllowanceKind::Trial, used: 2, limit: Some(2) });
    let Ok(PeopleAnswer::People(people)) = w.usage(UsageOp::People) else { panic!() };
    assert_eq!(people.iter().filter(|p| p.waiting).map(|p| p.account.username.as_str()).collect::<Vec<_>>(), ["bea@example.org"], "she is shown as waiting for the owner");

    w.now += 60;
    w.account(AccountOp::SetStatus { user: bea.id, status: Status::Approved }).unwrap();
    w.now += 60;
    assert_eq!(w.allowance(bea.id), Allowance { kind: AllowanceKind::Daily, used: 0, limit: Some(5) }, "the free questions do not count against her first day");
    w.account(AccountOp::SetLimit { user: bea.id, limit: Some(1) }).unwrap();
    assert_eq!(w.allowance(bea.id).limit, Some(1), "her own limit replaces the default");
    assert_eq!(w.allowance(1), Allowance { kind: AllowanceKind::None, used: 0, limit: None }, "the owner has no limit");
}

#[test]
fn being_active_is_noticed_and_reaches_the_admin_list() {
    let mut w = World::new();
    let ann = w.create("ann", Role::Friend, Status::Approved);
    w.create("bea", Role::Friend, Status::Approved);
    let token = w.sign_in("ann", GOOD).unwrap();
    w.now += 500;
    assert!(w.whose(&token).is_some());
    let Ok(PeopleAnswer::Active(active)) = w.usage(UsageOp::RecentlyActive { hours: 24 }) else { panic!() };
    assert_eq!(active.iter().map(|p| (p.account.id, p.account.last_seen)).collect::<Vec<_>>(), [(ann.id, Some(T + 500))], "only Ann was seen, and when");
    let Ok(PeopleAnswer::Accounts(all)) = w.account(AccountOp::Users) else { panic!() };
    assert_eq!(all[0].last_seen, Some(T + 500));
}

#[test]
fn settings_follow_the_reader_and_old_accounts_adopt_once() {
    let mut w = World::new();
    let old = w.create("old", Role::Friend, Status::Approved);
    w.now += 100;
    w.prefs(PrefOp::MarkMoved).unwrap();
    w.now += 100;
    let new = w.create("new", Role::Friend, Status::Approved);
    assert_eq!(w.prefs(PrefOp::Adopts { user: old.id }), Ok(PeopleAnswer::Flag(true)));
    assert_eq!(w.prefs(PrefOp::Adopts { user: new.id }), Ok(PeopleAnswer::Flag(false)));
    w.prefs(PrefOp::Set { user: old.id, value: vec![Pref { key: "answer".into(), value: "{}".into() }, Pref { key: "theme".into(), value: "dark".into() }] }).unwrap();
    assert_eq!(w.prefs(PrefOp::Get { user: old.id }), Ok(PeopleAnswer::Prefs(Some(vec![Pref { key: "answer".into(), value: "{}".into() }]))));
    assert_eq!(w.prefs(PrefOp::Adopts { user: old.id }), Ok(PeopleAnswer::Flag(false)));
}

#[test]
fn checking_a_password_always_costs_the_hasher_one_call() {
    let mut w = World::new();
    w.create("ann", Role::Friend, Status::Approved);
    for (username, password) in [("ann", GOOD), ("ann", "wrong"), ("nobody", GOOD)] {
        let before = w.hasher_calls;
        w.account(AccountOp::Authenticate { username: username.into(), password: password.into() }).unwrap();
        assert_eq!(w.hasher_calls - before, 1, "{username}");
    }
}

/// The diagram says site and log each stand alone, and that only membership reaches usage.
/// The trace of delivered messages shows the same thing.
#[test]
fn messages_travel_only_along_the_drawn_wires() {
    let mut w = World::new();
    w.create("ann", Role::Friend, Status::Approved);
    let mark = w.sys.trace.len();
    w.log(LogOp::Record { kind: EventKind::SignUp, address: "1.2.3.4".into(), who: "ann".into(), detail: String::new() }).unwrap();
    w.site(SiteOp::SetLimits(vec![("signups_per_day".into(), 9)])).unwrap();
    let lines = &w.sys.trace[mark..];
    assert_eq!(lines.len(), 4, "each request went to one part and its reply came straight back: {lines:#?}");
    assert!(lines.iter().all(|l| l.contains("log.") || l.contains("site.")));

    // Creating an account reaches joining's neighbours by announcement, and nothing reaches site or log.
    let mark = w.sys.trace.len();
    w.create("bea", Role::Friend, Status::Approved);
    let lines = w.sys.trace[mark..].join("\n");
    for expected in ["membership/accounts.account_events -> readers/usage.account_events", "membership/accounts.account_events -> readers/membership/sessions.account_events", "membership/accounts.account_events -> readers/membership/preferences.account_events", "membership/accounts.hasher -> (outside).hasher"] {
        assert!(lines.contains(expected), "missing {expected} in:\n{lines}");
    }
    assert!(!lines.contains("site.") && !lines.contains("log."), "{lines}");
}

#[test]
fn questions_reported_by_conversations_use_up_the_allowance_and_reach_the_costs() {
    let mut w = World::new();
    let owner = w.create("david", Role::Owner, Status::Approved);
    let ann = w.create("ann", Role::Friend, Status::Trial);
    assert!(w.usage(UsageOp::SetLimits(vec![("trial_questions".into(), 2)])).is_ok());
    // Conversations asks before each question, and reports each one when its answer has ended.
    let mut may_ask = |w: &mut World| {
        let id = w.id();
        let out = w.sys.deliver(RootIn::ChatAllowance(AllowanceRequest { id, now: w.now, reader: ann.id, op: AllowanceOp::MayAsk }));
        let [RootOut::ChatAllowanceReply(reply)] = &out[..] else { panic!("{out:?}") };
        reply.allowed.clone()
    };
    for (left, cost) in [(2, Some(80_000)), (1, None)] {
        assert_eq!(may_ask(&mut w), Ok(Some(left)));
        let id = w.id();
        let out = w.sys.deliver(RootIn::ChatAllowance(AllowanceRequest { id, now: w.now, reader: ann.id, op: AllowanceOp::Asked { kind: AskKind::Answer, cost_micros: cost } }));
        assert_eq!(out.len(), 1, "only the reply leaves readers; the cost goes to costs inside: {out:?}");
    }
    assert!(may_ask(&mut w).unwrap_err().starts_with("You've used your 2 free questions. Some Person has been asked to approve"));
    // The admin page shows her waiting, and approving her lets her ask again.
    let Ok(PeopleAnswer::People(people)) = w.usage(UsageOp::People) else { panic!() };
    assert!(people.iter().any(|p| p.account.id == ann.id && p.waiting && p.total == 2));
    assert!(w.account(AccountOp::SetStatus { user: ann.id, status: Status::Approved }).is_ok());
    assert_eq!(may_ask(&mut w), Ok(Some(10)));
    // A study aid's cost arrives from the Bible reader, and the owner sees the whole account.
    assert!(w.sys.deliver(RootIn::WritingUsage(UsageReport { at: w.now, reader: Some(ann.id), kind: WritingKind::Explanation, cost_micros: 300 })).is_empty());
    let (id, now) = (w.id(), w.now);
    let costs = w.send(id, RootIn::CostRequests(CostRequest { id, now, reader: Reader { id: owner.id, owner: true }, op: CostOp::Totals { days: 7 } }));
    assert_eq!(costs, Ok(PeopleAnswer::Costs(vec![
        CostLine { reader: Some(ann.id), what: CostFor::Answers, count: 2, unpriced: 1, cost_micros: 80_000 },
        CostLine { reader: Some(ann.id), what: CostFor::StudyAids, count: 1, unpriced: 0, cost_micros: 300 },
    ])));
    let (id, now) = (w.id(), w.now);
    assert!(w.send(id, RootIn::CostRequests(CostRequest { id, now, reader: Reader { id: ann.id, owner: false }, op: CostOp::Totals { days: 7 } })).is_err());
    // The owner's table of people: usage asks costs inside readers, and one reply comes out, with each
    // person's questions beside what they have cost. It agrees with the two asked for apart.
    let Ok(PeopleAnswer::Roster(table)) = w.usage(UsageOp::Roster { reader: Reader { id: owner.id, owner: true }, days: 7 }) else { panic!() };
    let Ok(PeopleAnswer::People(people)) = w.usage(UsageOp::People) else { panic!() };
    assert_eq!(table.iter().map(|l| l.person.clone()).collect::<Vec<_>>(), people);
    assert_eq!(table.iter().map(|l| (l.person.account.id, l.person.total, l.cost_micros, l.unpriced)).collect::<Vec<_>>(), [(owner.id, 0, 0, 0), (ann.id, 2, 80_300, 1)]);
    // A shorter stretch holds less money and the same people.
    w.now += 3 * DAY;
    let Ok(PeopleAnswer::Roster(later)) = w.usage(UsageOp::Roster { reader: Reader { id: owner.id, owner: true }, days: 1 }) else { panic!() };
    assert_eq!(later.iter().map(|l| (l.person.total, l.cost_micros)).collect::<Vec<_>>(), [(0, 0), (2, 0)]);
    // Anyone else is refused by costs, in its words, through usage.
    assert_eq!(w.usage(UsageOp::Roster { reader: Reader { id: ann.id, owner: false }, days: 7 }), Err("Only the owner can do that.".into()));
}

/// What is waiting for the owner, through the real wiring of readers: the overview asks usage (which
/// asks costs), the log, and conversations (played by this test), and one reply comes out.
#[test]
fn what_is_waiting_for_the_owner_is_gathered_inside_readers() {
    let mut w = World::new();
    let owner = w.create("david", Role::Owner, Status::Approved);
    let ann = w.create("ann", Role::Friend, Status::Trial);
    let david = Reader { id: owner.id, owner: true };
    assert!(w.usage(UsageOp::SetLimits(vec![("trial_questions".into(), 1)])).is_ok());
    // Conversations reports a question of Ann's, and that its answer wrote nothing.
    for op in [AllowanceOp::Ended { kind: AskKind::Answer, outcome: Outcome::Empty, timing: Timing::default(), reused: Reused::None }, AllowanceOp::Asked { kind: AskKind::Answer, cost_micros: Some(50_000) }] {
        let id = w.id();
        let out = w.sys.deliver(RootIn::ChatAllowance(AllowanceRequest { id, now: w.now, reader: ann.id, op }));
        assert_eq!(out.len(), 1, "only the acknowledgement leaves readers: {out:?}");
    }
    assert!(w.log(LogOp::Record { kind: EventKind::Blocked, address: "9.9.9.9".into(), who: "x".into(), detail: String::new() }).is_ok());
    w.now += 60;
    let overview = |w: &mut World, reader: &Reader, op: OverviewOp| {
        let (id, now) = (w.id(), w.now);
        w.send(id, RootIn::OverviewRequests(OverviewRequest { id, now, reader: reader.clone(), op }))
    };
    // Ann waits (her one free question is used), two pieces of feedback, one answer gone wrong, one sign-in problem.
    let Ok(PeopleAnswer::Attention(a)) = overview(&mut w, &david, OverviewOp::Attention) else { panic!() };
    assert_eq!((a.waiting, a.feedback, a.answers, a.signins, a.signups, a.total()), (1, 2, 1, 1, 0, 5));
    // It agrees with the parts asked apart.
    let Ok(PeopleAnswer::AnswerReport(report)) = w.usage(UsageOp::Answers { reader: david.clone(), days: 7 }) else { panic!() };
    assert_eq!(report.problems.iter().map(|p| (p.who.as_str(), p.outcome.clone())).collect::<Vec<_>>(), [("Some Person", Outcome::Empty)]);
    let Ok(PeopleAnswer::Events(events)) = w.log(LogOp::Events { days: 7, most: 200 }) else { panic!() };
    assert_eq!(events.len(), 1);
    // Looked at, they are not counted again; that is remembered.
    let seen_at = w.now;
    let Ok(PeopleAnswer::Attention(a)) = overview(&mut w, &david, OverviewOp::MarkSeen(SeenList::SignIns)) else { panic!() };
    assert_eq!((a.signins, a.answers, a.seen_signins), (0, 1, Some(seen_at)));
    // Anyone else is refused.
    assert_eq!(overview(&mut w, &Reader { id: ann.id, owner: false }, OverviewOp::Attention), Err("Only the owner can do that.".into()));
    // A reader's own usage: asked of usage, which asks costs in her name.
    let Ok(PeopleAnswer::MyUsage(mine)) = w.usage(UsageOp::MyCosts { reader: Reader { id: ann.id, owner: false }, days: 30 }) else { panic!() };
    assert_eq!((mine.questions, mine.report.total.cost_micros, mine.report.daily.len()), (1, 50_000, 1));
}
