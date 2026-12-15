#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{check_limit, Account, ActivePerson, Allowance, AllowanceKind, AllowanceOp, AllowanceReply, CostOp, CostRequest, PeopleAnswer, LimitSpec, LimitValue, Person, PeopleReply, QuestionCost, RosterLine, Status, UsageOp, DAY};

/// The two question limits the owner sets.
pub const LIMITS: [LimitSpec; 2] = [
    LimitSpec { key: "daily_questions", default: 10, min: 0, max: 1000, label: "Questions a day" },
    LimitSpec { key: "trial_questions", default: 10, min: 0, max: 1000, label: "Free questions" },
];

#[derive(Default)]
pub struct State {
    /// A copy of every account, kept up to date from the announcements accounts sends.
    accounts: BTreeMap<u64, Account>,
    /// When each person asked a question, oldest first.
    questions: BTreeMap<u64, Vec<u64>>,
    /// Conversation -> the person it belongs to.
    chats: BTreeMap<String, u64>,
    limits: BTreeMap<String, i64>,
    /// Requests for the table of people that wait for costs to answer: the number usage gave its
    /// own question to costs, and the request it is for.
    waiting: BTreeMap<u64, Waiting>,
    last_asked: u64,
}
shared::stored!(struct State { accounts, questions, chats, limits, waiting, last_asked });

/// A request for the table of people, while costs is asked.
struct Waiting {
    id: u64,
    now: u64,
}
shared::stored!(struct Waiting { id, now });

/// Everyone, with their questions today and in all, and whether they wait for the owner.
fn people(state: &State, now: u64) -> Vec<Person> {
    let (day_ago, trial) = (now.saturating_sub(DAY), limit(state, "trial_questions") as u32);
    state
        .accounts
        .values()
        .map(|a| {
            let total = asked_ever(state, a.id);
            Person { account: a.clone(), today: asked_since(state, a.id, day_ago), total, waiting: a.status == Status::Trial && total >= trial && !a.disabled }
        })
        .collect()
}

fn spec(key: &str) -> Option<&'static LimitSpec> {
    LIMITS.iter().find(|s| s.key == key)
}

fn limit(state: &State, key: &str) -> i64 {
    let s = spec(key).expect("a limit kept here");
    state.limits.get(key).copied().unwrap_or(s.default)
}

fn asked_since(state: &State, user: u64, since: u64) -> u32 {
    state.questions.get(&user).map_or(0, |times| times.iter().filter(|t| **t > since).count() as u32)
}

fn asked_ever(state: &State, user: u64) -> u32 {
    state.questions.get(&user).map_or(0, |times| times.len() as u32)
}

fn allowance(state: &State, account: &Account, now: u64) -> Allowance {
    let day_ago = now.saturating_sub(DAY);
    if account.is_owner() {
        return Allowance { kind: AllowanceKind::None, used: asked_since(state, account.id, day_ago), limit: None };
    }
    if account.status == Status::Trial {
        return Allowance { kind: AllowanceKind::Trial, used: asked_ever(state, account.id), limit: Some(limit(state, "trial_questions") as u32) };
    }
    // Once approved: the last 24 hours, but never from before the approval.
    let since = match account.approved_at {
        Some(at) if at > day_ago => at,
        _ => day_ago,
    };
    let own = account.own_limit.unwrap_or(limit(state, "daily_questions") as u32);
    Allowance { kind: AllowanceKind::Daily, used: asked_since(state, account.id, since), limit: Some(own) }
}

/// How many more questions this person may ask (none: no limit), or the sentence they are shown.
fn may_ask(state: &State, account: &Account, now: u64) -> Result<Option<u32>, String> {
    let a = allowance(state, account, now);
    match a.limit {
        Some(limit) if a.used >= limit && a.kind == AllowanceKind::Trial => {
            let owner = state.accounts.values().find(|a| a.is_owner()).map_or("The owner".to_string(), |o| o.name.clone());
            Err(format!("You've used your {limit} free questions. {owner} has been asked to approve your account; you can carry on asking once that's done."))
        }
        Some(limit) if a.used >= limit => Err(format!("You've reached today's limit of {limit} questions. It resets 24 hours after your earlier questions.")),
        Some(limit) => Ok(Some(limit - a.used)),
        None => Ok(None),
    }
}

fn no_user(user: u64) -> String {
    format!("No user {user}")
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let req = match msg {
        In::AccountEvents(event) => {
            state.accounts.insert(event.account.id, event.account);
            return (state, vec![]);
        }
        In::Allowance(req) => {
            let (reader, now) = (req.reader, req.now);
            return match req.op {
                AllowanceOp::MayAsk => {
                    let allowed = match state.accounts.get(&reader) {
                        Some(account) => may_ask(&state, account, now),
                        None => Err(no_user(reader)),
                    };
                    (state, vec![Out::AllowanceReply(AllowanceReply { id: req.id, allowed })])
                }
                // The question was asked and its answer has ended: count it, and pass on what it cost.
                AllowanceOp::Asked { kind, cost_micros } => {
                    state.questions.entry(reader).or_default().push(now);
                    (state, vec![Out::QuestionCosts(QuestionCost { at: now, reader, kind, cost_micros }), Out::AllowanceReply(AllowanceReply { id: req.id, allowed: Ok(None) })])
                }
            };
        }
        // Costs has answered: put what each person cost beside their questions, and reply at last.
        In::CostTotalsReply(costs) => {
            let Some(asked) = state.waiting.remove(&costs.id) else { return (state, vec![]) };
            let result = match costs.result {
                Ok(PeopleAnswer::Costs(lines)) => Ok(PeopleAnswer::Roster(
                    people(&state, asked.now)
                        .into_iter()
                        .map(|person| {
                            let theirs = lines.iter().filter(|l| l.reader == Some(person.account.id));
                            let (cost_micros, unpriced) = theirs.fold((0u64, 0u32), |(cost, unpriced), l| (cost.saturating_add(l.cost_micros), unpriced.saturating_add(l.unpriced)));
                            RosterLine { person, cost_micros, unpriced }
                        })
                        .collect(),
                )),
                Ok(_) => Err("Costs did not answer with costs.".to_string()),
                Err(refused) => Err(refused),
            };
            return (state, vec![Out::RequestsReply(PeopleReply { id: asked.id, result })]);
        }
        // The table of people needs what each has cost, which costs keeps. Ask it, and reply when it answers.
        In::Requests(shared::UsageRequest { id, now, op: UsageOp::Roster { reader, days } }) => {
            state.last_asked += 1;
            state.waiting.insert(state.last_asked, Waiting { id, now });
            let ask = CostRequest { id: state.last_asked, now, reader, op: CostOp::Totals { days } };
            return (state, vec![Out::CostTotals(ask)]);
        }
        In::Requests(req) => req,
    };
    let now = req.now;
    let result = match req.op {
        UsageOp::UseQuestion { user, kind: _ } => {
            state.questions.entry(user).or_default().push(now);
            Ok(PeopleAnswer::Done)
        }
        UsageOp::Allowance { user } => match state.accounts.get(&user) {
            Some(account) => Ok(PeopleAnswer::Allowance(allowance(&state, account, now))),
            None => Err(no_user(user)),
        },
        UsageOp::QuestionsIn { user, days } => Ok(PeopleAnswer::Number(asked_since(&state, user, now.saturating_sub(days * DAY)) as i64)),
        UsageOp::Limit(key) => match spec(&key) {
            Some(_) => Ok(PeopleAnswer::Number(limit(&state, &key))),
            None => Err(format!("There's no setting '{key}'.")),
        },
        UsageOp::Limits => Ok(PeopleAnswer::Limits(
            LIMITS
                .iter()
                .map(|s| LimitValue { key: s.key.to_string(), label: s.label.to_string(), default: s.default, min: s.min, max: s.max, value: limit(&state, s.key) })
                .collect(),
        )),
        UsageOp::SetLimits(values) => {
            let checked: Result<Vec<()>, String> = values
                .iter()
                .map(|(key, value)| match spec(key) {
                    Some(s) => check_limit(s, *value),
                    None => Err(format!("There's no setting '{key}'.")),
                })
                .collect();
            checked.map(|_| {
                for (key, value) in values {
                    state.limits.insert(key, value);
                }
                PeopleAnswer::Done
            })
        }
        UsageOp::RecordChat { conversation, user } => {
            state.chats.entry(conversation).or_insert(user);
            Ok(PeopleAnswer::Done)
        }
        UsageOp::ForgetChat { conversation } => Ok(PeopleAnswer::Number(state.chats.remove(&conversation).is_some() as i64)),
        UsageOp::ChatUsers => Ok(PeopleAnswer::ChatUsers(state.chats.iter().map(|(c, u)| (c.clone(), *u)).collect())),
        UsageOp::People => Ok(PeopleAnswer::People(people(&state, now))),
        UsageOp::Roster { .. } => Err("The table of people is asked for above.".to_string()),
        UsageOp::RecentlyActive { hours } => {
            let since = now.saturating_sub(hours * 3600);
            let mut active: Vec<ActivePerson> = state
                .accounts
                .values()
                .filter(|a| a.last_seen.is_some_and(|t| t > since))
                .map(|a| ActivePerson { account: a.clone(), questions: asked_since(&state, a.id, since) })
                .collect();
            active.sort_by(|a, b| b.account.last_seen.cmp(&a.account.last_seen));
            Ok(PeopleAnswer::Active(active))
        }
    };
    (state, vec![Out::RequestsReply(PeopleReply { id: req.id, result })])
}
