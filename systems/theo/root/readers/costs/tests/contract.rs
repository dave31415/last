use c_readers__costs::{step, Caller, In, Out, State, MOST_DAYS};
use shared::*;

const T: u64 = 1_800_000_000;

fn owner() -> Reader { Reader { id: 9, owner: true } }
fn answer(at: u64, reader: u64, cost: Option<u64>) -> In { In::QuestionCosts(QuestionCost { at, reader, kind: AskKind::Answer, cost_micros: cost }) }
fn wrote(at: u64, reader: Option<u64>, kind: WritingKind, cost: u64) -> In { In::WritingUsage(UsageReport { at, reader, kind, cost_micros: cost }) }
fn run(msgs: Vec<In>) -> State { msgs.into_iter().fold(State::default(), |s, m| step(s, m).0) }
fn totals(state: State, reader: Reader, now: u64, days: u32) -> (State, Result<Vec<CostLine>, String>) {
    let (state, out) = step(state, In::Requests(Caller(3), CostRequest { id: 5, now, reader, op: CostOp::Totals { days } }));
    // The reply goes back to whoever asked.
    let [Out::RequestsReply(Caller(3), reply)] = &out[..] else { panic!("{out:?}") };
    assert_eq!(reply.id, 5);
    (state, reply.result.clone().map(|a| match a { PeopleAnswer::Costs(lines) => lines, other => panic!("{other:?}") }))
}
fn line(reader: Option<u64>, what: CostFor, count: u32, unpriced: u32, cost_micros: u64) -> CostLine { CostLine { reader, what, count, unpriced, cost_micros } }

#[test]
fn every_cost_is_counted_once() {
    let state = run(vec![
        answer(T, 1, Some(80_000)),
        answer(T + 10, 1, Some(20_000)),
        answer(T + 20, 2, Some(5_000)),
        wrote(T + 30, Some(1), WritingKind::ShortVersion, 900),
        wrote(T + 40, Some(2), WritingKind::ChapterSummary, 700),
        wrote(T + 50, Some(2), WritingKind::Explanation, 300),
        wrote(T + 60, None, WritingKind::Introduction, 4_000), // the owner's own work, for no reader
    ]);
    assert_eq!(state.recorded(), 7);
    let (state, lines) = totals(state, owner(), T + 100, 30);
    assert_eq!(lines.unwrap(), [
        line(None, CostFor::StudyAids, 1, 0, 4_000),
        line(Some(1), CostFor::Answers, 2, 0, 100_000),
        line(Some(1), CostFor::ShortVersions, 1, 0, 900),
        line(Some(2), CostFor::Answers, 1, 0, 5_000),
        line(Some(2), CostFor::StudyAids, 2, 0, 1_000),
    ]);
    // Asking for the totals changes nothing, and a shorter stretch holds less.
    assert_eq!(state.recorded(), 7);
    let (state, later) = totals(state, owner(), T + 20 + DAY, 1);
    assert_eq!(later.unwrap().iter().map(|l| l.count).sum::<u32>(), 4, "the three from before T+20 are more than a day old");
    // What is older than the longest stretch anyone can ask about is dropped.
    let (state, _) = step(state, answer(T + (MOST_DAYS as u64 + 1) * DAY, 1, Some(1)));
    assert_eq!(state.recorded(), 1);
}

#[test]
fn an_unpriced_answer_is_not_free() {
    let state = run(vec![answer(T, 1, Some(80_000)), answer(T + 1, 1, None)]);
    let (_, lines) = totals(state, owner(), T + 2, 1);
    assert_eq!(lines.unwrap(), [line(Some(1), CostFor::Answers, 2, 1, 80_000)]);
}

#[test]
fn only_the_owner_sees_costs() {
    let state = run(vec![answer(T, 1, Some(80_000))]);
    let (state, refused) = totals(state, Reader { id: 1, owner: false }, T, 30);
    assert_eq!(refused, Err("Only the owner can do that.".to_string()), "not even their own");
    let (_, too_far) = totals(state, owner(), T, MOST_DAYS + 1);
    assert!(too_far.is_err());
}
