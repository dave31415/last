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

pub fn step(mut state: State, msg: In, letterhead: &dyn Letterhead, issued: &shared::Issued) -> (State, Vec<Out>) {
    match msg {
        In::Make(label) => {
            state.draft = Draft { label: Some(label.0), number: None, earlier: None };
            (state, vec![Out::Numbers(NumberRequest)])
        }
        In::NumbersReply(n) => {
            state.draft.number = Some(n.0);
            // The counter has already moved on to give this number. What is seen is still the count from
            // when the request arrived from outside, so it is the number of documents that came before.
            state.draft.earlier = Some(issued.0);
            (state, vec![Out::Clock(TimeRequest)])
        }
        In::ClockReply(t) => match (state.draft.label.take(), state.draft.number.take()) {
            // What is seen now, at the clock's answer, may be later: other documents may have been numbered meanwhile.
            (Some(label), Some(number)) => {
                let earlier = state.draft.earlier.take().unwrap_or(0);
                (state, vec![Out::Made(Document { heading: String::from(letterhead.heading()), kind: String::from("invoice"), label, number, time: t.0, earlier })])
            }
            _ => (state, vec![]),
        },
    }
}
