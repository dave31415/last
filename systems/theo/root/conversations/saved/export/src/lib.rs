#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod layout;
mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use shared::{Answer, ConversationId, DocumentForm, Reply, SavedAnswer, TurnsRequest, TurnsWanted};

const NO_CONVERSATION: &str = "No such conversation.";
const NO_ANSWER: &str = "This answer can't be found in the conversation.";

/// A request for a document, waiting for the record to give the conversation.
struct Waiting {
    request: u64,
    now: u64,
    conversation: ConversationId,
    turn: Option<u32>,
    extended: bool,
    form: DocumentForm,
}
shared::stored!(struct Waiting { request, now, conversation, turn, extended, form });

/// Nothing is kept but the requests the record has not yet answered.
#[derive(Default)]
pub struct State {
    last_request: u64,
    waiting: BTreeMap<u64, Waiting>,
}
shared::stored!(struct State { last_request, waiting });

impl State {
    /// How many requests are waiting for the record.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    match msg {
        In::Requests(req) => {
            state.last_request += 1;
            let wanted = TurnsWanted::One { conversation: req.conversation.clone(), up_to: None };
            let ask = TurnsRequest { id: state.last_request, reader: req.reader, wanted };
            state.waiting.insert(state.last_request, Waiting { request: req.id, now: req.now, conversation: req.conversation, turn: req.turn, extended: req.extended, form: req.form });
            (state, vec![Out::Turns(ask)])
        }
        In::TurnsReply(reply) => {
            let Some(w) = state.waiting.remove(&reply.id) else { return (state, vec![]) };
            let result = reply.result.and_then(|found| {
                let conversation = found.into_iter().find(|c| c.id == w.conversation).ok_or_else(|| NO_CONVERSATION.to_string())?;
                // The print page keeps the maps and family trees, to draw them.
                let (pictures, ext) = match w.form {
                    DocumentForm::Markdown => (false, "md"),
                    DocumentForm::Print => (true, "pdf"),
                };
                let (filename, text) = layout::export(&conversation, w.turn, w.extended, pictures, w.now, ext).ok_or_else(|| NO_ANSWER.to_string())?;
                Ok(Answer::Saved(SavedAnswer::Document { filename, text }))
            });
            (state, vec![Out::RequestsReply(Reply { id: w.request, result })])
        }
    }
}
