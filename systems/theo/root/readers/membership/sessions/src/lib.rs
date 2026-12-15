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
use shared::{sha256_hex, token_from, Account, PeopleAnswer, PeopleReply, Seen, SessionOp, DAY};

/// How long a sign-in lasts.
pub const LOGIN_DAYS: u64 = 30;

struct Login {
    user: u64,
    expires: u64,
}
shared::stored!(struct Login { user, expires });

#[derive(Default)]
pub struct State {
    /// Hash of a sign-in token -> the sign-in. The tokens themselves are never kept.
    logins: BTreeMap<String, Login>,
    /// A copy of every account, kept up to date from the announcements accounts sends.
    accounts: BTreeMap<u64, Account>,
    /// When each person was last reported as active.
    reported: BTreeMap<u64, u64>,
}
shared::stored!(struct State { logins, accounts, reported });

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let req = match msg {
        In::AccountEvents(event) => {
            let id = event.account.id;
            if event.account.disabled || event.password_changed {
                state.logins.retain(|_, login| login.user != id); // signed out on every device
            }
            state.accounts.insert(id, event.account);
            return (state, vec![]);
        }
        In::Requests(req) => req,
    };
    let now = req.now;
    let mut out = Vec::new();
    let result = match req.op {
        SessionOp::SignIn { user } => match (state.accounts.get(&user), token_from(&req.random)) {
            (None, _) => Err(format!("No user {user}")),
            (Some(a), _) if a.disabled => Err(format!("No user {user}")),
            (_, None) => Err("A sign-in token needs 32 random bytes.".to_string()),
            (Some(_), Some(token)) => {
                state.logins.retain(|_, login| login.expires >= now);
                state.logins.insert(sha256_hex(&token), Login { user, expires: now + LOGIN_DAYS * DAY });
                Ok(PeopleAnswer::Text(token))
            }
        },
        SessionOp::UserFor { token } => {
            let key = sha256_hex(&token);
            let found = match state.logins.get_mut(&key) {
                Some(login) if login.expires > now && !token.is_empty() => match state.accounts.get(&login.user) {
                    Some(account) if !account.disabled => {
                        // Extended at most once a day, so someone who keeps using Theo stays signed in.
                        if login.expires < now + (LOGIN_DAYS - 1) * DAY {
                            login.expires = now + LOGIN_DAYS * DAY;
                        }
                        Some(account.clone())
                    }
                    _ => None,
                },
                _ => None,
            };
            if let Some(account) = &found {
                let last = state.reported.get(&account.id).copied().or(account.last_seen).unwrap_or(0);
                if last + 60 < now || last == 0 {
                    state.reported.insert(account.id, now);
                    out.push(Out::Seen(Seen { user: account.id, at: now })); // at most once a minute
                }
            }
            Ok(PeopleAnswer::MaybeAccount(found))
        }
        SessionOp::SignOut { token } => {
            state.logins.remove(&sha256_hex(&token));
            Ok(PeopleAnswer::Done)
        }
    };
    out.push(Out::RequestsReply(PeopleReply { id: req.id, result }));
    (state, out)
}

/// For tests: whether any stored key is the token itself.
pub fn keeps_token(state: &State, token: &str) -> bool {
    state.logins.keys().any(|k| k == token)
}
