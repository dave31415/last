// readers: accounts and sign-in, joining, the owner's settings, question allowances, the sign-in
// log and costs. Joined in from the separate readers system on 2026-12-14.
//
// Requests on these ports are answered with `PeopleReply`, which carries a `PeopleAnswer`.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{Account, ActivePerson, Allowance, AskKind, InviteInfo, Outcome, Person, Pref, Reader, ReaderId, Reused, Timing, WritingKind};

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
    CostReport(CostReport),
    MyUsage(crate::MyUsage),
    AnswerReport(AnswerReport),
    Attention(AttentionReport),
    HappeningNow(HappeningNow),
    PublicLinks(Vec<crate::OwnerLink>),
    Typical(Vec<TypicalTime>),
    /// A way in (signing in, signing up, an invitation code) was refused.
    Refused(Refusal),
}

/// A way in refused: what the person is told, what the owner's list of sign-in problems is to
/// say about it, and whether it counts as a failed try (a guess at a password, an answer or a
/// code), toward the limit on failed tries from one address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub why: String,
    /// The kind of entry for the owner's list and the reason it gives; none: nothing is listed.
    pub noted: Option<(EventKind, String)>,
    pub failed_try: bool,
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
    /// A sentence under the limit on the owner's page, saying what it is for.
    pub help: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitValue {
    pub key: String,
    pub label: String,
    pub default: i64,
    pub min: i64,
    pub max: i64,
    pub value: i64,
    pub help: String,
}
crate::stored!(struct LimitValue { key, label, default, min, max, value, help });

impl LimitSpec {
    /// This limit as it stands, set to `value`, for the owner's page.
    pub fn at(&self, value: i64) -> LimitValue {
        LimitValue { key: self.key.into(), label: self.label.into(), default: self.default, min: self.min, max: self.max, value, help: self.help.into() }
    }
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
    /// Someone at this address is about to try a password, a sign-up answer or an invitation
    /// code. The try is counted as a failure until `NotAFailure` takes it back, so that tries
    /// sent together are all counted. Refused once the address has failed too often lately.
    /// `username` is the account tried, if it is a sign-in; `who` is for the owner's list.
    Try { address: String, who: String, username: String },
    /// The last try from this address did not fail. After a sign-in, the earlier failures at
    /// the same username are forgotten too, but never those at another's.
    NotAFailure { address: String, username: String },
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
    /// What Theo has cost in the last so many days: in all, by reader, by what it was for and
    /// day by day, with how long answers took. `of` none: everyone's, for the owner only.
    /// `of` a reader: that reader's alone, for the owner or for that reader.
    Report { days: u32, of: Option<ReaderId> },
    /// The owner only: how the answers of the last so many days ended, and those that went wrong.
    Answers { days: u32 },
    /// How long an answer usually takes, for telling a reader what to expect while one is being
    /// written. Anyone signed in may ask.
    Typical,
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

/// Exactly what the AI was paid for: the finer kinds behind `CostFor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CostKind {
    Answer,
    Deeper,
    Fresh,
    Restore,
    ShortVersion,
    ChapterSummary,
    Explanation,
    Introduction,
    FindPassage,
}
crate::stored!(enum CostKind { Answer, Deeper, Fresh, Restore, ShortVersion, ChapterSummary, Explanation, Introduction, FindPassage });

impl CostKind {
    pub fn asked(kind: AskKind) -> CostKind {
        match kind {
            AskKind::Answer => CostKind::Answer,
            AskKind::Deeper => CostKind::Deeper,
            AskKind::Fresh => CostKind::Fresh,
            AskKind::Restore => CostKind::Restore,
        }
    }
    pub fn written(kind: WritingKind) -> CostKind {
        match kind {
            WritingKind::ShortVersion => CostKind::ShortVersion,
            WritingKind::ChapterSummary => CostKind::ChapterSummary,
            WritingKind::Explanation => CostKind::Explanation,
            WritingKind::Introduction => CostKind::Introduction,
            WritingKind::FindPassage => CostKind::FindPassage,
        }
    }
    /// The short name the pages know this kind by.
    pub fn name(self) -> &'static str {
        match self {
            CostKind::Answer => "answer",
            CostKind::Deeper => "deeper",
            CostKind::Fresh => "refresh",
            CostKind::Restore => "restore",
            CostKind::ShortVersion => "summary",
            CostKind::ChapterSummary => "notes",
            CostKind::Explanation => "explain",
            CostKind::Introduction => "intro",
            CostKind::FindPassage => "find",
        }
    }
    /// The words the owner and the readers are shown for it.
    pub fn label(self) -> &'static str {
        match self {
            CostKind::Answer => "Answers",
            CostKind::Deeper => "Go deeper",
            CostKind::Fresh => "Refreshed answers",
            CostKind::Restore => "Restoring a chat (refresh)",
            CostKind::ShortVersion => "Terse summaries",
            CostKind::ChapterSummary => "Commentary summaries",
            CostKind::Explanation => "Quick explanations",
            CostKind::Introduction => "Book introductions",
            CostKind::FindPassage => "Finding a passage",
        }
    }
}

/// A sum of costs: how many things were paid for, how many of them came without a price (and so
/// are not in the sum), and the money.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CostSum {
    pub count: u32,
    pub unpriced: u32,
    pub cost_micros: u64,
}

/// One reader's line of the cost report. Costs gives the reader and the sum. It does not know
/// names or question counts and leaves them empty; usage, which does, fills them in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostReader {
    /// None: written for no one in particular.
    pub reader: Option<ReaderId>,
    pub sum: CostSum,
    pub name: String,
    pub username: Option<String>,
    pub questions: u32,
}

/// How long answers of one kind took, on average. Failed answers, and those made wholly from
/// answers kept before, are left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeedLine {
    pub kind: AskKind,
    pub answers: u32,
    pub total_ms: u64,
    pub slowest_ms: u64,
    pub start_ms: u64,
    pub model_ms: u64,
    pub lookups_ms: u64,
    /// The agent's steps and lookups for one answer, on average, in thousandths.
    pub steps_thousandths: u64,
    pub lookups_thousandths: u64,
}

/// How long answers of one kind have usually taken lately, in whole seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypicalTime {
    pub kind: AskKind,
    /// The middle one: half took longer.
    pub usual: u32,
    /// One in ten took longer than this.
    pub long: u32,
    /// How many answers this rests on. With too few, `usual` and `long` are fixed starting values.
    pub answers: u32,
}

/// What Theo has cost over a stretch of days.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostReport {
    pub days: u32,
    pub total: CostSum,
    /// The dearest first.
    pub readers: Vec<CostReader>,
    /// The dearest first.
    pub kinds: Vec<(CostKind, CostSum)>,
    /// One line for each day something was paid for, the latest first. The day is counted in
    /// whole days since 1970.
    pub daily: Vec<(u64, CostSum)>,
    /// The kind with the most answers first.
    pub speed: Vec<SpeedLine>,
}

/// Usage tells costs how one answer ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerEnding {
    pub at: u64,
    pub reader: ReaderId,
    pub kind: AskKind,
    pub outcome: Outcome,
    pub timing: Timing,
    pub reused: Reused,
}
crate::stored!(struct AnswerEnding { at, reader, kind, outcome, timing, reused });

/// How many answers ended each way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnswerCounts {
    pub finished: u32,
    pub failed: u32,
    pub stopped: u32,
    pub empty: u32,
}

/// An answer that went wrong: it failed, or ended with nothing written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerProblem {
    pub at: u64,
    pub reader: ReaderId,
    /// The reader's name. Costs does not know names and leaves this empty; usage fills it in.
    pub who: String,
    pub kind: AskKind,
    pub outcome: Outcome,
    pub total_ms: u64,
}

/// How the answers of a stretch of days ended, and the latest that went wrong, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerReport {
    pub days: u32,
    pub counts: AnswerCounts,
    pub problems: Vec<AnswerProblem>,
}

// ---------------------------------------------------------------- overview

/// A request for one of the owner's pages that draws on several parts. All are the owner's only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: OverviewOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverviewOp {
    /// What is waiting for the owner.
    Attention,
    /// The owner has looked at one of the lists: from now on only newer entries are counted.
    /// The reply is what is waiting now.
    MarkSeen(SeenList),
    /// Who is using Theo right now.
    HappeningNow,
    /// Every public link, newest first, with who made it.
    PublicLinks,
}
crate::stored!(enum OverviewOp { Attention, MarkSeen(a), HappeningNow, PublicLinks });

/// A list the owner looks through, of which only what is new since the last look is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SeenList {
    /// Answers that went wrong.
    Answers,
    /// Sign-in problems.
    SignIns,
    SignUps,
}
crate::stored!(enum SeenList { Answers, SignIns, SignUps });

/// What is waiting for the owner. The first two wait until dealt with; the other three count
/// only what is newer than the owner's last look, and never more than a week back.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AttentionReport {
    /// People who have used their free questions and wait to be approved.
    pub waiting: u32,
    /// Feedback not yet marked as dealt with.
    pub feedback: u32,
    pub answers: u32,
    pub signins: u32,
    pub signups: u32,
    /// When the owner last looked at each list; none if never.
    pub seen_answers: Option<u64>,
    pub seen_signins: Option<u64>,
    pub seen_signups: Option<u64>,
}

impl AttentionReport {
    pub fn total(&self) -> u32 {
        self.waiting + self.feedback + self.answers + self.signins + self.signups
    }
}

/// Who is using Theo right now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HappeningNow {
    /// Answers being written, the longest under way first.
    pub answering: Vec<NowAnswering>,
    /// The other open chats, the most recently used first.
    pub open: Vec<NowOpen>,
    /// People seen in the last day, the most recent first, with their questions in that time.
    pub recent: Vec<ActivePerson>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowAnswering {
    pub name: String,
    pub question: String,
    pub seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowOpen {
    pub name: String,
    pub idle_seconds: u64,
    pub questions: u32,
    pub asleep: bool,
}
