#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub mod typical;
pub use ports::{Caller, In, Out};

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{AnswerCounts, AnswerEnding, AnswerProblem, AnswerReport, AskKind, CostFor, CostKind, CostLine, CostOp, CostReader, CostReport, CostSum, Outcome, PeopleAnswer, PeopleReply, Reader, ReaderId, Reused, SpeedLine, DAY};

/// The longest stretch anyone can ask about. Entries older than this are dropped.
pub const MOST_DAYS: u32 = 366;
/// How many answers that went wrong the owner is shown, newest first.
pub const MOST_PROBLEMS: usize = 100;
const OWNER_ONLY: &str = "Only the owner can do that.";

struct Entry {
    at: u64,
    reader: Option<ReaderId>,
    what: CostFor,
    cost_micros: Option<u64>,
    /// Exactly what it paid for. None in entries kept before this was recorded.
    kind: Option<CostKind>,
}
shared::stored!(struct Entry { at, reader, what, cost_micros, kind });

impl Entry {
    fn kind(&self) -> CostKind {
        self.kind.unwrap_or(match self.what {
            CostFor::Answers => CostKind::Answer,
            CostFor::ShortVersions => CostKind::ShortVersion,
            CostFor::StudyAids => CostKind::ChapterSummary,
        })
    }
}

#[derive(Default)]
pub struct State {
    entries: Vec<Entry>,
    /// How each answer ended, oldest first.
    endings: Vec<AnswerEnding>,
}
shared::stored!(struct State { entries, endings });

impl State {
    /// How many costs are on record.
    pub fn recorded(&self) -> usize {
        self.entries.len()
    }
    fn record(&mut self, entry: Entry) {
        let oldest = entry.at.saturating_sub(MOST_DAYS as u64 * DAY);
        self.entries.retain(|e| e.at > oldest);
        self.entries.push(entry);
    }
}

fn add(sum: &mut CostSum, cost: Option<u64>) {
    sum.count += 1;
    match cost {
        Some(cost) => sum.cost_micros = sum.cost_micros.saturating_add(cost),
        None => sum.unpriced += 1,
    }
}

/// The dearest first; of two that cost the same, the order they were in.
fn dearest_first<T>(mut lines: Vec<T>, sum: impl Fn(&T) -> CostSum) -> Vec<T> {
    lines.sort_by(|a, b| sum(b).cost_micros.cmp(&sum(a).cost_micros));
    lines
}

fn totals(state: &State, since: u64) -> Vec<CostLine> {
    let mut lines: BTreeMap<(Option<ReaderId>, CostFor), CostLine> = BTreeMap::new();
    for e in state.entries.iter().filter(|e| e.at > since) {
        let line = lines.entry((e.reader, e.what)).or_insert(CostLine { reader: e.reader, what: e.what, count: 0, unpriced: 0, cost_micros: 0 });
        line.count += 1;
        match e.cost_micros {
            Some(cost) => line.cost_micros += cost,
            None => line.unpriced += 1,
        }
    }
    lines.into_values().collect()
}

/// How long answers of each kind took, without the failed ones and those wholly reused.
fn speed(state: &State, since: u64, of: Option<ReaderId>) -> Vec<SpeedLine> {
    let kinds = [AskKind::Answer, AskKind::Deeper, AskKind::Fresh, AskKind::Restore];
    let mut lines: Vec<SpeedLine> = Vec::new();
    for kind in kinds {
        let counted: Vec<&AnswerEnding> = (state.endings.iter())
            .filter(|e| e.at > since && e.kind == kind && of.is_none_or(|r| e.reader == r))
            .filter(|e| e.reused != Reused::All && !matches!(e.outcome, Outcome::Failed(_)))
            .collect();
        let n = counted.len() as u64;
        if n == 0 {
            continue;
        }
        let mean = |of: &dyn Fn(&AnswerEnding) -> u64| counted.iter().map(|e| of(e)).sum::<u64>() / n;
        // The model's time is not always given: the average is over the answers that have it.
        let timed: Vec<u64> = counted.iter().filter_map(|e| e.timing.model_ms).collect();
        lines.push(SpeedLine {
            kind,
            answers: n as u32,
            total_ms: mean(&|e| e.timing.total_ms),
            slowest_ms: counted.iter().map(|e| e.timing.total_ms).max().unwrap_or(0),
            start_ms: mean(&|e| e.timing.start_ms),
            model_ms: if timed.is_empty() { 0 } else { timed.iter().sum::<u64>() / timed.len() as u64 },
            lookups_ms: mean(&|e| e.timing.lookups_ms),
            steps_thousandths: mean(&|e| e.timing.steps as u64 * 1000),
            lookups_thousandths: mean(&|e| e.timing.lookups as u64 * 1000),
        });
    }
    lines.sort_by(|a, b| b.answers.cmp(&a.answers));
    lines
}

fn report(state: &State, now: u64, days: u32, of: Option<ReaderId>) -> CostReport {
    let since = now.saturating_sub(days as u64 * DAY);
    let mut total = CostSum::default();
    let mut readers: BTreeMap<Option<ReaderId>, CostSum> = BTreeMap::new();
    let mut kinds: BTreeMap<CostKind, CostSum> = BTreeMap::new();
    let mut daily: BTreeMap<u64, CostSum> = BTreeMap::new();
    for e in state.entries.iter().filter(|e| e.at > since && of.is_none_or(|r| e.reader == Some(r))) {
        add(&mut total, e.cost_micros);
        add(readers.entry(e.reader).or_default(), e.cost_micros);
        add(kinds.entry(e.kind()).or_default(), e.cost_micros);
        add(daily.entry(e.at / DAY).or_default(), e.cost_micros);
    }
    let readers = readers.into_iter().map(|(reader, sum)| CostReader { reader, sum, name: String::new(), username: None, questions: 0 }).collect();
    CostReport {
        days,
        total,
        readers: dearest_first(readers, |r: &CostReader| r.sum),
        kinds: dearest_first(kinds.into_iter().collect(), |k: &(CostKind, CostSum)| k.1),
        daily: daily.into_iter().rev().collect(),
        speed: speed(state, since, of),
    }
}

fn answers(state: &State, now: u64, days: u32) -> AnswerReport {
    let since = now.saturating_sub(days as u64 * DAY);
    let mut counts = AnswerCounts::default();
    let mut problems = Vec::new();
    for e in state.endings.iter().rev().filter(|e| e.at > since) {
        match e.outcome {
            Outcome::Finished => counts.finished += 1,
            Outcome::Stopped => counts.stopped += 1,
            Outcome::Empty => counts.empty += 1,
            Outcome::Failed(_) => counts.failed += 1,
        }
        if matches!(e.outcome, Outcome::Empty | Outcome::Failed(_)) && problems.len() < MOST_PROBLEMS {
            problems.push(AnswerProblem { at: e.at, reader: e.reader, who: String::new(), kind: e.kind, outcome: e.outcome.clone(), total_ms: e.timing.total_ms });
        }
    }
    AnswerReport { days, counts, problems }
}

fn answer(state: &State, now: u64, reader: &Reader, op: CostOp) -> Result<PeopleAnswer, String> {
    let (days, own) = match op {
        // What to expect of an answer is for every reader.
        CostOp::Typical => return Ok(PeopleAnswer::Typical(typical::typical(&state.endings, now))),
        CostOp::Totals { days } | CostOp::Answers { days } => (days, false),
        CostOp::Report { days, of } => (days, of == Some(reader.id)),
    };
    if !reader.owner && !own {
        return Err(OWNER_ONLY.to_string());
    }
    if days > MOST_DAYS {
        return Err(alloc::format!("Costs are kept for the last {MOST_DAYS} days only."));
    }
    Ok(match op {
        CostOp::Totals { days } => PeopleAnswer::Costs(totals(state, now.saturating_sub(days as u64 * DAY))),
        CostOp::Report { days, of } => PeopleAnswer::CostReport(report(state, now, days, of)),
        CostOp::Answers { days } => PeopleAnswer::AnswerReport(answers(state, now, days)),
        CostOp::Typical => PeopleAnswer::Typical(typical::typical(&state.endings, now)),
    })
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    match msg {
        In::QuestionCosts(q) => state.record(Entry { at: q.at, reader: Some(q.reader), what: CostFor::Answers, cost_micros: q.cost_micros, kind: Some(CostKind::asked(q.kind)) }),
        In::WritingUsage(u) => state.record(Entry { at: u.at, reader: u.reader, what: CostFor::writing(u.kind), cost_micros: Some(u.cost_micros), kind: Some(CostKind::written(u.kind)) }),
        In::AnswerEndings(ending) => {
            let oldest = ending.at.saturating_sub(MOST_DAYS as u64 * DAY);
            state.endings.retain(|e| e.at > oldest);
            state.endings.push(ending);
        }
        In::Requests(who, req) => {
            let result = answer(&state, req.now, &req.reader, req.op);
            return (state, vec![Out::RequestsReply(who, PeopleReply { id: req.id, result })]);
        }
    }
    (state, vec![])
}
