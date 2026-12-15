#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{check_limit, PeopleAnswer, LimitSpec, LimitValue, PeopleReply, SiteOp};

/// The limits kept here: the ones that belong to no single part.
pub const LIMITS: [LimitSpec; 3] = [
    LimitSpec { key: "signups_per_address", default: 3, min: 1, max: 1000, label: "Sign-ups a day from one place" },
    LimitSpec { key: "signups_per_day", default: 20, min: 1, max: 1000, label: "Sign-ups a day in all" },
    LimitSpec { key: "max_active", default: 5, min: 1, max: 50, label: "Answers at once" },
];

#[derive(Default)]
pub struct State {
    settings: BTreeMap<String, String>,
}
shared::stored!(struct State { settings });

fn spec(key: &str) -> Option<&'static LimitSpec> {
    LIMITS.iter().find(|s| s.key == key)
}

fn limit(state: &State, spec: &LimitSpec) -> i64 {
    match state.settings.get(spec.key) {
        Some(text) if !text.is_empty() => text.parse().unwrap_or(spec.default),
        _ => spec.default,
    }
}

fn setting(state: &State, key: &str) -> String {
    state.settings.get(key).cloned().unwrap_or_default()
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let In::Requests(req) = msg;
    let result = match req.op {
        SiteOp::Setting(key) => Ok(PeopleAnswer::Text(setting(&state, &key))),
        SiteOp::SetSetting(key, value) => {
            state.settings.insert(key, value);
            Ok(PeopleAnswer::Done)
        }
        SiteOp::Limit(key) => match spec(&key) {
            Some(s) => Ok(PeopleAnswer::Number(limit(&state, s))),
            None => Err(format!("There's no setting '{key}'.")),
        },
        SiteOp::Limits => Ok(PeopleAnswer::Limits(
            LIMITS
                .iter()
                .map(|s| LimitValue { key: s.key.to_string(), label: s.label.to_string(), default: s.default, min: s.min, max: s.max, value: limit(&state, s) })
                .collect(),
        )),
        SiteOp::SetLimits(values) => {
            // Check every value before changing any, so a refusal changes nothing.
            let checked: Result<Vec<()>, String> = values
                .iter()
                .map(|(key, value)| match spec(key) {
                    Some(s) => check_limit(s, *value),
                    None => Err(format!("There's no setting '{key}'.")),
                })
                .collect();
            checked.map(|_| {
                for (key, value) in values {
                    state.settings.insert(key, value.to_string());
                }
                PeopleAnswer::Done
            })
        }
        SiteOp::SiteUrl => Ok(PeopleAnswer::Text(setting(&state, "site_url").trim_end_matches('/').to_string())),
    };
    (state, vec![Out::RequestsReply(PeopleReply { id: req.id, result })])
}
