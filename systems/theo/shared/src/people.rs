// The people: accounts, signing in, joining, personal settings and question allowances.

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Friend,
}
crate::stored!(enum Role { Owner, Friend });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Trial,
    Approved,
}
crate::stored!(enum Status { Trial, Approved });

/// One person's account, as every part sees it. The password hash is not part of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: u64,
    pub username: String,
    pub name: String,
    pub role: Role,
    pub status: Status,
    pub disabled: bool,
    pub created: u64,
    pub last_seen: Option<u64>,
    /// Questions a day for this person; none means the default.
    pub own_limit: Option<u32>,
    /// May sign in from outside the US.
    pub abroad: bool,
    pub approved_at: Option<u64>,
}
crate::stored!(struct Account {
    id, username, name, role, status, disabled, created, last_seen, own_limit, abroad, approved_at,
});

impl Account {
    pub fn is_owner(&self) -> bool {
        self.role == Role::Owner
    }
}

// ---------------------------------------------------------------- accounts

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRequest {
    pub id: u64,
    pub now: u64,
    /// Random bytes made outside, for requests that need them (a reset password).
    pub random: Vec<u8>,
    pub op: AccountOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountOp {
    Create { username: String, name: String, password: String, role: Role, status: Status },
    /// Check a username and password: the account, or none.
    Authenticate { username: String, password: String },
    /// Someone at the door gives a username and password, from a country (its two-letter code,
    /// "" when not known): the account, or a refusal with the reason for the owner's list.
    SignInFrom { username: String, password: String, country: String },
    /// The owner changes one person on the owner's page: everything asked is checked before
    /// anything is changed. `by` is the owner asking.
    Change { by: u64, user: u64, change: AccountChange },
    SetPassword { username: String, password: String },
    SetDisabled { username: String, disabled: bool },
    UsernameOf { user: u64 },
    SetStatus { user: u64, status: Status },
    SetLimit { user: u64, limit: Option<i64> },
    SetAbroad { user: u64, allowed: bool },
    /// Make up a password to give someone.
    NewPassword,
    Users,
    Owner,
}

/// What the owner may change about a person at once. `None`: leave it as it is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AccountChange {
    /// Approved, or back on the trial.
    pub approved: Option<bool>,
    pub disabled: Option<bool>,
    /// May sign in from outside the US.
    pub abroad: Option<bool>,
    /// Questions a day: `Some(None)` goes back to the default.
    pub limit: Option<Option<i64>>,
}

/// What someone outside the US is told when refused, whatever they tried. It does not say why
/// (a VPN would get round it); the owner's list does.
pub const REFUSED_ABROAD: &str = "That didn't work. If you should be able to get in, ask the person who told you about Theo.";
/// The United States and its territories, by their two-letter codes.
pub const HOME_COUNTRIES: [&str; 6] = ["US", "PR", "GU", "VI", "AS", "MP"];

/// Whether a request comes from outside the US, as far as is known: a country that is known
/// and is not at home. An address whose country is not known ("") is not abroad.
pub fn from_abroad(country: &str) -> bool {
    !country.is_empty() && !HOME_COUNTRIES.contains(&country)
}

/// Joining's request to accounts for a new account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAccount {
    pub id: u64,
    pub now: u64,
    pub username: String,
    pub name: String,
    pub password: String,
    pub role: Role,
    pub status: Status,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountResult {
    pub id: u64,
    pub result: Result<Account, String>,
}

/// An account was made or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountEvent {
    pub account: Account,
    pub password_changed: bool,
}

/// A signed-in person was just active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub user: u64,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasherRequest {
    pub id: u64,
    pub op: HashOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HashOp {
    Hash { password: String },
    Verify { hash: String, password: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HasherAnswer {
    pub id: u64,
    pub result: HashResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HashResult {
    Hash(String),
    Matches(bool),
}

// ---------------------------------------------------------------- sessions

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRequest {
    pub id: u64,
    pub now: u64,
    /// Random bytes made outside, from which a new sign-in token is made.
    pub random: Vec<u8>,
    pub op: SessionOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionOp {
    /// A new sign-in token for this person.
    SignIn { user: u64 },
    /// Whose token this is, if anyone's.
    UserFor { token: String },
    SignOut { token: String },
}

// ---------------------------------------------------------------- joining

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinRequest {
    pub id: u64,
    pub now: u64,
    /// Random bytes made outside, from which a new invitation code is made.
    pub random: Vec<u8>,
    pub op: JoinOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinOp {
    /// Make an invitation; the reply is its code, shown once.
    Invite { role: Role, note: String, days: Option<u64> },
    /// The invitation for a code, if it can still be used.
    Invitation { code: String },
    /// Someone opens an invitation link, from a country ("" when not known): the invitation, or
    /// a refusal.
    Check { code: String, country: String },
    /// Accept an invitation, from a country: the new account, or a refusal.
    Accept { code: String, username: String, name: String, password: String, country: String },
    /// Sign up, from an internet address and its country: the new account, or a refusal.
    SignUp { email: String, name: String, password: String, answer: String, address: String, country: String },
    /// The sign-up question and its answer.
    Question,
    SetQuestion { question: String, answer: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteInfo {
    pub role: Role,
    pub note: String,
    pub expires: u64,
}

// ---------------------------------------------------------------- preferences

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferenceRequest {
    pub id: u64,
    pub now: u64,
    pub op: PrefOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrefOp {
    Get { user: u64 },
    Set { user: u64, value: Vec<Pref> },
    /// Whether this account should take over the settings its browser has.
    Adopts { user: u64 },
    /// Note that settings are kept here from now on (once; later calls change nothing).
    MarkMoved,
}

/// One group of settings: its name and its contents as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pref {
    pub key: String,
    pub value: String,
}
crate::stored!(struct Pref { key, value });

// ---------------------------------------------------------------- usage

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageRequest {
    pub id: u64,
    pub now: u64,
    pub op: UsageOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageOp {
    /// Count one question against this person.
    UseQuestion { user: u64, kind: String },
    /// What this person may still ask.
    Allowance { user: u64 },
    /// How many questions this person asked in the last so many days.
    QuestionsIn { user: u64, days: u64 },
    Limit(String),
    Limits,
    SetLimits(Vec<(String, i64)>),
    RecordChat { conversation: String, user: u64 },
    ForgetChat { conversation: String },
    ChatUsers,
    /// Everyone, for the admin page.
    People,
    /// Everyone, each with what they have cost over the last so many days: the owner's table of
    /// people. It says who is asking, because only the owner is given what Theo has cost.
    Roster { reader: crate::Reader, days: u32 },
    /// People seen in the last so many hours, most recent first.
    RecentlyActive { hours: u64 },
    /// The owner only: what Theo has cost over the last so many days, with each reader named and
    /// the questions they asked beside their cost.
    Costs { reader: crate::Reader, days: u32 },
    /// What this reader's own questions have cost over the last so many days, how many they
    /// asked, and what they may still ask.
    MyCosts { reader: crate::Reader, days: u32 },
    /// The owner only: how the answers of the last so many days ended, and those that went
    /// wrong, each with the name of the reader it was for.
    Answers { reader: crate::Reader, days: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowanceKind {
    /// No limit (the owner).
    None,
    Trial,
    Daily,
}
crate::stored!(enum AllowanceKind { None, Trial, Daily });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowance {
    pub kind: AllowanceKind,
    pub used: u32,
    pub limit: Option<u32>,
}
crate::stored!(struct Allowance { kind, used, limit });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub account: Account,
    pub today: u32,
    pub total: u32,
    /// On the trial, out of free questions, and not disabled: waiting for the owner.
    pub waiting: bool,
}

/// One line of the owner's table of people: a person, and what the AI has cost on their account
/// over the stretch asked about (answers, short versions and study aids together).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterLine {
    pub person: Person,
    pub cost_micros: u64,
    /// How many of the things counted came without a price, and so are not in the sum.
    pub unpriced: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivePerson {
    pub account: Account,
    pub questions: u32,
}
crate::stored!(struct ActivePerson { account, questions });

/// A reader's own usage: what their questions cost, how many they asked, what they may still ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MyUsage {
    pub report: crate::CostReport,
    pub questions: u32,
    pub allowance: Allowance,
}
