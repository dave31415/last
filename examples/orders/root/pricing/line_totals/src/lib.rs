#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::vec;
use alloc::vec::Vec;
use shared::Subtotal;

#[derive(Default)]
pub struct State;

pub fn step(state: State, msg: In) -> (State, Vec<Out>) {
    match msg {
        In::Order(order) => {
            let cents = order
                .lines
                .iter()
                .fold(0u64, |sum, line| sum.saturating_add(line.unit_price_cents.saturating_mul(u64::from(line.quantity))));
            (state, vec![Out::Subtotal(Subtotal { order_id: order.id, cents })])
        }
    }
}
