#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{Caller, In, Out};

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use shared::{cut, PeopleAnswer, Event, EventKind, LogOp, PeopleReply, DAY};

/// How long an event is kept.
pub const EVENT_DAYS: u64 = 90;
/// How many failed tries one address may make within `WINDOW` seconds before it is refused.
pub const MAX_FAILURES: usize = 10;
pub const WINDOW: u64 = 15 * 60;
const BLOCKED: &str = "Too many failed attempts. Try again in a few minutes.";

#[derive(Default)]
pub struct State {
    /// Oldest first.
    events: Vec<Event>,
    /// The tries lately counted as failures: when, from which address, at which username (none
    /// for a sign-up answer or an invitation code). Oldest first.
    tries: Vec<(u64, String, String)>,
}
shared::stored!(struct State { events, tries });

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let In::Requests(who, req) = msg;
    let now = req.now;
    let result = match req.op {
        LogOp::Record { kind, address, who, detail } => {
            let oldest = now.saturating_sub(EVENT_DAYS * DAY);
            state.events.retain(|e| e.at >= oldest);
            state.events.push(Event { at: now, kind, address: cut(&address, 64), who: cut(who.trim(), 200), detail: cut(&detail, 300) });
            Ok(PeopleAnswer::Done)
        }
        LogOp::SignUpsToday { address } => {
            let since = now.saturating_sub(DAY);
            let address = cut(&address, 64);
            let recent = state.events.iter().filter(|e| e.kind == EventKind::SignUp && e.at > since);
            let (mut here, mut all) = (0, 0);
            for e in recent {
                all += 1;
                if e.address == address {
                    here += 1;
                }
            }
            Ok(PeopleAnswer::SignUps { here, all })
        }
        LogOp::Try { address, who, username } => {
            let address = cut(&address, 64);
            let since = now.saturating_sub(WINDOW);
            state.tries.retain(|t| t.0 > since);
            let recent = state.tries.iter().filter(|t| t.1 == address).count();
            // One more is counted when the address is first refused; after that, nothing is added,
            // so the refusal ends a quarter of an hour after the tenth failure.
            if recent <= MAX_FAILURES {
                state.tries.push((now, address.clone(), cut(&username.trim().to_lowercase(), 200)));
            }
            if recent == MAX_FAILURES {
                // The owner is told once for each run of refusals.
                let detail = alloc::format!("{MAX_FAILURES} failures in {} minutes", WINDOW / 60);
                state.events.push(Event { at: now, kind: EventKind::Blocked, address, who: cut(who.trim(), 200), detail });
            }
            if recent >= MAX_FAILURES { Err(BLOCKED.into()) } else { Ok(PeopleAnswer::Done) }
        }
        LogOp::NotAFailure { address, username } => {
            let (address, username) = (cut(&address, 64), username.trim().to_lowercase());
            if username.is_empty() {
                if let Some(last) = state.tries.iter().rposition(|t| t.1 == address && t.2.is_empty()) {
                    state.tries.remove(last);
                }
            } else {
                state.tries.retain(|t| t.1 != address || t.2 != username);
            }
            Ok(PeopleAnswer::Done)
        }
        LogOp::Events { days, most } => {
            let since = now.saturating_sub(days * DAY);
            // Newest first; of two in the same second, the later recorded first.
            let mut list: Vec<Event> = state.events.iter().rev().filter(|e| e.at > since).cloned().collect();
            list.sort_by(|a, b| b.at.cmp(&a.at));
            list.truncate(most as usize);
            Ok(PeopleAnswer::Events(list))
        }
    };
    (state, vec![Out::RequestsReply(who, PeopleReply { id: req.id, result })])
}
