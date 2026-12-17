#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::vec;
use alloc::vec::Vec;
use shared::{ReorderList, StockLevels, LOW};

#[derive(Default)]
pub struct State;

pub fn step(state: State, msg: In, stock_levels: &StockLevels) -> (State, Vec<Out>) {
    match msg {
        In::Check => {
            let items = stock_levels.on_hand.iter().filter(|(_, count)| **count < LOW).map(|(item, _)| item.clone()).collect();
            (state, vec![Out::Low(ReorderList { items })])
        }
    }
}
