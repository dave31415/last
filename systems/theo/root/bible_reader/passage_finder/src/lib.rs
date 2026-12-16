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
use shared::{check_limit, Answer, FindPassageOp, LimitSpec, Library, ReaderId, Reply, StudyAnswer, WritingKind, WritingRequest, DAY};

/// How many passages a reader may have found from a description in a day, unless the owner says otherwise.
pub const DEFAULT_LIMIT: u32 = 50;
pub const MAX_LIMIT: u32 = 10_000;
/// The daily limit as the owner's settings page shows it, in the original's words.
pub const LIMIT: LimitSpec = LimitSpec { key: "lookups_per_day", default: DEFAULT_LIMIT as i64, min: 0, max: MAX_LIMIT as i64, label: "Bible-reader lookups a day", help: "Passages found from a description (\"the prodigal son\"), for each reader. Cheap, not free." };
/// How much of what was typed is used, and how much of the model's reply.
const TYPED_MOST: usize = 200;
const SUGGESTION_MOST: usize = 80;

/// What the small AI model is told.
pub const INSTRUCTIONS: &str = "You find Bible passages for a Bible reader's \"go to\" box. The reader typed something
that isn't a plain reference: a description of a passage (\"the prodigal son\", \"where Jesus walks
on water\"), a name for one (\"the love chapter\", \"the Beatitudes\"), or a badly garbled reference.

Reply with only the reference of the one passage they most likely mean, like \"Luke 15:11-32\" or
\"1 Corinthians 13\", using the book names of the 66-book Protestant Bible. No other words.
If it doesn't describe a passage in the Bible, reply with only: NONE";

/// A reader waiting for the model's suggestion.
struct Waiting {
    request: u64,
    /// What they typed, kept only until the reply, which repeats it when nothing is found.
    description: String,
}
shared::stored!(struct Waiting { request, description });

#[derive(Default)]
pub struct State {
    /// None until the owner sets it.
    limit: Option<u32>,
    /// When each reader's descriptions of the last day were asked. Only the times.
    used: BTreeMap<ReaderId, Vec<u64>>,
    last_request: u64,
    waiting: BTreeMap<u64, Waiting>,
}
shared::stored!(struct State { limit, used, last_request, waiting });

impl State {
    /// For tests: everything a reader typed that is held at this moment.
    pub fn typed_kept(&self) -> Vec<&str> {
        self.waiting.values().map(|w| w.description.as_str()).collect()
    }
}

fn not_found(description: &str) -> String {
    format!("Couldn't find a passage for \u{201c}{description}\u{201d}. Try a reference such as John 3:16.")
}

/// The model's reply as a reference to check, or None if it found no passage.
fn suggestion(text: &str) -> Option<String> {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let reply = joined.trim_matches(|c| matches!(c, ' ' | '.' | '"' | '\''));
    if reply.is_empty() || reply.eq_ignore_ascii_case("none") {
        return None;
    }
    Some(reply.chars().take(SUGGESTION_MOST).collect())
}

pub fn step(mut state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let req = match msg {
        In::WritingReply(done) => {
            let Some(waiting) = state.waiting.remove(&done.id) else { return (state, vec![]) };
            let result = match done.result {
                Err(why) => Err(why),
                Ok(written) => match suggestion(&written.text).and_then(|s| library.understand(&s)) {
                    Some(reference) => Ok(Answer::Study(StudyAnswer::Passage(reference.written))),
                    None => Err(not_found(&waiting.description)),
                },
            };
            return (state, vec![Out::RequestsReply(Reply { id: waiting.request, result })]);
        }
        In::Requests(req) => req,
    };
    let result = match req.op {
        FindPassageOp::SetDailyLimit(_) | FindPassageOp::DailyLimit if !req.reader.owner => Err("Only the owner can do that.".to_string()),
        FindPassageOp::DailyLimit => Ok(Answer::Limit(LIMIT.at(i64::from(state.limit.unwrap_or(DEFAULT_LIMIT))))),
        FindPassageOp::SetDailyLimit(limit) => check_limit(&LIMIT, limit).map(|()| {
            state.limit = Some(limit as u32); // within 0 to MAX_LIMIT, checked
            Answer::Done
        }),
        FindPassageOp::Find { description } => {
            let description: String = description.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TYPED_MOST).collect();
            if description.is_empty() {
                Err("Type a reference, such as John 3:16".to_string())
            } else if !allowed(&mut state, req.reader.id, req.reader.owner, req.now) {
                Err("That's as many passages as can be looked up by description today. References such as John 3:16 still work.".to_string())
            } else {
                state.last_request += 1;
                state.waiting.insert(state.last_request, Waiting { request: req.id, description: description.clone() });
                let ask = WritingRequest { id: state.last_request, now: req.now, reader: Some(req.reader.id), kind: WritingKind::FindPassage, instructions: INSTRUCTIONS.to_string(), passages: description };
                return (state, vec![Out::Writing(ask)]);
            }
        }
    };
    (state, vec![Out::RequestsReply(Reply { id: req.id, result })])
}

/// Whether this reader has any left in the last 24 hours; if so, this one is counted.
fn allowed(state: &mut State, reader: ReaderId, owner: bool, now: u64) -> bool {
    if owner {
        return true;
    }
    let limit = state.limit.unwrap_or(DEFAULT_LIMIT) as usize;
    let times = state.used.entry(reader).or_default();
    times.retain(|&t| t + DAY > now);
    if times.len() >= limit {
        return false;
    }
    times.push(now);
    true
}
