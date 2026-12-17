#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

// Shared types: message types and pure helper functions.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub item: String,
    pub quantity: u32,
    pub unit_price_cents: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub id: u32,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restock {
    pub item: String,
    pub quantity: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reservation {
    pub order_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    pub order_id: u32,
    pub reason: String,
}

/// The answer to a request to set stock aside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StockAnswer {
    Reserved(Reservation),
    Unavailable(Rejection),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtotal {
    pub order_id: u32,
    pub cents: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Priced {
    pub order_id: u32,
    pub subtotal_cents: u64,
    pub tax_cents: u64,
    pub total_cents: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub order_id: u32,
    pub total_cents: u64,
}

/// Sales tax rate in hundredths of a percent (825 = 8.25%).
pub const TAX_BASIS_POINTS: u64 = 825;

/// Tax owed on a subtotal, rounded down to the cent.
pub fn tax_cents(subtotal_cents: u64) -> u64 {
    subtotal_cents.saturating_mul(TAX_BASIS_POINTS) / 10_000
}

/// A view: how many of each item are on hand. Inventory publishes it, and the parts that are
/// granted it are handed it to look at. It cannot be changed through.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StockLevels {
    pub on_hand: BTreeMap<String, u32>,
}

/// An item is plentiful when this many or more are on hand.
pub const PLENTIFUL: u32 = 10;
/// An item is running low when fewer than this many are on hand.
pub const LOW: u32 = 3;

impl StockLevels {
    /// How many of this item are on hand.
    pub fn of(&self, item: &str) -> u32 {
        self.on_hand.get(item).copied().unwrap_or(0)
    }
    pub fn plentiful(&self, item: &str) -> bool {
        self.of(item) >= PLENTIFUL
    }
}

/// A request to be told how many of each item are on hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockQuestion;

/// The items that are running low, in alphabetical order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReorderList {
    pub items: Vec<String>,
}
