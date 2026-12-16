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

fn ask(state: State, reader: Reader, now: u64, op: CostOp) -> (State, Result<PeopleAnswer, String>) {
    let (state, out) = step(state, In::Requests(Caller(1), CostRequest { id: 8, now, reader, op }));
    let [Out::RequestsReply(Caller(1), reply)] = &out[..] else { panic!("{out:?}") };
    (state, reply.result.clone())
}
fn report(state: State, reader: Reader, now: u64, days: u32, of: Option<u64>) -> (State, Result<CostReport, String>) {
    let (state, got) = ask(state, reader, now, CostOp::Report { days, of });
    (state, got.map(|a| match a { PeopleAnswer::CostReport(r) => r, other => panic!("{other:?}") }))
}
fn timing(total_ms: u64, model_ms: Option<u64>) -> Timing { Timing { total_ms, start_ms: 1_000, model_ms, lookups_ms: 2_000, steps: 4, lookups: 2 } }
fn ended(at: u64, reader: u64, kind: AskKind, outcome: Outcome, total_ms: u64, reused: Reused) -> In {
    In::AnswerEndings(AnswerEnding { at, reader, kind, outcome, timing: timing(total_ms, Some(total_ms / 2)), reused })
}
fn sum(count: u32, unpriced: u32, cost_micros: u64) -> CostSum { CostSum { count, unpriced, cost_micros } }

#[test]
fn a_reader_sees_only_their_own_costs() {
    let state = run(vec![answer(T, 1, Some(80_000)), answer(T + 1, 2, Some(5_000)), wrote(T + 2, Some(2), WritingKind::Explanation, 300)]);
    let two = Reader { id: 2, owner: false };
    // Their own: only what was for them.
    let (state, mine) = report(state, two.clone(), T + 10, 30, Some(2));
    let mine = mine.unwrap();
    assert_eq!(mine.total, sum(2, 0, 5_300));
    assert_eq!(mine.readers.iter().map(|r| r.reader).collect::<Vec<_>>(), [Some(2)]);
    // Someone else's, or everyone's: refused, in the words the owner's pages use.
    let (state, other) = report(state, two.clone(), T + 10, 30, Some(1));
    assert_eq!(other, Err("Only the owner can do that.".to_string()));
    let (state, all) = report(state, two.clone(), T + 10, 30, None);
    assert_eq!(all, Err("Only the owner can do that.".to_string()));
    let (state, answers) = ask(state, two, T + 10, CostOp::Answers { days: 7 });
    assert_eq!(answers, Err("Only the owner can do that.".to_string()));
    // The owner sees anyone's, and everyone's.
    let (state, theirs) = report(state, owner(), T + 10, 30, Some(1));
    assert_eq!(theirs.unwrap().total, sum(1, 0, 80_000));
    let (_, all) = report(state, owner(), T + 10, 30, None);
    assert_eq!(all.unwrap().total, sum(3, 0, 85_300));
}

#[test]
fn the_report_adds_up_by_day_reader_and_kind() {
    let state = run(vec![
        answer(T, 1, Some(80_000)),
        In::QuestionCosts(QuestionCost { at: T + 5, reader: 2, kind: AskKind::Deeper, cost_micros: Some(30_000) }),
        answer(T + DAY, 1, None), // the next day, and without a price
        wrote(T + DAY + 1, Some(2), WritingKind::ShortVersion, 900),
        wrote(T + 2 * DAY, None, WritingKind::Introduction, 4_000),
    ]);
    let (state, r) = report(state, owner(), T + 2 * DAY + 10, 30, None);
    let r = r.unwrap();
    assert_eq!((r.days, r.total), (30, sum(5, 1, 114_900)));
    // A figure for each day, the latest first.
    let day = T / DAY;
    assert_eq!(r.daily, [(day + 2, sum(1, 0, 4_000)), (day + 1, sum(2, 1, 900)), (day, sum(2, 0, 110_000))]);
    // By reader and by kind, the dearest first. Costs leaves the names to usage.
    assert_eq!(r.readers.iter().map(|l| (l.reader, l.sum)).collect::<Vec<_>>(), [(Some(1), sum(2, 1, 80_000)), (Some(2), sum(2, 0, 30_900)), (None, sum(1, 0, 4_000))]);
    assert!(r.readers.iter().all(|l| l.name.is_empty() && l.username.is_none() && l.questions == 0));
    assert_eq!(r.kinds, [(CostKind::Answer, sum(2, 1, 80_000)), (CostKind::Deeper, sum(1, 0, 30_000)), (CostKind::Introduction, sum(1, 0, 4_000)), (CostKind::ShortVersion, sum(1, 0, 900))]);
    // Each way of cutting it adds up to the total.
    let adds_up = |sums: Vec<CostSum>| sums.iter().fold(CostSum::default(), |a, s| sum(a.count + s.count, a.unpriced + s.unpriced, a.cost_micros + s.cost_micros)) == r.total;
    assert!(adds_up(r.daily.iter().map(|d| d.1).collect()) && adds_up(r.readers.iter().map(|l| l.sum).collect()) && adds_up(r.kinds.iter().map(|k| k.1).collect()));
    // A shorter stretch holds fewer days.
    let (_, last_day) = report(state, owner(), T + 2 * DAY, 1, None);
    assert_eq!(last_day.unwrap().daily, [(day + 2, sum(1, 0, 4_000)), (day + 1, sum(1, 0, 900))]);
}

#[test]
fn answers_that_went_wrong_are_listed() {
    let state = run(vec![
        ended(T, 1, AskKind::Answer, Outcome::Finished, 60_000, Reused::None),
        ended(T + 1, 2, AskKind::Answer, Outcome::Failed("the agent stopped".into()), 9_000, Reused::None),
        ended(T + 2, 2, AskKind::Deeper, Outcome::Stopped, 5_000, Reused::None),
        ended(T + 3, 1, AskKind::Fresh, Outcome::Empty, 7_000, Reused::None),
        ended(T - 30 * DAY, 1, AskKind::Answer, Outcome::Failed("long ago".into()), 1, Reused::None),
    ]);
    let (state, got) = ask(state, owner(), T + 10, CostOp::Answers { days: 7 });
    let Ok(PeopleAnswer::AnswerReport(r)) = got else { panic!("{got:?}") };
    assert_eq!((r.days, r.counts), (7, AnswerCounts { finished: 1, failed: 1, stopped: 1, empty: 1 }));
    // Those that failed or wrote nothing, newest first. A stopped answer is not a problem.
    assert_eq!(r.problems.iter().map(|p| (p.at, p.reader, p.kind, p.outcome.clone(), p.total_ms)).collect::<Vec<_>>(), [
        (T + 3, 1, AskKind::Fresh, Outcome::Empty, 7_000),
        (T + 1, 2, AskKind::Answer, Outcome::Failed("the agent stopped".into()), 9_000),
    ]);
    assert!(r.problems.iter().all(|p| p.who.is_empty()), "costs knows no names");
    // An ending is not a cost.
    assert_eq!(state.recorded(), 0);
    // Not for anyone else.
    let (_, refused) = ask(state, Reader { id: 2, owner: false }, T + 10, CostOp::Answers { days: 7 });
    assert_eq!(refused, Err("Only the owner can do that.".to_string()));
}

#[test]
fn speed_leaves_out_failed_and_reused_answers() {
    let state = run(vec![
        ended(T, 1, AskKind::Answer, Outcome::Finished, 60_000, Reused::None),
        ended(T + 1, 1, AskKind::Answer, Outcome::Stopped, 20_000, Reused::Some),
        ended(T + 2, 2, AskKind::Answer, Outcome::Failed("x".into()), 500_000, Reused::None),
        ended(T + 3, 2, AskKind::Answer, Outcome::Finished, 2_000, Reused::All),
        ended(T + 4, 2, AskKind::Deeper, Outcome::Finished, 150_000, Reused::None),
        In::AnswerEndings(AnswerEnding { at: T + 5, reader: 2, kind: AskKind::Deeper, outcome: Outcome::Finished, timing: timing(50_000, None), reused: Reused::None }),
        ended(T + 6, 2, AskKind::Deeper, Outcome::Finished, 10_000, Reused::None),
    ]);
    let (state, r) = report(state, owner(), T + 10, 7, None);
    let speed = r.unwrap().speed;
    // The kind with the most answers first. The failed answer and the wholly reused one are in neither.
    assert_eq!(speed, [
        SpeedLine { kind: AskKind::Deeper, answers: 3, total_ms: 70_000, slowest_ms: 150_000, start_ms: 1_000, model_ms: 40_000, lookups_ms: 2_000, steps_thousandths: 4_000, lookups_thousandths: 2_000 },
        SpeedLine { kind: AskKind::Answer, answers: 2, total_ms: 40_000, slowest_ms: 60_000, start_ms: 1_000, model_ms: 20_000, lookups_ms: 2_000, steps_thousandths: 4_000, lookups_thousandths: 2_000 },
    ]);
    // A reader's own report has only their own answers in it.
    let (_, mine) = report(state, Reader { id: 1, owner: false }, T + 10, 7, Some(1));
    assert_eq!(mine.unwrap().speed.iter().map(|s| (s.kind, s.answers)).collect::<Vec<_>>(), [(AskKind::Answer, 2)]);
}

fn typical(state: State, reader: Reader, now: u64) -> (State, Vec<TypicalTime>) {
    let (state, got) = ask(state, reader, now, CostOp::Typical);
    (state, match got { Ok(PeopleAnswer::Typical(t)) => t, other => panic!("{other:?}") })
}

/// One made-up history of answers, the same as `typical_orig.py` makes from the same seed for
/// the original's own code: how long an answer and a deeper one usually take, as one line.
fn made_up_case(seed: u64) -> String {
    let mut x = seed;
    let mut next = |n: u64| {
        x = (x * 1103515245 + 12345) % (1 << 31);
        (x >> 8) % n
    };
    let mut msgs = Vec::new();
    for _ in 0..next(40) {
        let kind = [AskKind::Answer, AskKind::Deeper, AskKind::Fresh, AskKind::Restore][(if next(5) == 0 { next(4) } else { next(2) }) as usize];
        let ms = 1000 + next(400) * 500 + if next(3) != 0 { next(1000) } else { 0 };
        let reused = [Reused::None, Reused::Some, Reused::All][(if next(4) == 0 { next(3) } else { 0 }) as usize];
        let outcome = [Outcome::Finished, Outcome::Stopped, Outcome::Empty, Outcome::Failed("x".into())][(if next(4) == 0 { next(4) } else { 0 }) as usize].clone();
        let days = if next(6) == 0 { next(90) } else { next(30) };
        msgs.push(ended(T - days * DAY - 3600, 1, kind, outcome, ms, reused));
    }
    // Oldest first, as they would have arrived.
    msgs.sort_by_key(|m| if let In::AnswerEndings(e) = m { e.at } else { 0 });
    let (_, t) = typical(run(msgs), Reader { id: 1, owner: false }, T);
    format!("answer:{}/{}/{} deeper:{}/{}/{}", t[0].usual, t[0].long, t[0].answers, t[1].usual, t[1].long, t[1].answers)
}

#[test]
fn what_to_expect_of_an_answer() {
    // With nothing to go on, the starting values, for any reader.
    let (state, t) = typical(State::default(), Reader { id: 5, owner: false }, T);
    assert_eq!(t, [TypicalTime { kind: AskKind::Answer, usual: 75, long: 180, answers: 0 }, TypicalTime { kind: AskKind::Deeper, usual: 150, long: 300, answers: 0 }]);
    assert_eq!(typical(state, owner(), T).1, t);
    // Four answers are still too few: they are counted, and the starting values stand.
    let four = |kind| (0..4).map(move |i| ended(T - 100 + i, 1, kind, Outcome::Finished, 10_000 + i * 1_000, Reused::None));
    let state = run(four(AskKind::Answer).collect());
    let (state, t) = typical(state, Reader { id: 2, owner: false }, T);
    assert_eq!((t[0].usual, t[0].long, t[0].answers), (75, 180, 4));
    // The fifth makes them believed: the middle one, and the one nine in ten came within. A
    // failed answer and one made wholly from kept answers are left out; a stopped one counts.
    let state = [
        ended(T - 90, 2, AskKind::Answer, Outcome::Stopped, 14_500, Reused::Some),
        ended(T - 80, 2, AskKind::Answer, Outcome::Failed("x".into()), 900_000, Reused::None),
        ended(T - 70, 2, AskKind::Answer, Outcome::Finished, 1_000, Reused::All),
    ].into_iter().fold(state, |s, m| step(s, m).0);
    let (state, t) = typical(state, Reader { id: 2, owner: false }, T);
    assert_eq!(t[0], TypicalTime { kind: AskKind::Answer, usual: 12, long: 14, answers: 5 }, "of 10, 11, 12, 13 and 14.5 seconds; a half goes to the even second");
    assert_eq!((t[1].usual, t[1].long, t[1].answers), (150, 300, 0), "going deeper has its own");
    // Sixty days on, they no longer count.
    let (_, t) = typical(state, Reader { id: 2, owner: false }, T + 60 * DAY);
    assert_eq!((t[0].usual, t[0].long, t[0].answers), (75, 180, 0));

    // The same made-up histories given to the original's own code gave these.
    for (seed, original) in [(1, "answer:75/180/4 deeper:181/198/6"), (2, "answer:98/160/5 deeper:150/300/4"), (3, "answer:78/182/6 deeper:150/300/4"), (4, "answer:46/137/9 deeper:176/198/6"), (5, "answer:134/199/9 deeper:133/178/8")] {
        assert_eq!(made_up_case(seed), original, "history {seed}");
    }
    // To compare many more: TYPICAL_OUT=file TYPICAL_CASES=2000 writes one line a history.
    if let (Ok(file), Ok(cases)) = (std::env::var("TYPICAL_OUT"), std::env::var("TYPICAL_CASES")) {
        let lines: Vec<String> = (1..=cases.parse::<u64>().unwrap()).map(|seed| format!("{seed} {}", made_up_case(seed))).collect();
        std::fs::write(file, lines.join("\n") + "\n").unwrap();
    }
}
