#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

// Message types shared by the parts of readers, and pure helpers.
//
// Every request from outside carries `id`, which the reply repeats so the two can be matched,
// and `now`, the time in seconds, stamped on it outside. No part reads a clock.

use alloc::string::String;
use alloc::vec::Vec;

mod people;
mod text;
pub use people::*;
pub use text::*;

pub const DAY: u64 = 86_400;

/// The reply to any request from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub id: u64,
    pub result: Result<Answer, String>,
}

/// What a successful reply carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Done,
    Text(String),
    Number(i64),
    Limits(Vec<LimitValue>),
    SignUps { here: u32, all: u32 },
    Events(Vec<Event>),
    Flag(bool),
    Pair(String, String),
    Account(Account),
    /// The account, or none: a wrong password, an unknown token.
    MaybeAccount(Option<Account>),
    Accounts(Vec<Account>),
    Invitation(Option<InviteInfo>),
    Prefs(Option<Vec<Pref>>),
    Allowance(Allowance),
    ChatUsers(Vec<(String, u64)>),
    People(Vec<Person>),
    Active(Vec<ActivePerson>),
}

// ---------------------------------------------------------------- site

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteRequest {
    pub id: u64,
    pub now: u64,
    pub op: SiteOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SiteOp {
    Setting(String),
    SetSetting(String, String),
    Limit(String),
    Limits,
    SetLimits(Vec<(String, i64)>),
    SiteUrl,
}

/// A limit the owner may set, with its allowed range and wording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitSpec {
    pub key: &'static str,
    pub default: i64,
    pub min: i64,
    pub max: i64,
    pub label: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitValue {
    pub key: String,
    pub label: String,
    pub default: i64,
    pub min: i64,
    pub max: i64,
    pub value: i64,
}

/// Checks a proposed value against a limit's range; the message is what the owner is shown.
pub fn check_limit(spec: &LimitSpec, value: i64) -> Result<(), String> {
    if value < spec.min || value > spec.max {
        return Err(alloc::format!("{} must be between {} and {}.", spec.label, spec.min, spec.max));
    }
    Ok(())
}

// ---------------------------------------------------------------- log

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRequest {
    pub id: u64,
    pub now: u64,
    pub op: LogOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogOp {
    Record { kind: EventKind, address: String, who: String, detail: String },
    /// Sign-ups in the last 24 hours: from this address, and in all.
    SignUpsToday { address: String },
    /// The latest events, newest first.
    Events { days: u64, most: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    SignUp,
    SignUpFailed,
    LoginFailed,
    InviteFailed,
    Blocked,
}

impl EventKind {
    pub fn label(self) -> &'static str {
        match self {
            EventKind::SignUp => "Signed up",
            EventKind::SignUpFailed => "Sign-up refused",
            EventKind::LoginFailed => "Sign-in failed",
            EventKind::InviteFailed => "Invitation code refused",
            EventKind::Blocked => "Too many failures: blocked for a while",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub at: u64,
    pub kind: EventKind,
    pub address: String,
    pub who: String,
    pub detail: String,
}

/// The first `most` characters of a text.
pub fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}
