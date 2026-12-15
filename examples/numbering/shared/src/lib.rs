#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

use alloc::string::String;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label(pub String);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberRequest;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number(pub u32);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeRequest;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Time(pub u64);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub kind: String,
    pub label: String,
    pub number: u32,
    pub time: u64,
}

/// What a document maker remembers while it waits for its number and the time.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub label: Option<String>,
    pub number: Option<u32>,
}
