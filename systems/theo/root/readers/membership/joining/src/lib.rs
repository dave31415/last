#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{answer_matches, invite_code_from, is_email, plain_code, sha256_hex, word_count, PeopleAnswer, InviteInfo, JoinOp, NewAccount, PeopleReply, Role, Status, ANSWER_WORDS, DAY, DEFAULT_QUESTION};

/// How long an invitation lasts unless the owner says otherwise.
pub const INVITE_DAYS: u64 = 14;
const SPENT: &str = "This invitation has expired or has already been used.";

struct Invite {
    role: Role,
    note: String,
    expires: u64,
    used_by: Option<u64>,
    /// Someone is in the middle of accepting it.
    claimed: bool,
}
shared::stored!(struct Invite { role, note, expires, used_by, claimed });

/// What a request to accounts was for.
enum Waiting {
    Accept { request: u64, invite: String },
    SignUp { request: u64 },
}
shared::stored!(enum Waiting { Accept { request, invite }, SignUp { request } });

#[derive(Default)]
pub struct State {
    /// Hash of a code -> the invitation. The codes themselves are never kept.
    invites: BTreeMap<String, Invite>,
    question: String,
    answer: String,
    last_request: u64,
    waiting: BTreeMap<u64, Waiting>,
}
shared::stored!(struct State { invites, question, answer, last_request, waiting });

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
                    vec![Out::RequestsReply(PeopleReply { id: request, result: done.result.map(PeopleAnswer::Account) })]
                }
                Some(Waiting::SignUp { request }) => {
                    let result = done.result.map(PeopleAnswer::Account).map_err(|why| if why.contains("taken") { "There's already an account with that email address. Sign in instead.".to_string() } else { why });
                    vec![Out::RequestsReply(PeopleReply { id: request, result })]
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
        JoinOp::Accept { code, username, name, password } => match usable(&state, &code, now) {
            None => Err(SPENT.to_string()),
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
        JoinOp::SignUp { email, name, password, answer } => {
            let email = email.trim().to_lowercase();
            if state.answer.is_empty() {
                Err("Sign-up isn't open. Ask for an invitation instead.".to_string())
            } else if word_count(&answer) > ANSWER_WORDS {
                Err("Please give just the answer, in a few words.".to_string())
            } else if !answer_matches(&answer, &state.answer) {
                Err("That isn't the answer to the question. Ask someone at church if you're not sure.".to_string())
            } else if !is_email(&email) {
                Err("Please give your email address.".to_string())
            } else {
                let ask = ask_accounts(&mut state, Waiting::SignUp { request: req.id }, now, email, name, password, Role::Friend, Status::Trial);
                return (state, vec![ask]);
            }
        }
        JoinOp::Question => Ok(PeopleAnswer::Pair(if state.question.is_empty() { DEFAULT_QUESTION.to_string() } else { state.question.clone() }, state.answer.clone())),
        JoinOp::SetQuestion { question, answer } => {
            state.question = question;
            state.answer = answer;
            Ok(PeopleAnswer::Done)
        }
    };
    (state, vec![Out::RequestsReply(PeopleReply { id: req.id, result })])
}

/// For tests: whether any stored key is the code itself.
pub fn keeps_code(state: &State, code: &str) -> bool {
    state.invites.keys().any(|k| k == code || *k == plain_code(code))
}
