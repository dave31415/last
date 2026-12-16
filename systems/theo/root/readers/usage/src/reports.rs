//! The reports that set names and questions beside money. Usage knows who everyone is and how
//! many questions they asked; costs keeps the money and how answers ended. For each report usage
//! asks costs, in the asker's name, waits, and fills in what only it knows. It adds up no money,
//! and who may see a report is costs' decision, passed on in costs' words.

use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{CostOp, CostReport, CostRequest, MyUsage, PeopleAnswer, PeopleReply, Reader, RosterLine, UsageOp, DAY};

use crate::{allowance, asked_since, people, Caller, Out, State};

/// Which report a request waiting for costs is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// The owner's table of people.
    Roster,
    /// The owner's report of costs.
    Costs,
    /// One reader's own usage.
    Mine,
    /// The answers that went wrong.
    Answers,
}
shared::stored!(enum Wanted { Roster, Costs, Mine, Answers });

/// A request for a report, while costs is asked.
pub struct Waiting {
    id: u64,
    now: u64,
    /// Who asked usage, so that the reply goes back to them. None in what was kept before there
    /// was more than one asker.
    caller: Option<Caller>,
    /// Which report, and for whom. None in what was kept before there was more than one report.
    wanted: Option<Wanted>,
    reader: u64,
}
shared::stored!(struct Waiting { id, now, caller, wanted, reader });

/// If this request is for a report: who asks, which report, and what to ask costs for it.
pub fn wanted(op: &UsageOp) -> Option<(Reader, Wanted, CostOp)> {
    Some(match op {
        UsageOp::Roster { reader, days } => (reader.clone(), Wanted::Roster, CostOp::Totals { days: *days }),
        UsageOp::Costs { reader, days } => (reader.clone(), Wanted::Costs, CostOp::Report { days: *days, of: None }),
        UsageOp::MyCosts { reader, days } => (reader.clone(), Wanted::Mine, CostOp::Report { days: *days, of: Some(reader.id) }),
        UsageOp::Answers { reader, days } => (reader.clone(), Wanted::Answers, CostOp::Answers { days: *days }),
        _ => return None,
    })
}

pub fn ask(mut state: State, caller: Caller, id: u64, now: u64, reader: Reader, wanted: Wanted, op: CostOp) -> (State, Vec<Out>) {
    state.last_asked += 1;
    state.waiting.insert(state.last_asked, Waiting { id, now, caller: Some(caller), wanted: Some(wanted), reader: reader.id });
    let ask = CostRequest { id: state.last_asked, now, reader, op };
    (state, vec![Out::CostTotals(ask)])
}

fn name_of(state: &State, reader: u64) -> Option<(String, String)> {
    state.accounts.get(&reader).map(|a| (a.name.clone(), a.username.clone()))
}

/// Costs' report with each reader's name, username and questions in those days filled in.
fn named(state: &State, now: u64, mut report: CostReport) -> CostReport {
    let since = now.saturating_sub(report.days as u64 * DAY);
    for line in report.readers.iter_mut() {
        let known = line.reader.and_then(|r| name_of(state, r));
        line.questions = line.reader.map_or(0, |r| asked_since(state, r, since));
        (line.name, line.username) = match known {
            Some((name, username)) => (name, Some(username)),
            None => ("Unknown".to_string(), None),
        };
    }
    report
}

pub fn answered(mut state: State, costs: PeopleReply) -> (State, Vec<Out>) {
    let Some(asked) = state.waiting.remove(&costs.id) else { return (state, vec![]) };
    let result = match (asked.wanted.unwrap_or(Wanted::Roster), costs.result) {
        (_, Err(refused)) => Err(refused),
        (Wanted::Roster, Ok(PeopleAnswer::Costs(lines))) => Ok(PeopleAnswer::Roster(
            people(&state, asked.now)
                .into_iter()
                .map(|person| {
                    let theirs = lines.iter().filter(|l| l.reader == Some(person.account.id));
                    let (cost_micros, unpriced) = theirs.fold((0u64, 0u32), |(cost, unpriced), l| (cost.saturating_add(l.cost_micros), unpriced.saturating_add(l.unpriced)));
                    RosterLine { person, cost_micros, unpriced }
                })
                .collect(),
        )),
        (Wanted::Costs, Ok(PeopleAnswer::CostReport(report))) => Ok(PeopleAnswer::CostReport(named(&state, asked.now, report))),
        (Wanted::Mine, Ok(PeopleAnswer::CostReport(report))) => match state.accounts.get(&asked.reader) {
            Some(account) => {
                let questions = asked_since(&state, asked.reader, asked.now.saturating_sub(report.days as u64 * DAY));
                Ok(PeopleAnswer::MyUsage(MyUsage { questions, allowance: allowance(&state, account, asked.now), report: named(&state, asked.now, report) }))
            }
            None => Err(crate::no_user(asked.reader)),
        },
        (Wanted::Answers, Ok(PeopleAnswer::AnswerReport(mut report))) => {
            for problem in report.problems.iter_mut() {
                problem.who = name_of(&state, problem.reader).map_or("?".to_string(), |(name, _)| name);
            }
            Ok(PeopleAnswer::AnswerReport(report))
        }
        (_, Ok(_)) => Err("Costs did not answer with what was asked.".to_string()),
    };
    let reply = PeopleReply { id: asked.id, result };
    // A reply with no one to go back to can only be from before there was more than one asker.
    (state, asked.caller.map(|who| vec![Out::RequestsReply(who, reply)]).unwrap_or_default())
}
