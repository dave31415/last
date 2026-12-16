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
use shared::{
    check_password, check_username_and_name, from_abroad, password_from, Account, AccountChange, AccountEvent, AccountOp, AccountResult, EventKind, PeopleAnswer, HashOp, HashResult,
    HasherRequest, PeopleReply, Refusal, Role, Status, REFUSED_ABROAD,
};

struct Record {
    account: Account,
    /// The hash of the password, as the hasher gave it. The password itself is never kept.
    hash: String,
}
shared::stored!(struct Record { account, hash });

/// Who is waiting for a new account: someone outside, or joining.
enum Asker {
    Outside(u64),
    Joining(u64),
}
shared::stored!(enum Asker { Outside(a), Joining(a) });

/// A request that is waiting for the hasher.
enum Waiting {
    Create { asker: Asker, username: String, name: String, role: Role, status: Status, now: u64 },
    Authenticate { request: u64, user: Option<u64> },
    SetPassword { request: u64, user: u64 },
    /// A sign-in at the door: whether the username is anyone's (for the owner's list), and the
    /// country it came from.
    SignInFrom { request: u64, user: Option<u64>, known: bool, country: String },
}
shared::stored!(enum Waiting {
    Create { asker, username, name, role, status, now }, Authenticate { request, user },
    SetPassword { request, user }, SignInFrom { request, user, known, country },
});

#[derive(Default)]
pub struct State {
    records: BTreeMap<u64, Record>,
    last_id: u64,
    last_hasher_request: u64,
    waiting: BTreeMap<u64, Waiting>,
}
shared::stored!(struct State { records, last_id, last_hasher_request, waiting });

const TAKEN: &str = "That username is taken.";
/// What someone at the door is told when the username and password do not match.
pub const NO_MATCH: &str = "That username and password don't match.";
const NOT_YOURSELF: &str = "You can't disable or demote your own account.";
const LIMIT_RANGE: &str = "A daily limit is between 0 and 1000 questions.";

fn refused(why: &str, reason: &str) -> PeopleAnswer {
    PeopleAnswer::Refused(Refusal { why: why.to_string(), noted: Some((EventKind::LoginFailed, reason.to_string())), failed_try: true })
}

/// The owner's change to one person, checked whole before any of it is made.
fn change_person(state: &mut State, by: u64, user: u64, change: AccountChange, now: u64) -> (Result<PeopleAnswer, String>, Vec<Out>) {
    if user == by && (change.disabled == Some(true) || change.approved == Some(false)) {
        return (Err(NOT_YOURSELF.to_string()), vec![]);
    }
    if let Some(Some(n)) = change.limit {
        if !(0..=1000).contains(&n) {
            return (Err(LIMIT_RANGE.to_string()), vec![]);
        }
    }
    let nothing = change == AccountChange::default();
    let Some(record) = state.records.get_mut(&user) else {
        // Nothing asked of nobody changes nothing, as in the original.
        return if nothing { (Ok(PeopleAnswer::Done), vec![]) } else { (Err(format!("No user {user}")), vec![]) };
    };
    if nothing {
        return (Ok(PeopleAnswer::Done), vec![]);
    }
    let a = &mut record.account;
    if let Some(approved) = change.approved {
        a.status = if approved { Status::Approved } else { Status::Trial };
        a.approved_at = if approved { Some(now) } else { None };
    }
    if let Some(disabled) = change.disabled {
        a.disabled = disabled;
    }
    if let Some(abroad) = change.abroad {
        a.abroad = abroad;
    }
    if let Some(limit) = change.limit {
        a.own_limit = limit.map(|n| n as u32);
    }
    (Ok(PeopleAnswer::Done), vec![announce(a, false)])
}

fn find(state: &State, username: &str) -> Option<u64> {
    let wanted = username.to_lowercase();
    state.records.values().find(|r| r.account.username.to_lowercase() == wanted).map(|r| r.account.id)
}

fn reply(request: u64, result: Result<PeopleAnswer, String>) -> Out {
    Out::RequestsReply(PeopleReply { id: request, result })
}

fn answer_new(asker: &Asker, result: Result<Account, String>) -> Out {
    match asker {
        Asker::Outside(id) => reply(*id, result.map(PeopleAnswer::Account)),
        Asker::Joining(id) => Out::NewAccountReply(AccountResult { id: *id, result }),
    }
}

fn announce(account: &Account, password_changed: bool) -> Out {
    Out::AccountEvents(AccountEvent { account: account.clone(), password_changed })
}

fn ask_hasher(state: &mut State, op: HashOp, waiting: Waiting) -> Out {
    state.last_hasher_request += 1;
    state.waiting.insert(state.last_hasher_request, waiting);
    Out::Hasher(HasherRequest { id: state.last_hasher_request, op })
}

/// Checks a new account's details and, if they pass, asks the hasher for the password's hash.
fn begin_create(state: &mut State, asker: Asker, username: &str, name: &str, password: String, role: Role, status: Status, now: u64) -> Out {
    let checked = check_username_and_name(username, name).and_then(|(username, name)| {
        check_password(&password, &username, &name)?;
        if find(state, &username).is_some() {
            return Err(TAKEN.to_string());
        }
        Ok((username, name))
    });
    match checked {
        Err(why) => answer_new(&asker, Err(why)),
        Ok((username, name)) => ask_hasher(state, HashOp::Hash { password }, Waiting::Create { asker, username, name, role, status, now }),
    }
}

/// Changes one account and announces it; the reply says it is done, or that there is no such user.
fn change(state: &mut State, user: Option<u64>, missing: String, edit: impl FnOnce(&mut Account)) -> (Result<PeopleAnswer, String>, Vec<Out>) {
    match user.and_then(|id| state.records.get_mut(&id)) {
        None => (Err(missing), vec![]),
        Some(record) => {
            edit(&mut record.account);
            (Ok(PeopleAnswer::Done), vec![announce(&record.account, false)])
        }
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    match msg {
        In::Requests(req) => {
            let (id, now) = (req.id, req.now);
            let (result, mut out) = match req.op {
                AccountOp::Create { username, name, password, role, status } => {
                    let first = begin_create(&mut state, Asker::Outside(id), &username, &name, password, role, status, now);
                    return (state, vec![first]);
                }
                AccountOp::Authenticate { username, password } => {
                    let user = find(&state, username.trim()).filter(|id| !state.records[id].account.disabled);
                    // An unknown or disabled username still gives the hasher the same work to do,
                    // so the time taken says nothing about whether the account exists.
                    let op = match user {
                        Some(u) => HashOp::Verify { hash: state.records[&u].hash.clone(), password },
                        None => HashOp::Hash { password },
                    };
                    let ask = ask_hasher(&mut state, op, Waiting::Authenticate { request: id, user });
                    return (state, vec![ask]);
                }
                AccountOp::SignInFrom { username, password, country } => {
                    let known = find(&state, username.trim());
                    let user = known.filter(|id| !state.records[id].account.disabled);
                    // As for Authenticate: the hasher has the same work to do whoever it is.
                    let op = match user {
                        Some(u) => HashOp::Verify { hash: state.records[&u].hash.clone(), password },
                        None => HashOp::Hash { password },
                    };
                    let ask = ask_hasher(&mut state, op, Waiting::SignInFrom { request: id, user, known: known.is_some(), country });
                    return (state, vec![ask]);
                }
                AccountOp::Change { by, user, change } => change_person(&mut state, by, user, change, now),
                AccountOp::SetPassword { username, password } => match find(&state, &username) {
                    None => (Err(format!("No user '{username}'")), vec![]),
                    Some(user) => {
                        let account = &state.records[&user].account;
                        match check_password(&password, &account.username, &account.name) {
                            Err(why) => (Err(why), vec![]),
                            Ok(()) => {
                                let ask = ask_hasher(&mut state, HashOp::Hash { password }, Waiting::SetPassword { request: id, user });
                                return (state, vec![ask]);
                            }
                        }
                    }
                },
                AccountOp::SetDisabled { username, disabled } => {
                    let user = find(&state, &username);
                    change(&mut state, user, format!("No user '{username}'"), |a| a.disabled = disabled)
                }
                AccountOp::UsernameOf { user } => match state.records.get(&user) {
                    Some(r) => (Ok(PeopleAnswer::Text(r.account.username.clone())), vec![]),
                    None => (Err(format!("No user {user}")), vec![]),
                },
                AccountOp::SetStatus { user, status } => change(&mut state, Some(user), format!("No user {user}"), |a| {
                    a.status = status;
                    // Approving starts the daily allowance afresh.
                    a.approved_at = if status == Status::Approved { Some(now) } else { None };
                }),
                AccountOp::SetLimit { user, limit } => match limit {
                    Some(n) if !(0..=1000).contains(&n) => (Err("A daily limit is between 0 and 1000 questions.".to_string()), vec![]),
                    _ => change(&mut state, Some(user), format!("No user {user}"), |a| a.own_limit = limit.map(|n| n as u32)),
                },
                AccountOp::SetAbroad { user, allowed } => change(&mut state, Some(user), format!("No user {user}"), |a| a.abroad = allowed),
                AccountOp::NewPassword => match password_from(&req.random) {
                    Some(password) => (Ok(PeopleAnswer::Text(password)), vec![]),
                    None => (Err("A new password needs 16 random bytes.".to_string()), vec![]),
                },
                AccountOp::Users => (Ok(PeopleAnswer::Accounts(state.records.values().map(|r| r.account.clone()).collect())), vec![]),
                AccountOp::Owner => (Ok(PeopleAnswer::MaybeAccount(state.records.values().map(|r| &r.account).find(|a| a.is_owner() && !a.disabled).cloned())), vec![]),
            };
            out.push(reply(id, result));
            (state, out)
        }
        In::NewAccount(new) => {
            let first = begin_create(&mut state, Asker::Joining(new.id), &new.username, &new.name, new.password, new.role, new.status, new.now);
            (state, vec![first])
        }
        In::Seen(seen) => match state.records.get_mut(&seen.user) {
            Some(record) => {
                record.account.last_seen = Some(seen.at);
                let event = announce(&record.account, false);
                (state, vec![event])
            }
            None => (state, vec![]),
        },
        In::HasherReply(answer) => {
            let Some(waiting) = state.waiting.remove(&answer.id) else {
                return (state, vec![]); // not something this part asked for
            };
            let out = match (waiting, answer.result) {
                (Waiting::Create { asker, username, name, role, status, now }, HashResult::Hash(hash)) => {
                    if find(&state, &username).is_some() {
                        vec![answer_new(&asker, Err(TAKEN.to_string()))] // taken while the hasher was working
                    } else {
                        state.last_id += 1;
                        let account = Account { id: state.last_id, username, name, role, status, disabled: false, created: now, last_seen: None, own_limit: None, abroad: false, approved_at: None };
                        state.records.insert(account.id, Record { account: account.clone(), hash });
                        vec![announce(&account, false), answer_new(&asker, Ok(account))]
                    }
                }
                (Waiting::Create { asker, .. }, _) => vec![answer_new(&asker, Err("The password could not be hashed.".to_string()))],
                (Waiting::Authenticate { request, user }, result) => {
                    let found = match (user.and_then(|id| state.records.get(&id)), result) {
                        (Some(record), HashResult::Matches(true)) if !record.account.disabled => Some(record.account.clone()),
                        _ => None,
                    };
                    vec![reply(request, Ok(PeopleAnswer::MaybeAccount(found)))]
                }
                (Waiting::SignInFrom { request, user, known, country }, result) => {
                    let found = match (user.and_then(|id| state.records.get(&id)), result) {
                        (Some(record), HashResult::Matches(true)) if !record.account.disabled => Some(record.account.clone()),
                        _ => None,
                    };
                    let abroad = from_abroad(&country);
                    let answer = match found {
                        // The owner, and anyone the owner allows, may sign in from anywhere.
                        Some(account) if abroad && !(account.is_owner() || account.abroad) => refused(REFUSED_ABROAD, "right password, but outside the US"),
                        Some(account) => PeopleAnswer::Account(account),
                        // From abroad, the same words as for a right password: they do not tell which it was.
                        None => refused(if abroad { REFUSED_ABROAD } else { NO_MATCH }, if known { "wrong password" } else { "no such account" }),
                    };
                    vec![reply(request, Ok(answer))]
                }
                (Waiting::SetPassword { request, user }, HashResult::Hash(hash)) => match state.records.get_mut(&user) {
                    Some(record) => {
                        record.hash = hash;
                        vec![announce(&record.account, true), reply(request, Ok(PeopleAnswer::Done))]
                    }
                    None => vec![reply(request, Err(format!("No user {user}")))],
                },
                (Waiting::SetPassword { request, .. }, _) => vec![reply(request, Err("The password could not be hashed.".to_string()))],
            };
            (state, out)
        }
    }
}

/// For tests: everything kept about passwords.
pub fn stored_hashes(state: &State) -> Vec<String> {
    state.records.values().map(|r| r.hash.clone()).collect()
}
