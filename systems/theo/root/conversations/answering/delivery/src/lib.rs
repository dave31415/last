#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::string::String;
use core::ops::Bound;
use alloc::vec;
use alloc::vec::Vec;
use shared::stored::Table;
use shared::{Answer, AskAnswer, ChatEvent, ChatId, MissedRequest, Piece, ReaderId, Reply, DAY};

/// How long a chat's pieces are kept after its last one.
const KEPT_FOR: u64 = DAY / 2;

const NO_SUCH_CHAT: &str = "No such chat session (it may have expired). Start a new chat.";

/// A chat's latest answer: whose it is, and how many pieces of it are kept.
struct Latest {
    reader: ReaderId,
    /// When its last piece was made.
    last: u64,
    /// Which answer of the chat this is.
    answer: u32,
    /// Its pieces are numbered from 1 to this, and each is a row of `pieces`.
    pieces: u32,
}
shared::stored!(struct Latest { reader, last, answer, pieces });

/// Both are tables, kept a row at a time: a new piece is one row written, however long the answer.
#[derive(Default)]
pub struct State {
    /// Each chat's latest answer.
    answers: Table<ChatId, Latest>,
    /// The pieces of those answers, by chat and by the piece's number.
    pieces: Table<(ChatId, u32), ChatEvent>,
}
shared::stored!(struct State { } tables { answers, pieces });

impl State {
    /// How many chats have pieces kept.
    pub fn chats_kept(&self) -> usize {
        self.answers.len()
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let now = match &msg {
        In::Pieces(p) => p.at,
        In::Missed(r) => r.now,
    };
    let old: Vec<ChatId> = state.answers.iter().filter(|(_, a)| now.saturating_sub(a.last) >= KEPT_FOR).map(|(chat, _)| chat.clone()).collect();
    for chat in &old {
        forget(&mut state, chat);
    }
    let out = match msg {
        In::Pieces(p) => Out::Events(number(&mut state, p)),
        In::Missed(r) => Out::MissedReply(Reply { id: r.id, result: missed(&state, &r) }),
    };
    (state, vec![out])
}

/// Drops a chat's answer and every piece of it. Gives back which answer of the chat it was.
fn forget(state: &mut State, chat: &ChatId) -> Option<u32> {
    let gone = state.answers.remove(chat)?;
    for number in 1..=gone.pieces {
        state.pieces.remove(&(chat.clone(), number));
    }
    Some(gone.answer)
}

/// Gives the piece the next number of its answer, and keeps it.
fn number(state: &mut State, p: Piece) -> ChatEvent {
    // A piece from another reader cannot belong to the answer kept, so it too starts afresh.
    // A new answer has the number after the last one's.
    let mut before = 0;
    if p.first || state.answers.get(&p.chat).is_some_and(|a| a.reader != p.reader) {
        before = forget(state, &p.chat).unwrap_or(0);
    }
    let mut latest = state.answers.remove(&p.chat).unwrap_or(Latest { reader: p.reader, last: p.at, answer: before.saturating_add(1), pieces: 0 });
    latest.last = latest.last.max(p.at);
    latest.pieces = latest.pieces.saturating_add(1);
    let event = ChatEvent { chat: p.chat, reader: p.reader, answer: latest.answer, number: latest.pieces, what: p.what };
    state.answers.insert(event.chat.clone(), latest);
    state.pieces.insert((event.chat.clone(), event.number), event.clone());
    event
}

fn missed(state: &State, r: &MissedRequest) -> Result<Answer, String> {
    match state.answers.get(&r.chat) {
        Some(a) if a.reader == r.reader.id => {
            let pieces = state.pieces.range((Bound::Excluded((r.chat.clone(), r.after)), Bound::Included((r.chat.clone(), u32::MAX)))).map(|(_, e)| e.clone()).collect();
            Ok(Answer::Asking(AskAnswer::Pieces(pieces)))
        }
        _ => Err(NO_SUCH_CHAT.into()),
    }
}
