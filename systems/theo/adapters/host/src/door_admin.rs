//! The door's addresses for the owner's pages: people, settings, sign-up and the log of sign-ins.
//!
//! The messages behind these carry no reader, so that only the owner may send them is decided
//! here, once, before any of them is made.

use crate::core::{Theo, random};
use crate::door::moment;
use crate::http::{Asked, Out, ok, refused, theo_refused};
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
fn usage(theo: &Arc<Theo>, op: UsageOp) -> Result<PeopleAnswer, Out> {
    people(theo, |id, now| RootIn::UsageRequests(UsageRequest { id, now, op }))
}
fn account(theo: &Arc<Theo>, op: AccountOp, random: Vec<u8>) -> Result<PeopleAnswer, Out> {
    people(theo, |id, now| RootIn::AccountRequests(AccountRequest { id, now, random, op }))
}
fn site(theo: &Arc<Theo>, op: SiteOp) -> Result<PeopleAnswer, Out> {
    people(theo, |id, now| RootIn::SettingsRequests(SiteRequest { id, now, op }))
}
fn joining(theo: &Arc<Theo>, op: JoinOp) -> Result<PeopleAnswer, Out> {
    people(theo, |id, now| RootIn::JoiningRequests(JoinRequest { id, now, random: vec![], op }))
}

/// The parts that keep a limit the owner sets, in the order the original's settings page lists
/// the limits. Each limit is kept by the part that enforces it; the door only asks each part for
/// its own and lays them out.
#[derive(Clone, Copy, PartialEq)]
enum Keeper { Usage, Finder, Explanations, Summaries, Site, Questions }
const KEEPERS: [Keeper; 6] = [Keeper::Usage, Keeper::Finder, Keeper::Explanations, Keeper::Summaries, Keeper::Site, Keeper::Questions];

fn other(theo: &Arc<Theo>, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Answer, Out> {
    theo.other(make).map_err(theo_refused)
}

impl Keeper {
    /// The limits this part keeps, as they stand.
    fn limits(self, theo: &Arc<Theo>, reader: &Reader) -> Result<Vec<LimitValue>, Out> {
        let r = reader.clone();
        let one = |answer: Answer| match answer { Answer::Limit(l) => Ok(vec![l]), _ => Err(wrong()) };
        match self {
            Keeper::Usage => match usage(theo, UsageOp::Limits)? { PeopleAnswer::Limits(all) => Ok(all), _ => Err(wrong()) },
            Keeper::Site => match site(theo, SiteOp::Limits)? { PeopleAnswer::Limits(all) => Ok(all), _ => Err(wrong()) },
            Keeper::Finder => one(other(theo, |id, now| RootIn::FinderRequests(FindPassageRequest { id, now, reader: r, op: FindPassageOp::DailyLimit }))?),
            Keeper::Explanations => one(other(theo, |id, now| RootIn::ExplanationRequests(ExplanationRequest { id, now, reader: r, op: ExplanationOp::DailyLimit }))?),
            Keeper::Summaries => one(other(theo, |id, now| RootIn::ChapterSummaryRequests(ChapterSummaryRequest { id, now, reader: r, op: ChapterSummaryOp::DailyLimit }))?),
            Keeper::Questions => one(other(theo, |id, now| RootIn::AskRequests(AskRequest { id, now, reader: r, op: AskOp::AnswersAtOnce }))?),
        }
    }
    /// Give this part new values for its limits; it checks them and refuses in its own words.
    fn set(self, theo: &Arc<Theo>, reader: &Reader, values: Vec<(String, i64)>) -> Result<(), Out> {
        let r = reader.clone();
        let value = values.first().map_or(0, |(_, v)| *v);
        match self {
            Keeper::Usage => usage(theo, UsageOp::SetLimits(values)).map(drop),
            Keeper::Site => site(theo, SiteOp::SetLimits(values)).map(drop),
            Keeper::Finder => other(theo, |id, now| RootIn::FinderRequests(FindPassageRequest { id, now, reader: r, op: FindPassageOp::SetDailyLimit(value) })).map(drop),
            Keeper::Explanations => other(theo, |id, now| RootIn::ExplanationRequests(ExplanationRequest { id, now, reader: r, op: ExplanationOp::SetDailyLimit(value) })).map(drop),
            Keeper::Summaries => other(theo, |id, now| RootIn::ChapterSummaryRequests(ChapterSummaryRequest { id, now, reader: r, op: ChapterSummaryOp::SetDailyLimit(value) })).map(drop),
            Keeper::Questions => other(theo, |id, now| RootIn::AskRequests(AskRequest { id, now, reader: r, op: AskOp::SetAnswersAtOnce(value) })).map(drop),
        }
    }
}

/// Every limit the owner sets, each with the part that keeps it, in the original's order.
fn limits(theo: &Arc<Theo>, reader: &Reader) -> Result<Vec<(Keeper, LimitValue)>, Out> {
    let mut all = Vec::new();
    for keeper in KEEPERS {
        all.extend(keeper.limits(theo, reader)?.into_iter().map(|l| (keeper, l)));
    }
    Ok(all)
}

/// The short name the original's pages know a kind of sign-in event by.
fn kind_name(kind: EventKind) -> &'static str {
    match kind { EventKind::SignUp => "signup", EventKind::SignUpFailed => "signup_failed", EventKind::LoginFailed => "login_failed", EventKind::InviteFailed => "invite_failed", EventKind::Blocked => "blocked" }
}

fn settings(theo: &Arc<Theo>, reader: &Reader) -> Result<Out, Out> {
    let limits: Vec<LimitValue> = limits(theo, reader)?.into_iter().map(|(_, l)| l).collect();
    let url = match site(theo, SiteOp::SiteUrl)? { PeopleAnswer::Text(url) => url, _ => String::new() };
    Ok(ok(json!({
        "limits": limits.iter().map(|l| json!({ "key": l.key, "label": l.label, "help": l.help, "value": l.value, "default": l.default, "min": l.min, "max": l.max })).collect::<Vec<_>>(),
        "site_url": url,
    })))
}

fn signup(theo: &Arc<Theo>) -> Result<Out, Out> {
    match joining(theo, JoinOp::Question)? {
        PeopleAnswer::Pair(question, answer) => Ok(ok(json!({ "open": !answer.is_empty(), "question": question, "answer": answer }))),
        _ => Err(wrong()),
    }
}

pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], reader: &Reader, get: bool, post: bool, put: bool) -> Result<Out, Out> {
    // The owner's pages that cut across Theo's parts are answered in door_owner. Who may see
    // those is decided by the parts themselves, so they come before the check below.
    if let Some(out) = crate::door_owner::answer(theo, asked, path, reader, get, post, put) {
        return out;
    }
    if !reader.owner {
        return Err(refused(403, "Only the owner can do that."));
    }
    match path {
        ["people"] if get => {
            let trial = match usage(theo, UsageOp::Limit("trial_questions".into()))? { PeopleAnswer::Number(n) => n, _ => 0 };
            let default_limit = match usage(theo, UsageOp::Limit("daily_questions".into())) { Ok(PeopleAnswer::Number(n)) => json!(n), _ => Value::Null };
            // Each person with their questions and what they have cost over the last 30 days. Usage
            // puts the two together inside Theo; the door only lays the answer out.
            let table = match usage(theo, UsageOp::Roster { reader: reader.clone(), days: 30 })? { PeopleAnswer::Roster(table) => table, _ => return Err(wrong()) };
            Ok(ok(json!({
                "trial_questions": trial,
                "people": table.iter().map(|line| { let (p, a) = (&line.person, &line.person.account); json!({
                    "id": a.id, "username": a.username, "name": a.name, "role": if a.is_owner() { "owner" } else { "friend" }, "status": if a.status == Status::Trial { "trial" } else { "approved" },
                    "disabled": a.disabled, "abroad": a.abroad, "created": moment(a.created), "last_seen": a.last_seen.map(moment), "daily_limit": a.own_limit, "default_limit": default_limit,
                    "today": p.today, "total": p.total, "cost_30d": line.cost_micros as f64 / 1e6, "waiting": p.waiting,
                }) }).collect::<Vec<_>>(),
            })))
        }
        ["people", user] if post => {
            let user: u64 = user.parse().map_err(|_| refused(404, "No such person."))?;
            // One change, checked whole by accounts, which also keeps the owner from disabling or
            // demoting their own account.
            let body = &asked.body;
            let change = AccountChange {
                approved: body["approved"].as_bool(),
                disabled: body["disabled"].as_bool(),
                abroad: body["abroad"].as_bool(),
                limit: if body["default_limit"].as_bool() == Some(true) { Some(None) } else { body["limit"].as_i64().map(Some) },
            };
            account(theo, AccountOp::Change { by: reader.id, user, change }, vec![])?;
            Ok(ok(json!({ "ok": true })))
        }
        // A new password is made for the person and shown to the owner once, to pass on.
        ["people", user, "password"] if post => {
            let user: u64 = user.parse().map_err(|_| refused(404, "No such person."))?;
            let username = match account(theo, AccountOp::UsernameOf { user }, vec![])? { PeopleAnswer::Text(name) => name, _ => return Err(wrong()) };
            let password = match account(theo, AccountOp::NewPassword, random(16))? { PeopleAnswer::Text(password) => password, _ => return Err(wrong()) };
            account(theo, AccountOp::SetPassword { username, password: password.clone() }, random(32))?;
            Ok(ok(json!({ "password": password })))
        }
        ["events"] if get => {
            // As the original: the days asked for are given back as asked, and the list goes back
            // at most as far as events are kept (90 days), 200 at most.
            let asked_days: i64 = match asked.param("days") { Some(d) => d.parse().map_err(|_| refused(422, "The number of days is a whole number."))?, None => 30 };
            let days = asked_days.clamp(1, 90) as u64;
            match people(theo, |id, now| RootIn::LogRequests(LogRequest { id, now, op: LogOp::Events { days, most: 200 } }))? {
                // Each address with the country it is in ("" if not known), and the day the table of
                // countries was put in place (none: there is none, so no country is checked).
                PeopleAnswer::Events(events) => Ok(ok(json!({
                    "days": asked_days, "countries": crate::countries::updated(),
                    "events": events.iter().map(|e| json!({ "at": moment(e.at), "kind": kind_name(e.kind), "label": e.kind.label(), "address": e.address, "who": e.who, "detail": e.detail, "country": crate::countries::of(&e.address) })).collect::<Vec<_>>(),
                }))),
                _ => Err(wrong()),
            }
        }
        ["settings"] if get => settings(theo, reader),
        ["settings"] if put => {
            if let Some(wanted) = asked.body["limits"].as_object() {
                // Each limit goes to the part that keeps it. One no part keeps goes to the site
                // part, which keeps what belongs to no single part and refuses it in the original's
                // words; it is asked first, so such a refusal changes nothing.
                let kept = limits(theo, reader)?;
                let keeper_of = |key: &str| kept.iter().find(|(_, l)| l.key == key).map(|(k, _)| *k);
                let unknown: Vec<(String, i64)> = wanted.iter().filter(|(key, _)| keeper_of(key).is_none()).map(|(key, v)| (key.clone(), v.as_i64().unwrap_or(0))).collect();
                if !unknown.is_empty() {
                    site(theo, SiteOp::SetLimits(unknown))?;
                }
                for keeper in KEEPERS {
                    let values: Vec<(String, i64)> = wanted.iter().filter(|(key, _)| keeper_of(key) == Some(keeper)).filter_map(|(key, value)| Some((key.clone(), value.as_i64()?))).collect();
                    if values.is_empty() {
                        continue;
                    }
                    // The study aids and answers at once keep one limit each.
                    if matches!(keeper, Keeper::Usage | Keeper::Site) {
                        keeper.set(theo, reader, values)?;
                    } else {
                        for one in values {
                            keeper.set(theo, reader, vec![one])?;
                        }
                    }
                }
            }
            if let Some(url) = asked.body["site_url"].as_str() {
                site(theo, SiteOp::SetSetting("site_url".into(), url.trim().to_string()))?;
            }
            settings(theo, reader)
        }
        ["signup"] if get => signup(theo),
        ["signup"] if put => {
            joining(theo, JoinOp::SetQuestion { question: asked.text("question"), answer: asked.text("answer") })?;
            signup(theo)
        }
        _ => Err(crate::http::no_such_address(get)),
    }
}
