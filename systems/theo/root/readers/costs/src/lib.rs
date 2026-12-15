#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{Caller, In, Out};

use alloc::collections::BTreeMap;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use shared::{CostFor, CostLine, CostOp, PeopleAnswer, PeopleReply, ReaderId, DAY};

/// The longest stretch the owner can ask about. Entries older than this are dropped.
pub const MOST_DAYS: u32 = 366;

struct Entry {
    at: u64,
    reader: Option<ReaderId>,
    what: CostFor,
    cost_micros: Option<u64>,
}
shared::stored!(struct Entry { at, reader, what, cost_micros });

#[derive(Default)]
pub struct State {
    entries: Vec<Entry>,
}
shared::stored!(struct State { entries });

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

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    match msg {
        In::QuestionCosts(q) => state.record(Entry { at: q.at, reader: Some(q.reader), what: CostFor::Answers, cost_micros: q.cost_micros }),
        In::WritingUsage(u) => state.record(Entry { at: u.at, reader: u.reader, what: CostFor::writing(u.kind), cost_micros: Some(u.cost_micros) }),
        In::Requests(who, req) => {
            let CostOp::Totals { days } = req.op;
            let result = if !req.reader.owner {
                Err("Only the owner can do that.".to_string())
            } else if days > MOST_DAYS {
                Err(alloc::format!("Costs are kept for the last {MOST_DAYS} days only."))
            } else {
                let since = req.now.saturating_sub(days as u64 * DAY);
                let mut lines: BTreeMap<(Option<ReaderId>, CostFor), CostLine> = BTreeMap::new();
                for e in state.entries.iter().filter(|e| e.at > since) {
                    let line = lines.entry((e.reader, e.what)).or_insert(CostLine { reader: e.reader, what: e.what, count: 0, unpriced: 0, cost_micros: 0 });
                    line.count += 1;
                    match e.cost_micros {
                        Some(cost) => line.cost_micros += cost,
                        None => line.unpriced += 1,
                    }
                }
                Ok(PeopleAnswer::Costs(lines.into_values().collect()))
            };
            return (state, vec![Out::RequestsReply(who, PeopleReply { id: req.id, result })]);
        }
    }
    (state, vec![])
}
