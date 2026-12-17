#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use shared::{Rejection, Reservation, StockAnswer, StockLevels};

/// Units on hand for each item.
#[derive(Default)]
pub struct State {
    stock: BTreeMap<String, u32>,
}

impl State {
    pub fn on_hand(&self, item: &str) -> u32 {
        self.stock.get(item).copied().unwrap_or(0)
    }
}

/// What inventory publishes: how many of each item are on hand. Worked out from the state alone.
pub fn stock_levels(state: &State) -> StockLevels {
    StockLevels { on_hand: state.stock.clone() }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    match msg {
        In::Count(_) => {
            let answer = stock_levels(&state);
            (state, vec![Out::CountReply(answer)])
        }
        In::Restock(r) => {
            let count = state.stock.entry(r.item).or_insert(0);
            *count = count.saturating_add(r.quantity);
            (state, vec![])
        }
        In::Reserve(order) => {
            let mut wanted: BTreeMap<&str, u32> = BTreeMap::new();
            for line in &order.lines {
                let w = wanted.entry(line.item.as_str()).or_insert(0);
                *w = w.saturating_add(line.quantity);
            }
            for (item, quantity) in &wanted {
                if state.on_hand(item) < *quantity {
                    let reason = format!("not enough {} in stock", item);
                    return (state, vec![Out::ReserveReply(StockAnswer::Unavailable(Rejection { order_id: order.id, reason }))]);
                }
            }
            for (item, quantity) in &wanted {
                if let Some(count) = state.stock.get_mut(*item) {
                    *count = count.saturating_sub(*quantity);
                }
            }
            (state, vec![Out::ReserveReply(StockAnswer::Reserved(Reservation { order_id: order.id }))])
        }
    }
}
