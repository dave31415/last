#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{Caller, In, Out};

use alloc::vec;
use alloc::vec::Vec;
use shared::{Issued, Number};

#[derive(Default)]
pub struct State {
    last: u32,
}
shared::stored!(struct State { last });

/// What the counter publishes: how many numbers it has given out.
pub fn issued(state: &State) -> Issued {
    Issued(state.last)
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    match msg {
        In::Next(who, _) => {
            state.last += 1;
            let n = state.last;
            (state, vec![Out::NextReply(who, Number(n))])
        }
    }
}
