#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::vec;
use alloc::vec::Vec;
use shared::{tax_cents, Priced};

#[derive(Default)]
pub struct State;

pub fn step(state: State, msg: In) -> (State, Vec<Out>) {
    match msg {
        In::Subtotal(s) => {
            let tax = tax_cents(s.cents);
            let priced = Priced { order_id: s.order_id, subtotal_cents: s.cents, tax_cents: tax, total_cents: s.cents.saturating_add(tax) };
            (state, vec![Out::Priced(priced)])
        }
    }
}
