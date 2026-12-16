//! How long an answer usually takes, worked out from how the recent ones ended.

use alloc::vec::Vec;
use shared::{AnswerEnding, AskKind, Outcome, Reused, TypicalTime, DAY};

/// How far back answers count, and how many there must be before their times are believed.
pub const DAYS: u64 = 60;
pub const LEAST: usize = 5;
/// What readers are told to expect before there is enough history, in seconds: the usual time
/// and a long one, for an ordinary answer and for going deeper. Measured on real answers.
pub const STARTING: [(AskKind, u32, u32); 2] = [(AskKind::Answer, 75, 180), (AskKind::Deeper, 150, 300)];

/// Thousandths of a second as whole seconds, to the nearest; a half goes to the even second.
fn seconds(ms: u64) -> u32 {
    let (whole, rest) = (ms / 1000, ms % 1000);
    (whole + u64::from(rest > 500 || (rest == 500 && whole % 2 == 1))) as u32
}

/// For an ordinary answer and for going deeper: the middle time of the last sixty days' answers
/// and the time nine in ten came within. Failed answers, and those made wholly from answers kept
/// before, are left out. With fewer than five, the starting values stand.
pub fn typical(endings: &[AnswerEnding], now: u64) -> Vec<TypicalTime> {
    let since = now.saturating_sub(DAYS * DAY);
    let of = |(kind, usual, long): (AskKind, u32, u32)| {
        let mut times: Vec<u64> = (endings.iter())
            .filter(|e| e.kind == kind && e.at > since && e.reused != Reused::All && !matches!(e.outcome, Outcome::Failed(_)))
            .map(|e| e.timing.total_ms)
            .collect();
        times.sort_unstable();
        let n = times.len();
        let (usual, long) = if n >= LEAST { (seconds(times[n / 2]), seconds(times[(n - 1).min(n * 9 / 10)])) } else { (usual, long) };
        TypicalTime { kind, usual, long: long.max(usual), answers: n as u32 }
    };
    STARTING.into_iter().map(of).collect()
}
