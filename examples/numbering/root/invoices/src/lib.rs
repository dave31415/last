#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use shared::{Document, Draft, Letterhead, NumberRequest, TimeRequest};

#[derive(Default)]
pub struct State {
    draft: Draft,
}
shared::stored!(struct State { draft });

pub fn step(mut state: State, msg: In, letterhead: &dyn Letterhead) -> (State, Vec<Out>) {
    match msg {
        In::Make(label) => {
            state.draft = Draft { label: Some(label.0), number: None };
            (state, vec![Out::Numbers(NumberRequest)])
        }
        In::NumbersReply(n) => {
            state.draft.number = Some(n.0);
            (state, vec![Out::Clock(TimeRequest)])
        }
        In::ClockReply(t) => match (state.draft.label.take(), state.draft.number.take()) {
            (Some(label), Some(number)) => (state, vec![Out::Made(Document { heading: String::from(letterhead.heading()), kind: String::from("invoice"), label, number, time: t.0 })]),
            _ => (state, vec![]),
        },
    }
}
