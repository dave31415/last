#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{Caller, In, Out};

use alloc::vec;
use alloc::vec::Vec;
use shared::{cut, PeopleAnswer, Event, EventKind, LogOp, PeopleReply, DAY};

/// How long an event is kept.
pub const EVENT_DAYS: u64 = 90;

#[derive(Default)]
pub struct State {
    /// Oldest first.
    events: Vec<Event>,
}
shared::stored!(struct State { events });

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
        LogOp::Events { days, most } => {
            let since = now.saturating_sub(days * DAY);
            let mut list: Vec<Event> = state.events.iter().filter(|e| e.at > since).cloned().collect();
            list.sort_by(|a, b| b.at.cmp(&a.at));
            list.truncate(most as usize);
            Ok(PeopleAnswer::Events(list))
        }
    };
    (state, vec![Out::RequestsReply(who, PeopleReply { id: req.id, result })])
}
