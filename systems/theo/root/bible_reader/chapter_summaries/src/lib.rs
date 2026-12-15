#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::vec::Vec;

// POW-STUB: this part is not written yet. `pow.py check` refuses it while this line is here.
#[derive(Default)]
pub struct State;

pub fn step(state: State, _msg: In, _library: &dyn shared::Library) -> (State, Vec<Out>) {
    (state, Vec::new())
}
