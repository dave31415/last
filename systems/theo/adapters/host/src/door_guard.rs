//! Guessing at a password, a sign-up answer or an invitation code is slowed down: each try is
//! counted before it is checked, and taken back when it did not fail. The count and the refusal
//! are the log's (`readers/log`); the door only says that a try is being made and how it ended.

use crate::core::Theo;
use crate::http::{Asked, Out, refused};
use shared::*;
use std::sync::Arc;
use system::RootIn;

/// A try is about to be made from this address; `username` is the account, when signing in.
/// Refused (429) when the address has failed too often in the last few minutes.
pub fn attempt(theo: &Arc<Theo>, asked: &Asked, who: &str, username: &str) -> Result<(), Out> {
    let op = LogOp::Try { address: asked.address.clone(), who: who.to_string(), username: username.to_string() };
    theo.people(|id, now| RootIn::LogRequests(LogRequest { id, now, op })).map(|_| ()).map_err(|why| refused(400, why))
}

/// The try just made did not fail.
pub fn not_a_failure(theo: &Arc<Theo>, asked: &Asked, username: &str) {
    let op = LogOp::NotAFailure { address: asked.address.clone(), username: username.to_string() };
    let _ = theo.people(|id, now| RootIn::LogRequests(LogRequest { id, now, op }));
}

/// A sign-up that was refused counts as a failed try only when it was a wrong guess at the answer.
pub fn a_wrong_guess(why: &str) -> bool {
    why.starts_with("That isn't the answer to the question.")
}

/// Accepting an invitation was refused because the code is spent or unknown.
pub fn a_bad_code(why: &str) -> bool {
    why.starts_with("This invitation has expired or has already been used.")
}

/// An invitation code that is spent or unknown goes into the list the owner reads.
pub fn bad_code(theo: &Arc<Theo>, asked: &Asked) {
    let op = LogOp::Record { kind: EventKind::InviteFailed, address: asked.address.clone(), who: String::new(), detail: "expired, used or unknown code".into() };
    let _ = theo.people(|id, now| RootIn::LogRequests(LogRequest { id, now, op }));
}
