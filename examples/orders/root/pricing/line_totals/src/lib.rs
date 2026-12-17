#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::vec;
use alloc::vec::Vec;
use shared::{StockLevels, Subtotal};

#[derive(Default)]
pub struct State;

pub fn step(state: State, msg: In, stock_levels: &StockLevels) -> (State, Vec<Out>) {
    match msg {
        In::Order(order) => {
            let cents = order.lines.iter().fold(0u64, |sum, line| {
                let full = line.unit_price_cents.saturating_mul(u64::from(line.quantity));
                let off = if stock_levels.plentiful(&line.item) { full.div_ceil(10) } else { 0 };
                sum.saturating_add(full - off)
            });
            (state, vec![Out::Subtotal(Subtotal { order_id: order.id, cents })])
        }
    }
}
