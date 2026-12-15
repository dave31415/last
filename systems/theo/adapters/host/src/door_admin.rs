//! The door's addresses for the owner's pages: people, settings, sign-up and the log of sign-ins.
//!
//! The messages behind these carry no reader, so that only the owner may send them is decided
//! here, once, before any of them is made.

use crate::core::{Theo, random};
use crate::door::moment;
use crate::http::{Asked, Out, ok, refused};
use serde_json::{Value, json};
use shared::*;
use std::sync::Arc;
use system::RootIn;

fn people(theo: &Arc<Theo>, make: impl FnOnce(u64, u64) -> RootIn) -> Result<PeopleAnswer, Out> {
    theo.people(make).map_err(|why| refused(400, why))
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

fn everyone(theo: &Arc<Theo>) -> Result<Vec<Person>, Out> {
    match usage(theo, UsageOp::People)? { PeopleAnswer::People(all) => Ok(all), _ => Err(wrong()) }
}

/// The limits the owner sets: those on questions (kept by the usage part), then those on
/// sign-ups and on answers at once (kept by the site part).
fn limits(theo: &Arc<Theo>) -> Result<(Vec<LimitValue>, Vec<LimitValue>), Out> {
    match (usage(theo, UsageOp::Limits)?, site(theo, SiteOp::Limits)?) {
        (PeopleAnswer::Limits(questions), PeopleAnswer::Limits(others)) => Ok((questions, others)),
        _ => Err(wrong()),
    }
}

fn settings(theo: &Arc<Theo>) -> Result<Out, Out> {
    let (mut limits, others) = limits(theo)?;
    limits.extend(others);
    let url = match site(theo, SiteOp::SiteUrl)? { PeopleAnswer::Text(url) => url, _ => String::new() };
    Ok(ok(json!({
        "limits": limits.iter().map(|l| json!({ "key": l.key, "label": l.label, "help": "", "value": l.value, "default": l.default, "min": l.min, "max": l.max })).collect::<Vec<_>>(),
        "site_url": url,
    })))
}

fn signup(theo: &Arc<Theo>) -> Result<Out, Out> {
    match joining(theo, JoinOp::Question)? {
        PeopleAnswer::Pair(question, answer) => Ok(ok(json!({ "open": !answer.is_empty(), "question": question, "answer": answer }))),
        _ => Err(wrong()),
    }
}

/// What waits for the owner. Theo counts the people waiting to be approved; what the owner has
/// already looked at is not kept yet, so nothing else is counted.
fn attention(theo: &Arc<Theo>) -> Result<Out, Out> {
    let waiting = everyone(theo)?.iter().filter(|p| p.waiting).count();
    Ok(ok(json!({ "waiting": waiting, "feedback": 0, "answers": 0, "signins": 0, "signups": 0, "total": waiting, "seen": { "answers": "", "signins": "", "signups": "" } })))
}

pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], reader: &Reader, get: bool, post: bool, put: bool) -> Result<Out, Out> {
    if !reader.owner {
        return Err(refused(403, "Only the owner can do that."));
    }
    match path {
        ["attention"] if get => attention(theo),
        ["seen"] if post => attention(theo),
        ["people"] if get => {
            let trial = match usage(theo, UsageOp::Limit("trial_questions".into()))? { PeopleAnswer::Number(n) => n, _ => 0 };
            let default_limit = match usage(theo, UsageOp::Limit("daily_questions".into())) { Ok(PeopleAnswer::Number(n)) => json!(n), _ => Value::Null };
            // What each person's questions cost over the last 30 days.
            let asking = reader.clone();
            let costs = match people(theo, |id, now| RootIn::CostRequests(CostRequest { id, now, reader: asking, op: CostOp::Totals { days: 30 } })) { Ok(PeopleAnswer::Costs(lines)) => lines, _ => Vec::new() };
            let all = everyone(theo)?;
            Ok(ok(json!({
                "trial_questions": trial,
                "people": all.iter().map(|p| { let a = &p.account; json!({
                    "id": a.id, "username": a.username, "name": a.name, "role": if a.is_owner() { "owner" } else { "friend" }, "status": if a.status == Status::Trial { "trial" } else { "approved" },
                    "disabled": a.disabled, "abroad": a.abroad, "created": moment(a.created), "last_seen": a.last_seen.map(moment), "daily_limit": a.own_limit, "default_limit": default_limit,
                    "today": p.today, "total": p.total, "cost_30d": costs.iter().filter(|l| l.reader == Some(a.id)).map(|l| l.cost_micros).sum::<u64>() as f64 / 1e6, "waiting": p.waiting,
                }) }).collect::<Vec<_>>(),
            })))
        }
        ["people", user] if post => {
            let user: u64 = user.parse().map_err(|_| refused(404, "No such person."))?;
            let change = &asked.body;
            if let Some(approved) = change["approved"].as_bool() {
                account(theo, AccountOp::SetStatus { user, status: if approved { Status::Approved } else { Status::Trial } }, vec![])?;
            }
            if let Some(disabled) = change["disabled"].as_bool() {
                let username = match account(theo, AccountOp::UsernameOf { user }, vec![])? { PeopleAnswer::Text(name) => name, _ => return Err(wrong()) };
                account(theo, AccountOp::SetDisabled { username, disabled }, vec![])?;
            }
            if let Some(allowed) = change["abroad"].as_bool() {
                account(theo, AccountOp::SetAbroad { user, allowed }, vec![])?;
            }
            if change["default_limit"].as_bool() == Some(true) {
                account(theo, AccountOp::SetLimit { user, limit: None }, vec![])?;
            } else if let Some(limit) = change["limit"].as_i64() {
                account(theo, AccountOp::SetLimit { user, limit: Some(limit) }, vec![])?;
            }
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
            let days = asked.param("days").and_then(|d| d.parse().ok()).unwrap_or(30u64).clamp(1, 365);
            match people(theo, |id, now| RootIn::LogRequests(LogRequest { id, now, op: LogOp::Events { days, most: 500 } }))? {
                PeopleAnswer::Events(events) => Ok(ok(json!({
                    "days": days, "countries": null,
                    "events": events.iter().map(|e| json!({ "at": moment(e.at), "kind": e.kind.label(), "label": e.kind.label(), "address": e.address, "who": e.who, "detail": e.detail, "country": null })).collect::<Vec<_>>(),
                }))),
                _ => Err(wrong()),
            }
        }
        ["settings"] if get => settings(theo),
        ["settings"] if put => {
            if let Some(wanted) = asked.body["limits"].as_object() {
                // Each limit goes to the part that keeps it.
                let (questions, others) = limits(theo)?;
                let of = |kept: &[LimitValue]| wanted.iter().filter(|(key, _)| kept.iter().any(|l| l.key == **key)).filter_map(|(key, value)| Some((key.clone(), value.as_i64()?))).collect::<Vec<_>>();
                let (for_usage, for_site) = (of(&questions), of(&others));
                if !for_usage.is_empty() {
                    usage(theo, UsageOp::SetLimits(for_usage))?;
                }
                if !for_site.is_empty() {
                    site(theo, SiteOp::SetLimits(for_site))?;
                }
            }
            if let Some(url) = asked.body["site_url"].as_str() {
                site(theo, SiteOp::SetSetting("site_url".into(), url.trim().to_string()))?;
            }
            settings(theo)
        }
        ["signup"] if get => signup(theo),
        ["signup"] if put => {
            joining(theo, JoinOp::SetQuestion { question: asked.text("question"), answer: asked.text("answer") })?;
            signup(theo)
        }
        _ => Err(refused(501, "This part of Theo is not in the new version yet.")),
    }
}
