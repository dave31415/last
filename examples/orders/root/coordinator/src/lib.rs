#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use shared::{Order, Receipt, Rejection, StockAnswer};

/// Orders that have been accepted and not yet finished.
#[derive(Default)]
pub struct State {
    waiting: BTreeMap<u32, Order>,
}

impl State {
    pub fn in_progress(&self) -> usize {
        self.waiting.len()
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let out = match msg {
        In::PlaceOrder(order) => {
            if order.lines.is_empty() {
                vec![Out::Rejected(Rejection { order_id: order.id, reason: String::from("the order has no lines") })]
            } else if state.waiting.contains_key(&order.id) {
                vec![Out::Rejected(Rejection { order_id: order.id, reason: String::from("an order with this id is already in progress") })]
            } else {
                state.waiting.insert(order.id, order.clone());
                vec![Out::Stock(order)]
            }
        }
        In::StockReply(StockAnswer::Reserved(r)) => match state.waiting.get(&r.order_id) {
            Some(order) => vec![Out::Pricing(order.clone())],
            None => vec![],
        },
        In::StockReply(StockAnswer::Unavailable(rejection)) => match state.waiting.remove(&rejection.order_id) {
            Some(_) => vec![Out::Rejected(rejection)],
            None => vec![],
        },
        In::PricingReply(p) => match state.waiting.remove(&p.order_id) {
            Some(_) => vec![Out::Receipt(Receipt { order_id: p.order_id, total_cents: p.total_cents })],
            None => vec![],
        },
    };
    (state, out)
}
