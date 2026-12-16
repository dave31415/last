//! The door's addresses for getting in: signing in, signing up, opening and accepting an
//! invitation, making one (the owner), and who is signed in.
//!
//! Who may get in, from where, and how many may sign up in a day are decided inside Theo
//! (`readers/membership`). The door adds two facts to each try, the address it came from and that
//! address's country (`countries.rs` finds it), and passes on what Theo answers: the account, or a
//! refusal with the sentence for the person, the reason for the owner's list, and whether it
//! counts as a failed try. Writing that reason into the list (`readers/log`) is the door's errand.

use crate::core::{Theo, random};
use crate::door_guard::{attempt, not_a_failure};
use crate::http::{Asked, COOKIE, Out, ok, refused, theo_refused};
use serde_json::{Value, json};
use shared::*;
use std::sync::Arc;
use system::RootIn;

fn people(theo: &Arc<Theo>, make: impl FnOnce(u64, u64) -> RootIn) -> Result<PeopleAnswer, Out> {
    theo.people(make).map_err(theo_refused)
}
fn wrong() -> Out {
    refused(500, "Theo gave the wrong kind of reply.")
}

/// The browser's cookie for a sign-in token: for as long as a sign-in lasts (30 days), and only
/// over HTTPS when the request came that way.
fn cookie(asked: &Asked, token: &str) -> String {
    let secure = if asked.scheme == "https" { "; Secure" } else { "" };
    format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000{secure}")
}

/// Begin a session for an account that has just proved who it is, and hand the browser its token.
pub fn sign_in(theo: &Arc<Theo>, asked: &Asked, account: &Account) -> Out {
    match people(theo, |id, now| RootIn::SessionRequests(SessionRequest { id, now, random: random(32), op: SessionOp::SignIn { user: account.id } })) {
        Ok(PeopleAnswer::Text(token)) => Out::Json { status: 200, body: crate::door::me(theo, account), cookie: Some(cookie(asked, &token)) },
        Ok(_) => wrong(),
        Err(out) => out,
    }
}

/// Who is signed in. The cookie is given again, as the sign-in itself was just made to last
/// another 30 days (`readers/membership/sessions`).
pub fn me(theo: &Arc<Theo>, asked: &Asked, account: &Account) -> Out {
    let cookie = asked.token.as_deref().filter(|t| !t.is_empty()).map(|token| cookie(asked, token));
    Out::Json { status: 200, body: crate::door::me(theo, account), cookie }
}

/// A way in refused: its reason goes into the owner's list, a try that was no guess is taken
/// back, and the person is told the sentence.
fn refuse(theo: &Arc<Theo>, asked: &Asked, who: &str, r: Refusal, status: u16) -> Out {
    if let Some((kind, detail)) = r.noted {
        let (address, who) = (asked.address.clone(), who.to_string());
        let _ = theo.people(|id, now| RootIn::LogRequests(LogRequest { id, now, op: LogOp::Record { kind, address, who, detail } }));
    }
    if !r.failed_try {
        not_a_failure(theo, asked, "");
    }
    refused(status, r.why)
}

/// The addresses for someone not yet signed in; none if the path is not one of them.
pub fn before(theo: &Arc<Theo>, asked: &Asked, path: &[&str], get: bool, post: bool) -> Option<Result<Out, Out>> {
    let country = || crate::countries::of(&asked.address);
    let answered = match path {
        ["login"] if post => (|| {
            let username = asked.text("username");
            attempt(theo, asked, &username, &username)?;
            let op = AccountOp::SignInFrom { username: username.clone(), password: asked.text("password"), country: country() };
            match people(theo, |id, now| RootIn::AccountRequests(AccountRequest { id, now, random: vec![], op }))? {
                PeopleAnswer::Account(account) => {
                    not_a_failure(theo, asked, &username);
                    Ok(sign_in(theo, asked, &account))
                }
                PeopleAnswer::Refused(r) => Err(refuse(theo, asked, &username, r, 401)),
                _ => Err(wrong()),
            }
        })(),
        ["signup"] if get => (|| {
            let (question, open) = match people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: vec![], op: JoinOp::Question }))? {
                PeopleAnswer::Pair(question, answer) => (question, !answer.is_empty()),
                _ => return Err(wrong()),
            };
            let trial = match people(theo, |id, now| RootIn::UsageRequests(UsageRequest { id, now, op: UsageOp::Limit("trial_questions".into()) }))? {
                PeopleAnswer::Number(n) => n,
                _ => return Err(wrong()),
            };
            Ok(ok(json!({ "open": open, "question": question, "trial": trial })))
        })(),
        ["signup"] if post => (|| {
            let (email, name) = (asked.text("email"), asked.text("name"));
            // How the owner's list names someone signing up.
            let who = format!("{} <{}>", name.split_whitespace().collect::<Vec<_>>().join(" "), email.trim());
            attempt(theo, asked, &who, "")?;
            let op = JoinOp::SignUp { email, name, password: asked.text("password"), answer: asked.text("answer"), address: asked.address.clone(), country: country() };
            match people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: random(32), op }))? {
                PeopleAnswer::Account(account) => {
                    not_a_failure(theo, asked, "");
                    let (address, who) = (asked.address.clone(), who.clone());
                    let _ = theo.people(|id, now| RootIn::LogRequests(LogRequest { id, now, op: LogOp::Record { kind: EventKind::SignUp, address, who, detail: String::new() } }));
                    Ok(sign_in(theo, asked, &account))
                }
                PeopleAnswer::Refused(r) => { let status = crate::status::of(&r.why); Err(refuse(theo, asked, &who, r, status)) }
                _ => Err(wrong()),
            }
        })(),
        ["invitations", code] if get => (|| {
            attempt(theo, asked, "", "")?;
            let op = JoinOp::Check { code: code.to_string(), country: country() };
            match people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: vec![], op }))? {
                PeopleAnswer::Invitation(Some(_)) => {
                    not_a_failure(theo, asked, "");
                    Ok(ok(json!({ "ok": true })))
                }
                // A code that cannot be used is not there (404); any other refusal is a plain 400.
                PeopleAnswer::Refused(r) => {
                    let status = if r.why.starts_with("This invitation has expired") { 404 } else { 400 };
                    Err(refuse(theo, asked, "", r, status))
                }
                _ => Err(wrong()),
            }
        })(),
        ["invitations", code] if post => (|| {
            attempt(theo, asked, "", "")?;
            let username = asked.text("username");
            let op = JoinOp::Accept { code: code.to_string(), username: username.clone(), name: asked.text("name"), password: asked.text("password"), country: country() };
            match people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: random(32), op }))? {
                PeopleAnswer::Account(account) => {
                    not_a_failure(theo, asked, "");
                    Ok(sign_in(theo, asked, &account))
                }
                PeopleAnswer::Refused(r) => { let status = crate::status::of(&r.why); Err(refuse(theo, asked, &username, r, status)) }
                _ => Err(wrong()),
            }
        })(),
        _ => return None,
    };
    Some(answered)
}

/// A text as Python's `repr` shows it, as in the original's refusal of an unknown role.
fn repr(text: &str) -> String {
    if text.contains('\'') && !text.contains('"') { format!("\"{text}\"") } else { format!("'{}'", text.replace('\'', "\\'")) }
}

/// The owner makes an invitation: its link (from the site's address, or else the address the
/// request came to), its path, how many days it lasts, and what the person may ask in a day.
pub fn new_invitation(theo: &Arc<Theo>, asked: &Asked) -> Result<Out, Out> {
    let role = match &asked.body["role"] {
        Value::Null => Role::Friend,
        Value::String(r) if r == "friend" => Role::Friend,
        Value::String(r) if r == "owner" => Role::Owner,
        Value::String(r) => return Err(refused(400, format!("Unknown role {}", repr(r)))),
        _ => return Err(refused(422, "The role is a word: friend or owner.")),
    };
    let note = asked.text("note");
    let code = match people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: random(32), op: JoinOp::Invite { role, note, days: None } }))? {
        PeopleAnswer::Text(code) => code,
        _ => return Err(wrong()),
    };
    let base = match people(theo, |id, now| RootIn::SettingsRequests(SiteRequest { id, now, op: SiteOp::SiteUrl }))? {
        PeopleAnswer::Text(url) if !url.is_empty() => url,
        _ if asked.host.is_empty() => String::new(),
        _ => format!("{}://{}", asked.scheme, asked.host),
    };
    // What the person may ask in a day: an owner has no limit.
    let daily = match role {
        Role::Owner => Value::Null,
        Role::Friend => match people(theo, |id, now| RootIn::UsageRequests(UsageRequest { id, now, op: UsageOp::Limit("daily_questions".into()) }))? {
            PeopleAnswer::Number(n) => json!(n),
            _ => return Err(wrong()),
        },
    };
    let code_for = code.clone();
    let days = match people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: vec![], op: JoinOp::Invitation { code: code_for } }))? {
        PeopleAnswer::Invitation(Some(info)) => info.expires.saturating_sub(crate::core::now_ms() / 1000).div_ceil(86_400),
        _ => return Err(wrong()),
    };
    Ok(ok(json!({ "link": format!("{}/join/{code}", base.trim_end_matches('/')), "path": format!("/join/{code}"), "days": days, "daily_questions": daily })))
}
