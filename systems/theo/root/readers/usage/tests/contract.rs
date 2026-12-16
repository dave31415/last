use c_readers__usage::{step, Caller, In, Out, State};
use shared::{Account, AccountEvent, Allowance, AllowanceKind, CostFor, CostLine, CostOp, CostRequest, PeopleAnswer, PeopleReply, Reader, Role, Status, UsageOp, UsageRequest, DAY};

/// Who asks in these tests. The reply must go back to the same one.
const WHO: Caller = Caller(1);

const T: u64 = 1_000 * DAY;

fn account(id: u64, role: Role, status: Status) -> Account {
    Account { id, username: format!("user{id}"), name: format!("User {id}"), role, status, disabled: false, created: T, last_seen: None, own_limit: None, abroad: false, approved_at: None }
}

fn tell(state: State, account: Account) -> State {
    let (state, out) = step(state, In::AccountEvents(AccountEvent { account, password_changed: false }));
    assert!(out.is_empty(), "an announcement gets no reply");
    state
}

fn ask(state: State, now: u64, op: UsageOp) -> (State, PeopleReply) {
    let (state, out) = step(state, In::Requests(WHO, UsageRequest { id: 11, now, op }));
    match out.as_slice() {
        [Out::RequestsReply(WHO, r)] => { assert_eq!(r.id, 11); (state, r.clone()) }
        other => panic!("expected exactly one reply, got {other:?}"),
    }
}

fn asks(mut state: State, user: u64, times: &[u64]) -> State {
    for t in times {
        state = ask(state, *t, UsageOp::UseQuestion { user, kind: "answer".into() }).0;
    }
    state
}

fn allowance(state: State, now: u64, user: u64) -> (State, Allowance) {
    let (state, r) = ask(state, now, UsageOp::Allowance { user });
    match r.result {
        Ok(PeopleAnswer::Allowance(a)) => (state, a),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_owner_has_no_limit() {
    let s = tell(State::default(), account(1, Role::Owner, Status::Approved));
    let s = asks(s, 1, &[T, T + 1, T + 2]);
    let (_, a) = allowance(s, T + 3, 1);
    assert_eq!(a, Allowance { kind: AllowanceKind::None, used: 3, limit: None });
}

#[test]
fn trial_counts_all_time() {
    let s = tell(State::default(), account(2, Role::Friend, Status::Trial));
    let s = asks(s, 2, &[T, T + 30 * DAY, T + 400 * DAY]);
    let (_, a) = allowance(s, T + 500 * DAY, 2);
    assert_eq!(a, Allowance { kind: AllowanceKind::Trial, used: 3, limit: Some(10) }, "questions from long ago still count on the trial");
}

#[test]
fn approved_counts_one_day_since_approval() {
    // Approved from the start: the last 24 hours.
    let s = tell(State::default(), account(3, Role::Friend, Status::Approved));
    let s = asks(s, 3, &[T, T + 2 * DAY, T + 2 * DAY + 60]);
    let (s, a) = allowance(s, T + 2 * DAY + 120, 3);
    assert_eq!(a, Allowance { kind: AllowanceKind::Daily, used: 2, limit: Some(10) });
    // On the trial, then approved: the free questions do not count against the first day.
    let s = tell(s, account(4, Role::Friend, Status::Trial));
    let s = asks(s, 4, &[T + 3 * DAY, T + 3 * DAY + 10]);
    let mut approved = account(4, Role::Friend, Status::Approved);
    approved.approved_at = Some(T + 3 * DAY + 20);
    let s = tell(s, approved);
    let (s, a) = allowance(s, T + 3 * DAY + 30, 4);
    assert_eq!(a.used, 0, "questions asked before the approval are not counted");
    let s = asks(s, 4, &[T + 3 * DAY + 40]);
    let (_, a) = allowance(s, T + 3 * DAY + 50, 4);
    assert_eq!((a.kind, a.used), (AllowanceKind::Daily, 1));
}

#[test]
fn own_limit_replaces_default() {
    let mut a5 = account(5, Role::Friend, Status::Approved);
    a5.own_limit = Some(3);
    let s = tell(State::default(), a5);
    let (s, a) = allowance(s, T, 5);
    assert_eq!(a.limit, Some(3));
    let s = tell(s, account(5, Role::Friend, Status::Approved));
    let (_, a) = allowance(s, T, 5);
    assert_eq!(a.limit, Some(10), "with no limit of their own, the default applies");
}

#[test]
fn question_limits_default_and_range() {
    let (s, r) = ask(State::default(), T, UsageOp::Limit("daily_questions".into()));
    assert_eq!(r.result, Ok(PeopleAnswer::Number(10)));
    let (s, r) = ask(s, T, UsageOp::Limit("trial_questions".into()));
    assert_eq!(r.result, Ok(PeopleAnswer::Number(10)));
    let (s, r) = ask(s, T, UsageOp::SetLimits(vec![("daily_questions".into(), 25), ("trial_questions".into(), 1001)]));
    assert_eq!(r.result, Err("Free questions must be between 0 and 1000.".into()));
    let (s, r) = ask(s, T, UsageOp::Limit("daily_questions".into()));
    assert_eq!(r.result, Ok(PeopleAnswer::Number(10)), "a refusal changes neither limit");
    let (s, r) = ask(s, T, UsageOp::SetLimits(vec![("daily_questions".into(), 25), ("trial_questions".into(), 0)]));
    assert_eq!(r.result, Ok(PeopleAnswer::Done));
    let s = tell(s, account(6, Role::Friend, Status::Approved));
    let (s, a) = allowance(s, T, 6);
    assert_eq!(a.limit, Some(25));
    let (_, r) = ask(s, T, UsageOp::SetLimits(vec![("max_active".into(), 2)]));
    assert!(r.result.is_err(), "a limit kept by another part is not accepted here");
}

#[test]
fn a_chat_keeps_its_first_owner() {
    let (s, _) = ask(State::default(), T, UsageOp::RecordChat { conversation: "c1".into(), user: 7 });
    let (s, _) = ask(s, T, UsageOp::RecordChat { conversation: "c1".into(), user: 8 });
    let (s, r) = ask(s, T, UsageOp::ChatUsers);
    assert_eq!(r.result, Ok(PeopleAnswer::ChatUsers(vec![("c1".into(), 7)])));
    let (s, r) = ask(s, T, UsageOp::ForgetChat { conversation: "c1".into() });
    assert_eq!(r.result, Ok(PeopleAnswer::Number(1)));
    let (_, r) = ask(s, T, UsageOp::ForgetChat { conversation: "c1".into() });
    assert_eq!(r.result, Ok(PeopleAnswer::Number(0)));
}

#[test]
fn used_up_trials_are_waiting() {
    let s = tell(State::default(), account(1, Role::Owner, Status::Approved));
    let s = tell(s, account(2, Role::Friend, Status::Trial));
    let s = tell(s, account(3, Role::Friend, Status::Trial));
    let mut gone = account(4, Role::Friend, Status::Trial);
    gone.disabled = true;
    let s = tell(s, gone);
    let (s, _) = ask(s, T, UsageOp::SetLimits(vec![("trial_questions".into(), 2)]));
    let s = asks(s, 2, &[T, T + 1]);
    let s = asks(s, 3, &[T]);
    let s = asks(s, 4, &[T, T + 1, T + 2]);
    let (_, r) = ask(s, T + 10, UsageOp::People);
    let Ok(PeopleAnswer::People(people)) = r.result else { panic!() };
    let waiting: Vec<u64> = people.iter().filter(|p| p.waiting).map(|p| p.account.id).collect();
    assert_eq!(waiting, [2], "only the trial account that used all its free questions and is not disabled");
    assert_eq!(people.iter().map(|p| (p.account.id, p.today, p.total)).collect::<Vec<_>>(), [(1, 0, 0), (2, 2, 2), (3, 1, 1), (4, 3, 3)]);
}

#[test]
fn recently_active_lists_the_latest_first() {
    let mut a = account(2, Role::Friend, Status::Approved);
    a.last_seen = Some(T + 100);
    let mut b = account(3, Role::Friend, Status::Approved);
    b.last_seen = Some(T + 200);
    let s = tell(tell(tell(State::default(), a), b), account(4, Role::Friend, Status::Approved));
    let s = asks(s, 2, &[T + 150]);
    let (_, r) = ask(s, T + 300, UsageOp::RecentlyActive { hours: 24 });
    let Ok(PeopleAnswer::Active(list)) = r.result else { panic!() };
    assert_eq!(list.iter().map(|p| (p.account.id, p.questions)).collect::<Vec<_>>(), [(3, 0), (2, 1)]);
}

fn may(state: State, now: u64, reader: u64, op: shared::AllowanceOp) -> (State, Vec<Out>) {
    step(state, In::Allowance(shared::AllowanceRequest { id: 21, now, reader, op }))
}
fn allowed(out: &[Out]) -> Result<Option<u32>, String> {
    let replies: Vec<&shared::AllowanceReply> = out.iter().filter_map(|o| if let Out::AllowanceReply(r) = o { Some(r) } else { None }).collect();
    assert_eq!(replies.len(), 1, "exactly one reply");
    assert_eq!(replies[0].id, 21);
    replies[0].allowed.clone()
}

#[test]
fn a_reader_with_none_left_is_refused() {
    use shared::{AllowanceOp, AskKind};
    let mut state = tell(State::default(), Account { name: "David".into(), ..account(1, Role::Owner, Status::Approved) });
    state = tell(state, account(2, Role::Friend, Status::Trial));
    state = tell(state, Account { approved_at: Some(T), own_limit: Some(2), ..account(3, Role::Friend, Status::Approved) });
    state = ask(state, T, UsageOp::SetLimits(vec![("trial_questions".into(), 1)])).0;

    // On the trial: one free question, then told who has been asked to approve them.
    let (state, out) = may(state, T + 1, 2, AllowanceOp::MayAsk);
    assert_eq!(allowed(&out), Ok(Some(1)));
    let (state, _) = may(state, T + 2, 2, AllowanceOp::Asked { kind: AskKind::Answer, cost_micros: None });
    let (state, out) = may(state, T + 3, 2, AllowanceOp::MayAsk);
    assert_eq!(allowed(&out), Err("You've used your 1 free questions. David has been asked to approve your account; you can carry on asking once that's done.".into()));

    // Approved: two a day, then told when it resets; a day later they may ask again.
    let mut state = state;
    for t in [10, 20] {
        state = may(state, T + t, 3, AllowanceOp::Asked { kind: AskKind::Answer, cost_micros: Some(1) }).0;
    }
    let (state, out) = may(state, T + 30, 3, AllowanceOp::MayAsk);
    assert_eq!(allowed(&out), Err("You've reached today's limit of 2 questions. It resets 24 hours after your earlier questions.".into()));
    let (state, out) = may(state, T + 15 + DAY, 3, AllowanceOp::MayAsk);
    assert_eq!(allowed(&out), Ok(Some(1)));

    // The owner is never refused, and someone unknown is.
    let (state, out) = may(state, T, 1, AllowanceOp::MayAsk);
    assert_eq!(allowed(&out), Ok(None));
    let (_, out) = may(state, T, 99, AllowanceOp::MayAsk);
    assert!(allowed(&out).is_err());
}

#[test]
fn reported_questions_are_counted_once() {
    use shared::{AllowanceOp, AskKind, QuestionCost};
    let state = tell(State::default(), Account { approved_at: Some(T), ..account(3, Role::Friend, Status::Approved) });
    // Asking whether one may ask counts nothing.
    let (state, out) = may(state, T + 1, 3, AllowanceOp::MayAsk);
    assert!(out.iter().all(|o| !matches!(o, Out::QuestionCosts(_))));
    let (state, a) = allowance(state, T + 2, 3);
    assert_eq!(a.used, 0);
    // The report that one was asked counts it once and passes its cost on once.
    let (state, out) = may(state, T + 3, 3, AllowanceOp::Asked { kind: AskKind::Deeper, cost_micros: Some(90_000) });
    let costs: Vec<&QuestionCost> = out.iter().filter_map(|o| if let Out::QuestionCosts(c) = o { Some(c) } else { None }).collect();
    assert_eq!(costs, [&QuestionCost { at: T + 3, reader: 3, kind: AskKind::Deeper, cost_micros: Some(90_000) }]);
    assert_eq!(allowed(&out), Ok(None));
    let (_, a) = allowance(state, T + 4, 3);
    assert_eq!(a.used, 1);
}

#[test]
fn the_table_of_people_has_what_each_has_cost() {
    let s = tell(tell(State::default(), account(1, Role::Owner, Status::Approved)), account(2, Role::Friend, Status::Approved));
    let s = asks(s, 2, &[T + 1, T + 2]);
    let owner = Reader { id: 1, owner: true };
    let roster = |s: State, id: u64, reader: &Reader| step(s, In::Requests(WHO, UsageRequest { id, now: T + 10, op: UsageOp::Roster { reader: reader.clone(), days: 30 } }));

    // Asked for the table, usage does not reply yet. It asks costs, for the same days and in the asker's name.
    let (s, out) = roster(s, 41, &owner);
    let [Out::CostTotals(CostRequest { id: asked, now, reader, op: CostOp::Totals { days: 30 } })] = out.as_slice() else { panic!("{out:?}") };
    assert_eq!((*now, reader), (T + 10, &owner));
    // Costs answers: its lines, by reader and kind. Each person has the sum of theirs; costs for no one are in no one's.
    let line = |reader, what, cost_micros, unpriced| CostLine { reader, what, count: 1, unpriced, cost_micros };
    let lines = vec![line(Some(2), CostFor::Answers, 80_000, 1), line(Some(2), CostFor::StudyAids, 700, 0), line(None, CostFor::StudyAids, 4_000, 0), line(Some(7), CostFor::Answers, 9, 0)];
    let (s, out) = step(s, In::CostTotalsReply(PeopleReply { id: *asked, result: Ok(PeopleAnswer::Costs(lines)) }));
    let [Out::RequestsReply(WHO, PeopleReply { id: 41, result: Ok(PeopleAnswer::Roster(table)) })] = out.as_slice() else { panic!("{out:?}") };
    assert_eq!(table.iter().map(|l| (l.person.account.id, l.person.total, l.cost_micros, l.unpriced)).collect::<Vec<_>>(), [(1, 0, 0, 0), (2, 2, 80_700, 1)]);
    // The people are those the plain list gives.
    let (s, plain) = ask(s, T + 10, UsageOp::People);
    assert_eq!(plain.result, Ok(PeopleAnswer::People(table.iter().map(|l| l.person.clone()).collect())));
    // An answer from costs that nothing waits for gets no reply.
    let (s, out) = step(s, In::CostTotalsReply(PeopleReply { id: *asked, result: Ok(PeopleAnswer::Costs(vec![])) }));
    assert!(out.is_empty());

    // Someone who is not the owner: usage still asks, and passes on what costs says, in its words.
    let (s, out) = roster(s, 42, &Reader { id: 2, owner: false });
    let [Out::CostTotals(CostRequest { id: asked, reader: Reader { id: 2, owner: false }, .. })] = out.as_slice() else { panic!("{out:?}") };
    let (s, out) = step(s, In::CostTotalsReply(PeopleReply { id: *asked, result: Err("Only the owner can do that.".into()) }));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(WHO, PeopleReply { id: 42, result: Err(why) })] if why == "Only the owner can do that."), "{out:?}");
    // Two asked at once each get their own answer, whichever comes back first.
    let (s, a) = roster(s, 51, &owner);
    let (s, b) = roster(s, 52, &owner);
    let ([Out::CostTotals(a)], [Out::CostTotals(b)]) = (a.as_slice(), b.as_slice()) else { panic!() };
    assert_ne!(a.id, b.id);
    let (s, out) = step(s, In::CostTotalsReply(PeopleReply { id: b.id, result: Ok(PeopleAnswer::Costs(vec![])) }));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(WHO, PeopleReply { id: 52, .. })]));
    let (_, out) = step(s, In::CostTotalsReply(PeopleReply { id: a.id, result: Ok(PeopleAnswer::Costs(vec![])) }));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(WHO, PeopleReply { id: 51, .. })]));
}

#[test]
fn endings_are_passed_on_once() {
    use shared::{AllowanceOp, AnswerEnding, AskKind, Outcome, Reused, Timing};
    let state = tell(State::default(), Account { approved_at: Some(T), ..account(3, Role::Friend, Status::Approved) });
    let timing = Timing { total_ms: 61_000, start_ms: 900, model_ms: Some(40_000), lookups_ms: 12_000, steps: 5, lookups: 3 };
    let how = AllowanceOp::Ended { kind: AskKind::Restore, outcome: Outcome::Failed("The agent broke.".into()), timing: timing.clone(), reused: Reused::Some };
    let (state, out) = may(state, T + 3, 3, how);
    let endings: Vec<&AnswerEnding> = out.iter().filter_map(|o| if let Out::AnswerEndings(e) = o { Some(e) } else { None }).collect();
    assert_eq!(endings, [&AnswerEnding { at: T + 3, reader: 3, kind: AskKind::Restore, outcome: Outcome::Failed("The agent broke.".into()), timing, reused: Reused::Some }]);
    // Nothing else goes anywhere but the acknowledgement: no cost, and no question counted.
    assert_eq!(out.len(), 2);
    assert_eq!(allowed(&out), Ok(None));
    let (_, a) = allowance(state, T + 4, 3);
    assert_eq!(a.used, 0);
}

/// Ask usage for a report; it asks costs. Returns what it asked.
fn report(s: State, id: u64, now: u64, op: UsageOp) -> (State, CostRequest) {
    let (s, out) = step(s, In::Requests(WHO, UsageRequest { id, now, op }));
    let [Out::CostTotals(asked)] = out.as_slice() else { panic!("usage should ask costs and say nothing yet: {out:?}") };
    (s, asked.clone())
}
/// Costs answers; usage replies to whoever asked.
fn costs_say(s: State, asked: u64, result: Result<PeopleAnswer, String>) -> (State, PeopleReply) {
    let (s, out) = step(s, In::CostTotalsReply(PeopleReply { id: asked, result }));
    let [Out::RequestsReply(WHO, reply)] = out.as_slice() else { panic!("{out:?}") };
    (s, reply.clone())
}
fn from_costs(days: u32, readers: &[(Option<u64>, u64)]) -> shared::CostReport {
    use shared::{CostKind, CostReader, CostSum};
    let sum = |cost_micros| CostSum { count: 1, unpriced: 0, cost_micros };
    let total: u64 = readers.iter().map(|r| r.1).sum();
    shared::CostReport {
        days,
        total: CostSum { count: readers.len() as u32, unpriced: 0, cost_micros: total },
        readers: readers.iter().map(|(reader, cost)| CostReader { reader: *reader, sum: sum(*cost), name: String::new(), username: None, questions: 0 }).collect(),
        kinds: vec![(CostKind::Answer, sum(total))],
        daily: vec![(T / DAY, sum(total))],
        speed: vec![],
    }
}

#[test]
fn the_cost_report_names_each_reader() {
    let s = tell(tell(State::default(), account(1, Role::Owner, Status::Approved)), account(2, Role::Friend, Status::Approved));
    let s = asks(s, 2, &[T - 40 * DAY, T + 1, T + 2]);
    let owner = Reader { id: 1, owner: true };
    // Usage asks costs for everyone's, for the same days and in the asker's name.
    let (s, asked) = report(s, 61, T + 10, UsageOp::Costs { reader: owner.clone(), days: 30 });
    assert_eq!((asked.now, &asked.reader, &asked.op), (T + 10, &owner, &CostOp::Report { days: 30, of: None }));
    // Costs gives readers and sums. Usage fills in who each is and the questions they asked in those days.
    let given = from_costs(30, &[(Some(2), 80_000), (None, 4_000), (Some(7), 9)]);
    let (s, reply) = costs_say(s, asked.id, Ok(PeopleAnswer::CostReport(given.clone())));
    let Ok(PeopleAnswer::CostReport(got)) = reply.result else { panic!("{reply:?}") };
    assert_eq!(reply.id, 61);
    assert_eq!(got.readers.iter().map(|r| (r.reader, r.name.as_str(), r.username.as_deref(), r.questions)).collect::<Vec<_>>(), [
        (Some(2), "User 2", Some("user2"), 2), // the question of 40 days ago is outside the 30 days
        (None, "Unknown", None, 0),
        (Some(7), "Unknown", None, 0), // an account usage has never heard of
    ]);
    // The money is exactly what costs said.
    assert_eq!((got.total, &got.kinds, &got.daily), (given.total, &given.kinds, &given.daily));
    assert_eq!(got.readers.iter().map(|r| r.sum).collect::<Vec<_>>(), given.readers.iter().map(|r| r.sum).collect::<Vec<_>>());
    // Someone who is not the owner: usage still asks, and passes on what costs says, in its words.
    let (s, asked) = report(s, 62, T + 10, UsageOp::Costs { reader: Reader { id: 2, owner: false }, days: 30 });
    assert_eq!(asked.reader, Reader { id: 2, owner: false });
    let (_, reply) = costs_say(s, asked.id, Err("Only the owner can do that.".into()));
    assert_eq!((reply.id, reply.result), (62, Err("Only the owner can do that.".to_string())));
}

#[test]
fn a_reader_sees_their_own_usage() {
    let s = tell(tell(State::default(), account(1, Role::Owner, Status::Approved)), Account { approved_at: Some(T - 50 * DAY), ..account(2, Role::Friend, Status::Approved) });
    let s = asks(s, 2, &[T - 40 * DAY, T - 3 * DAY, T + 1, T + 2]);
    let two = Reader { id: 2, owner: false };
    // Asked in the reader's own name, for that reader's costs alone: never as the owner.
    let (s, asked) = report(s, 71, T + 10, UsageOp::MyCosts { reader: two.clone(), days: 30 });
    assert_eq!((&asked.reader, &asked.op), (&two, &CostOp::Report { days: 30, of: Some(2) }));
    let given = from_costs(30, &[(Some(2), 80_000)]);
    let (s, reply) = costs_say(s, asked.id, Ok(PeopleAnswer::CostReport(given.clone())));
    let Ok(PeopleAnswer::MyUsage(mine)) = reply.result else { panic!("{reply:?}") };
    // Three questions in the 30 days, two of them in the last 24 hours, out of the default ten a day.
    assert_eq!((mine.questions, mine.allowance), (3, Allowance { kind: AllowanceKind::Daily, used: 2, limit: Some(10) }));
    assert_eq!((mine.report.total, &mine.report.daily), (given.total, &given.daily));
    // What costs refuses stays refused.
    let (s, asked) = report(s, 72, T + 10, UsageOp::MyCosts { reader: two, days: 30 });
    let (_, reply) = costs_say(s, asked.id, Err("Costs are kept for the last 366 days only.".into()));
    assert_eq!(reply.result, Err("Costs are kept for the last 366 days only.".to_string()));
}

#[test]
fn answers_that_went_wrong_are_named() {
    use shared::{AnswerCounts, AnswerProblem, AnswerReport, AskKind, Outcome};
    let s = tell(tell(State::default(), account(1, Role::Owner, Status::Approved)), account(2, Role::Friend, Status::Approved));
    let owner = Reader { id: 1, owner: true };
    let (s, asked) = report(s, 81, T + 10, UsageOp::Answers { reader: owner.clone(), days: 7 });
    assert_eq!((&asked.reader, &asked.op), (&owner, &CostOp::Answers { days: 7 }));
    let problem = |reader, outcome| AnswerProblem { at: T, reader, who: String::new(), kind: AskKind::Answer, outcome, total_ms: 9_000 };
    let given = AnswerReport { days: 7, counts: AnswerCounts { finished: 5, failed: 1, stopped: 0, empty: 1 }, problems: vec![problem(2, Outcome::Empty), problem(44, Outcome::Failed("broke".into()))] };
    let (_, reply) = costs_say(s, asked.id, Ok(PeopleAnswer::AnswerReport(given.clone())));
    let Ok(PeopleAnswer::AnswerReport(got)) = reply.result else { panic!("{reply:?}") };
    // Each with the reader's name; one usage has never heard of is shown as unknown, not left out.
    assert_eq!(got.problems.iter().map(|p| (p.reader, p.who.as_str())).collect::<Vec<_>>(), [(2, "User 2"), (44, "?")]);
    assert_eq!((got.days, got.counts), (given.days, given.counts));
    assert_eq!(got.problems.iter().map(|p| p.outcome.clone()).collect::<Vec<_>>(), [Outcome::Empty, Outcome::Failed("broke".into())]);
}
