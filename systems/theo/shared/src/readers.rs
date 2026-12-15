// readers: accounts and sign-in, joining, the owner's settings, question allowances, the sign-in
// log and costs. Joined in from the separate readers system on 2026-12-14.
//
// Requests on these ports are answered with `PeopleReply`, which carries a `PeopleAnswer`.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{Account, ActivePerson, Allowance, AskKind, InviteInfo, Person, Pref, Reader, ReaderId, WritingKind};

/// The reply to any request made of readers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeopleReply {
    pub id: u64,
    pub result: Result<PeopleAnswer, String>,
}

/// What a successful reply carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeopleAnswer {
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
    Roster(Vec<crate::RosterLine>),
    Active(Vec<ActivePerson>),
    Costs(Vec<CostLine>),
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
crate::stored!(enum EventKind { SignUp, SignUpFailed, LoginFailed, InviteFailed, Blocked });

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
crate::stored!(struct Event { at, kind, address, who, detail });

/// The first `most` characters of a text.
pub fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

// ---------------------------------------------------------------- costs

/// Usage tells costs that a reader asked a question, and what the AI agent charged for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionCost {
    pub at: u64,
    pub reader: ReaderId,
    pub kind: AskKind,
    /// None when the agent did not say.
    pub cost_micros: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: CostOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CostOp {
    /// The owner only: what Theo has cost in the last so many days, by reader and by what it was for.
    Totals { days: u32 },
}

/// What the AI was paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CostFor {
    Answers,
    ShortVersions,
    StudyAids,
}
crate::stored!(enum CostFor { Answers, ShortVersions, StudyAids });

impl CostFor {
    pub fn writing(kind: WritingKind) -> CostFor {
        if kind == WritingKind::ShortVersion { CostFor::ShortVersions } else { CostFor::StudyAids }
    }
}

/// One line of the account: this reader (none: no one in particular), this kind of thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostLine {
    pub reader: Option<ReaderId>,
    pub what: CostFor,
    pub count: u32,
    /// How many of them came without a price, and so are not in the sum.
    pub unpriced: u32,
    pub cost_micros: u64,
}
