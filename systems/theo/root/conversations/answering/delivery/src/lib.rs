#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use shared::{Answer, AskAnswer, ChatEvent, ChatId, MissedRequest, Piece, ReaderId, Reply, DAY};

/// How long a chat's pieces are kept after its last one.
const KEPT_FOR: u64 = DAY / 2;

const NO_SUCH_CHAT: &str = "No such chat session (it may have expired). Start a new chat.";

/// The pieces of one chat's latest answer. `events[i].number == i + 1` always.
struct Kept {
    reader: ReaderId,
    last: u64,
    /// Which answer of the chat these are the pieces of.
    answer: u32,
    events: Vec<ChatEvent>,
}
shared::stored!(struct Kept { reader, last, answer, events });

#[derive(Default)]
pub struct State {
    chats: BTreeMap<ChatId, Kept>,
}
shared::stored!(struct State { chats });

impl State {
    /// How many chats have pieces kept.
    pub fn chats_kept(&self) -> usize {
        self.chats.len()
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let now = match &msg {
        In::Pieces(p) => p.at,
        In::Missed(r) => r.now,
    };
    state.chats.retain(|_, k| now.saturating_sub(k.last) < KEPT_FOR);
    let out = match msg {
        In::Pieces(p) => Out::Events(number(&mut state, p)),
        In::Missed(r) => Out::MissedReply(Reply { id: r.id, result: missed(&state, &r) }),
    };
    (state, vec![out])
}

/// Gives the piece the next number of its answer, and keeps it.
fn number(state: &mut State, p: Piece) -> ChatEvent {
    // A piece from another reader cannot belong to the answer kept, so it too starts afresh.
    // A new answer has the number after the last one's.
    let mut before = 0;
    if p.first || state.chats.get(&p.chat).is_some_and(|k| k.reader != p.reader) {
        before = state.chats.remove(&p.chat).map_or(0, |k| k.answer);
    }
    let kept = state.chats.entry(p.chat.clone()).or_insert(Kept { reader: p.reader, last: p.at, answer: before.saturating_add(1), events: Vec::new() });
    kept.last = kept.last.max(p.at);
    let number = u32::try_from(kept.events.len()).unwrap_or(u32::MAX).saturating_add(1);
    let event = ChatEvent { chat: p.chat, reader: p.reader, answer: kept.answer, number, what: p.what };
    kept.events.push(event.clone());
    event
}

fn missed(state: &State, r: &MissedRequest) -> Result<Answer, String> {
    match state.chats.get(&r.chat) {
        Some(k) if k.reader == r.reader.id => {
            let pieces = k.events.iter().skip(r.after as usize).cloned().collect();
            Ok(Answer::Asking(AskAnswer::Pieces(pieces)))
        }
        _ => Err(NO_SUCH_CHAT.into()),
    }
}
