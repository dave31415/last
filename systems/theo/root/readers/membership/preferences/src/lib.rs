#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use shared::{PeopleAnswer, Pref, PrefOp, PeopleReply};

/// The kinds of setting kept with an account. Anything else sent is dropped.
pub const PREF_KEYS: [&str; 2] = ["answer", "profile"];
/// The most a person's settings may take, in bytes.
pub const PREFS_MAX: usize = 4000;

#[derive(Default)]
pub struct State {
    prefs: BTreeMap<u64, Vec<Pref>>,
    /// When each account was made, learned from accounts' announcements.
    created: BTreeMap<u64, u64>,
    /// When settings began to be kept here; none until it is marked.
    moved_at: Option<u64>,
}
shared::stored!(struct State { prefs, created, moved_at });

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let req = match msg {
        In::AccountEvents(event) => {
            state.created.insert(event.account.id, event.account.created);
            return (state, vec![]);
        }
        In::Requests(req) => req,
    };
    let result = match req.op {
        PrefOp::Get { user } => Ok(PeopleAnswer::Prefs(state.prefs.get(&user).cloned())),
        PrefOp::Set { user, value } => {
            let kept: Vec<Pref> = PREF_KEYS.iter().filter_map(|key| value.iter().find(|p| p.key == *key).cloned()).collect();
            let size: usize = kept.iter().map(|p| p.key.len() + p.value.len()).sum();
            if size > PREFS_MAX {
                Err("Those settings are too large.".to_string())
            } else {
                state.prefs.insert(user, kept);
                Ok(PeopleAnswer::Done)
            }
        }
        PrefOp::Adopts { user } => {
            let adopts = if state.prefs.contains_key(&user) {
                false
            } else {
                match (state.created.get(&user), state.moved_at) {
                    (None, _) => true, // no such account: the stand-in owner when sign-in is off
                    (Some(created), Some(moved)) => *created < moved,
                    (Some(_), None) => false,
                }
            };
            Ok(PeopleAnswer::Flag(adopts))
        }
        PrefOp::MarkMoved => {
            state.moved_at.get_or_insert(req.now);
            Ok(PeopleAnswer::Done)
        }
    };
    (state, vec![Out::RequestsReply(PeopleReply { id: req.id, result })])
}
