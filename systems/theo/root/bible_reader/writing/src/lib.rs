#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{Caller, In, Out};

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use shared::{ReaderId, UsageReport, WritingKind, WritingRequest, WritingResult, WritingWords};

/// A piece the model has been asked for and has not yet answered.
struct Asked {
    caller: Caller,
    /// The asker's own id for it, restored on the way back.
    id: u64,
    at: u64,
    reader: Option<ReaderId>,
    kind: WritingKind,
}
shared::stored!(struct Asked { caller, id, at, reader, kind });

#[derive(Default)]
pub struct State {
    last_request: u64,
    waiting: BTreeMap<u64, Asked>,
}
shared::stored!(struct State { last_request, waiting });

impl State {
    /// How many pieces the model has been asked for and has not yet answered.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let out = match msg {
        In::Pieces(caller, req) => {
            state.last_request += 1;
            state.waiting.insert(state.last_request, Asked { caller, id: req.id, at: req.now, reader: req.reader, kind: req.kind });
            vec![Out::Writer(WritingRequest { id: state.last_request, ..req })]
        }
        // The model's words on the way: only a summary and an explanation are shown meanwhile.
        In::Words(w) => match state.waiting.get(&w.id).map(|asked| (asked.kind, WritingWords { id: asked.id, text: w.text })) {
            Some((WritingKind::ChapterSummary, words)) => vec![Out::SummaryWords(words)],
            Some((WritingKind::Explanation, words)) => vec![Out::ExplanationWords(words)],
            _ => vec![],
        },
        In::WriterReply(done) => match state.waiting.remove(&done.id) {
            None => vec![],
            Some(asked) => {
                let report = done.result.as_ref().ok().map(|w| Out::Usage(UsageReport { at: asked.at, reader: asked.reader, kind: asked.kind, cost_micros: w.cost_micros }));
                let mut out = vec![Out::PiecesReply(asked.caller, WritingResult { id: asked.id, result: done.result })];
                out.extend(report);
                out
            }
        },
    };
    (state, out)
}
