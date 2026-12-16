//! Guessing at a password, a sign-up answer or an invitation code is slowed down: each try is
//! counted before it is checked, and taken back when it did not fail. The count and the refusal
//! are the log's (`readers/log`); the door only says that a try is being made and how it ended.
//! Whether a refused try was a guess is said by the part that refused it (`Refusal::failed_try`).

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
