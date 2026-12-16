#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{
    answer_matches, cut, from_abroad, invite_code_from, is_email, plain_code, sha256_hex, word_count, EventKind, InviteInfo, JoinOp, NewAccount, PeopleAnswer, PeopleReply, Refusal, Role, SiteOp,
    SiteRequest, Status, ANSWER_WORDS, DAY, DEFAULT_QUESTION, REFUSED_ABROAD,
};

/// How long an invitation lasts unless the owner says otherwise.
pub const INVITE_DAYS: u64 = 14;
/// What someone is told when an invitation code cannot be used.
pub const SPENT: &str = "This invitation has expired or has already been used.";
/// What someone is told when the limits on sign-ups in a day are reached.
pub const TOO_MANY_SIGN_UPS: &str = "Too many people have signed up today. Try again tomorrow, or ask the person who told you about Theo for an invitation.";
const CLOSED: &str = "Sign-up isn't open. Ask for an invitation instead.";
const TOO_LONG: &str = "Please give just the answer, in a few words.";
const WRONG: &str = "That isn't the answer to the question. Ask someone at church if you're not sure.";
const NO_EMAIL: &str = "Please give your email address.";
const ALREADY: &str = "There's already an account with that email address. Sign in instead.";

struct Invite {
    role: Role,
    note: String,
    expires: u64,
    used_by: Option<u64>,
    /// Someone is in the middle of accepting it.
    claimed: bool,
}
shared::stored!(struct Invite { role, note, expires, used_by, claimed });

/// What a request to accounts or to site was for.
enum Waiting {
    Accept { request: u64, invite: String },
    /// `at`: the sign-up counted against the day's limits while the account is being made.
    SignUp { request: u64, at: u64, address: String },
    /// Waiting for the limits on sign-ups, with the sign-up to make if there is room.
    Room { request: u64, now: u64, email: String, name: String, password: String, address: String },
}
shared::stored!(enum Waiting { Accept { request, invite }, SignUp { request, at, address }, Room { request, now, email, name, password, address } });

#[derive(Default)]
pub struct State {
    /// Hash of a code -> the invitation. The codes themselves are never kept.
    invites: BTreeMap<String, Invite>,
    question: String,
    answer: String,
    last_request: u64,
    waiting: BTreeMap<u64, Waiting>,
    /// The accounts made by signing up lately (and those being made): when, and from which
    /// internet address. Oldest first; older than a day is forgotten.
    sign_ups: Vec<(u64, String)>,
}
shared::stored!(struct State { invites, question, answer, last_request, waiting, sign_ups });

fn refusal(why: &str, noted: Option<(EventKind, String)>, failed_try: bool) -> Result<PeopleAnswer, String> {
    Ok(PeopleAnswer::Refused(Refusal { why: why.to_string(), noted, failed_try }))
}

fn sign_up_failed(why: &str, reason: String, failed_try: bool) -> Result<PeopleAnswer, String> {
    refusal(why, Some((EventKind::SignUpFailed, reason)), failed_try)
}

/// A wrong answer as the owner's list shows it.
fn wrong_answer(answer: &str) -> String {
    alloc::format!("wrong answer: \u{201c}{}\u{201d}", cut(answer.trim(), 80))
}

/// For the owner's list: whether a code was good, without saying which invitation it was.
fn code_state(state: &State, code: &str, now: u64) -> &'static str {
    if usable(state, code, now).is_some() { "a good code" } else { "expired, used or unknown code" }
}

/// The sign-ups in the last 24 hours: from this address, and in all.
fn sign_ups_today(state: &mut State, address: &str, now: u64) -> (u32, u32) {
    let since = now.saturating_sub(DAY);
    state.sign_ups.retain(|(at, _)| *at > since);
    let here = state.sign_ups.iter().filter(|(_, a)| a == address).count() as u32;
    (here, state.sign_ups.len() as u32)
}

/// Site's limits have come: room for one more sign-up, or the refusal.
fn room(state: &mut State, waiting: Waiting, limits: Result<PeopleAnswer, String>) -> Vec<Out> {
    let Waiting::Room { request, now, email, name, password, address } = waiting else { return vec![] };
    let reply = |result| vec![Out::RequestsReply(PeopleReply { id: request, result })];
    let limits = match limits {
        Ok(PeopleAnswer::Limits(limits)) => limits,
        Ok(_) => return reply(Err("Site gave the wrong kind of reply.".to_string())),
        Err(why) => return reply(Err(why)),
    };
    let of = |key: &str| limits.iter().find(|l| l.key == key).map_or(i64::MAX, |l| l.value);
    let (here, every) = sign_ups_today(state, &address, now);
    if i64::from(here) >= of("signups_per_address") {
        return reply(sign_up_failed(TOO_MANY_SIGN_UPS, alloc::format!("right answer, but {here} sign-ups from this address in a day (Admin, Settings)"), false));
    }
    if i64::from(every) >= of("signups_per_day") {
        return reply(sign_up_failed(TOO_MANY_SIGN_UPS, alloc::format!("right answer, but {every} sign-ups in all in a day (Admin, Settings)"), false));
    }
    if !is_email(&email) {
        return reply(sign_up_failed(NO_EMAIL, NO_EMAIL.to_string(), false));
    }
    // Counted now, so that sign-ups made while the account is being made see it.
    state.sign_ups.push((now, address.clone()));
    vec![ask_accounts(state, Waiting::SignUp { request, at: now, address }, now, email, name, password, Role::Friend, Status::Trial)]
}

/// The stored key of the invitation a code names, if it can still be used.
fn usable(state: &State, code: &str, now: u64) -> Option<String> {
    // Older, longer invitation tokens are matched exactly.
    [sha256_hex(&plain_code(code)), sha256_hex(code)].into_iter().find(|key| state.invites.get(key).is_some_and(|i| i.used_by.is_none() && !i.claimed && i.expires >= now))
}

fn ask_accounts(state: &mut State, waiting: Waiting, now: u64, username: String, name: String, password: String, role: Role, status: Status) -> Out {
    state.last_request += 1;
    state.waiting.insert(state.last_request, waiting);
    Out::NewAccount(NewAccount { id: state.last_request, now, username, name, password, role, status })
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let req = match msg {
        In::SiteReply(limits) => {
            let out = match state.waiting.remove(&limits.id) {
                Some(waiting @ Waiting::Room { .. }) => room(&mut state, waiting, limits.result),
                Some(other) => {
                    state.waiting.insert(limits.id, other); // not site's to answer
                    vec![]
                }
                None => vec![],
            };
            return (state, out);
        }
        In::NewAccountReply(done) => {
            let out = match state.waiting.remove(&done.id) {
                None => vec![],
                Some(Waiting::Accept { request, invite }) => {
                    if let Some(i) = state.invites.get_mut(&invite) {
                        match &done.result {
                            Ok(account) => i.used_by = Some(account.id),
                            Err(_) => i.claimed = false, // the account could not be made: the invitation can still be used
                        }
                    }
                    // A good code with a username or password that will not do is no guess at a code.
                    let result = match done.result {
                        Ok(account) => Ok(PeopleAnswer::Account(account)),
                        Err(why) => refusal(&why, None, false),
                    };
                    vec![Out::RequestsReply(PeopleReply { id: request, result })]
                }
                Some(Waiting::SignUp { request, at, address }) => {
                    let result = match done.result {
                        Ok(account) => Ok(PeopleAnswer::Account(account)),
                        Err(why) => {
                            // Not made, so not counted against the day's limits.
                            if let Some(i) = state.sign_ups.iter().position(|(t, a)| *t == at && *a == address) {
                                state.sign_ups.remove(i);
                            }
                            if why.contains("taken") { sign_up_failed(ALREADY, "email already has an account".into(), false) } else { sign_up_failed(&why, why.clone(), false) }
                        }
                    };
                    vec![Out::RequestsReply(PeopleReply { id: request, result })]
                }
                Some(other @ Waiting::Room { .. }) => {
                    state.waiting.insert(done.id, other); // not accounts' to answer
                    vec![]
                }
            };
            return (state, out);
        }
        In::Requests(req) => req,
    };
    let now = req.now;
    let result = match req.op {
        JoinOp::Invite { role, note, days } => match invite_code_from(&req.random) {
            None => Err("An invitation code needs 8 random bytes.".to_string()),
            Some(code) => {
                state.invites.insert(sha256_hex(&plain_code(&code)), Invite { role, note, expires: now + days.unwrap_or(INVITE_DAYS) * DAY, used_by: None, claimed: false });
                Ok(PeopleAnswer::Text(code))
            }
        },
        JoinOp::Invitation { code } => Ok(PeopleAnswer::Invitation(usable(&state, &code, now).map(|key| {
            let i = &state.invites[&key];
            InviteInfo { role: i.role, note: i.note.clone(), expires: i.expires }
        }))),
        JoinOp::Check { code, country } => {
            if from_abroad(&country) {
                refusal(REFUSED_ABROAD, Some((EventKind::InviteFailed, alloc::format!("outside the US; {}", code_state(&state, &code, now)))), true)
            } else {
                match usable(&state, &code, now) {
                    Some(key) => {
                        let i = &state.invites[&key];
                        Ok(PeopleAnswer::Invitation(Some(InviteInfo { role: i.role, note: i.note.clone(), expires: i.expires })))
                    }
                    None => refusal(SPENT, Some((EventKind::InviteFailed, "expired, used or unknown code".into())), true),
                }
            }
        }
        JoinOp::Accept { code, country, .. } if from_abroad(&country) => {
            refusal(REFUSED_ABROAD, Some((EventKind::InviteFailed, alloc::format!("outside the US; {}", code_state(&state, &code, now)))), true)
        }
        JoinOp::Accept { code, username, name, password, .. } => match usable(&state, &code, now) {
            None => refusal(SPENT, None, true),
            Some(key) => {
                // Claimed before the account is made: of two people accepting at the same moment,
                // the second finds it taken.
                let invite = state.invites.get_mut(&key).expect("just found");
                invite.claimed = true;
                let role = invite.role;
                let ask = ask_accounts(&mut state, Waiting::Accept { request: req.id, invite: key }, now, username, name, password, role, Status::Approved);
                return (state, vec![ask]);
            }
        },
        JoinOp::SignUp { email, name, password, answer, address, country } => {
            let email = email.trim().to_lowercase();
            let right = answer_matches(&answer, &state.answer);
            // Only a guess at the answer counts as a failed try; a refusal from abroad does too.
            let wrong = !right && !state.answer.is_empty();
            if from_abroad(&country) {
                sign_up_failed(REFUSED_ABROAD, alloc::format!("outside the US; {}", if right { "right answer".into() } else { wrong_answer(&answer) }), true)
            } else if state.answer.is_empty() {
                sign_up_failed(CLOSED, "sign-up closed".into(), false)
            } else if word_count(&answer) > ANSWER_WORDS {
                sign_up_failed(TOO_LONG, wrong_answer(&answer), true)
            } else if wrong {
                sign_up_failed(WRONG, wrong_answer(&answer), true)
            } else {
                // The right answer: is there room for one more today? Site keeps the limits.
                state.last_request += 1;
                let id = state.last_request;
                state.waiting.insert(id, Waiting::Room { request: req.id, now, email, name, password, address: cut(&address, 64) });
                return (state, vec![Out::Site(SiteRequest { id, now, op: SiteOp::Limits })]);
            }
        }
        JoinOp::Question => Ok(PeopleAnswer::Pair(if state.question.is_empty() { DEFAULT_QUESTION.to_string() } else { state.question.clone() }, state.answer.clone())),
        JoinOp::SetQuestion { question, answer } => {
            // Kept on one line, as typed but with runs of spaces made one.
            let one = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
            state.question = one(&question);
            state.answer = one(&answer);
            Ok(PeopleAnswer::Done)
        }
    };
    (state, vec![Out::RequestsReply(PeopleReply { id: req.id, result })])
}

/// For tests: whether any stored key is the code itself.
pub fn keeps_code(state: &State, code: &str) -> bool {
    state.invites.keys().any(|k| k == code || *k == plain_code(code))
}
