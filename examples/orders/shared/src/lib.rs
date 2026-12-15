#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

// Shared types: message types and pure helper functions.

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
