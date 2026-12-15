//! The door's addresses for the owner's pages that cut across Theo's parts: what is waiting, who
//! is here now, how answers ended, feedback, public links and costs. Also a reader's own usage.
//!
//! Nothing is put together here and nobody is refused here. Each address is one request to the
//! part that answers for the page, made in the name of whoever is signed in; that part asks the
//! others inside Theo, and the parts that own the facts refuse anyone but the owner. The door
//! lays the one reply out as the pages read it, and turns a refusal into its status.

use crate::core::Theo;
use crate::door::{day, moment, quota_json};
use crate::http::{Asked, Out, ok, refused};
use serde_json::{Value, json};
use shared::*;
use std::sync::Arc;
use system::RootIn;

const OWNER_ONLY: &str = "Only the owner can do that.";

/// A refusal from a part, with the status the original gives for that sentence.
fn refusal(why: String) -> Out {
    let status = match why.as_str() {
        OWNER_ONLY => 403,
        "No such public link." | "No such feedback." => 404,
        _ => 400,
    };
    refused(status, why)
}
fn wrong() -> Out {
    refused(500, "Theo gave the wrong kind of reply.")
}
fn usage(theo: &Arc<Theo>, op: UsageOp) -> Result<PeopleAnswer, Out> {
    theo.people(|id, now| RootIn::UsageRequests(UsageRequest { id, now, op })).map_err(refusal)
}
fn overview(theo: &Arc<Theo>, reader: &Reader, op: OverviewOp) -> Result<PeopleAnswer, Out> {
    let reader = reader.clone();
    theo.people(|id, now| RootIn::OverviewRequests(OverviewRequest { id, now, reader, op })).map_err(refusal)
}
fn feedback(theo: &Arc<Theo>, reader: &Reader, op: FeedbackOp) -> Result<Answer, Out> {
    let reader = reader.clone();
    theo.other(|id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name: String::new(), username: String::new(), op })).map_err(refusal)
}
fn days(asked: &Asked, usual: u32, most: u32) -> u32 {
    asked.param("days").and_then(|d| d.parse().ok()).unwrap_or(usual).clamp(1, most)
}
fn dollars(micros: u64) -> f64 {
    micros as f64 / 1e6
}
fn seconds(ms: u64) -> f64 {
    ms as f64 / 1e3
}
fn text_or_null(text: &str) -> Value {
    if text.is_empty() { Value::Null } else { json!(text) }
}

// ---------------------------------------------------------------- what is waiting

fn attention_of(a: &AttentionReport) -> Value {
    let seen = |at: Option<u64>| at.map(moment).unwrap_or_default();
    json!({
        "waiting": a.waiting, "feedback": a.feedback, "answers": a.answers, "signins": a.signins, "signups": a.signups, "total": a.total(),
        "seen": { "answers": seen(a.seen_answers), "signins": seen(a.seen_signins), "signups": seen(a.seen_signups) },
    })
}

/// What is waiting for the owner, for the count on the Admin button. None for anyone else.
pub fn attention_json(theo: &Arc<Theo>, reader: &Reader) -> Option<Value> {
    match overview(theo, reader, OverviewOp::Attention) {
        Ok(PeopleAnswer::Attention(a)) => {
            let mut counts = attention_of(&a);
            counts.as_object_mut()?.remove("seen");
            Some(counts)
        }
        _ => None,
    }
}

fn attention(theo: &Arc<Theo>, reader: &Reader, op: OverviewOp) -> Result<Out, Out> {
    match overview(theo, reader, op)? {
        PeopleAnswer::Attention(a) => Ok(ok(attention_of(&a))),
        _ => Err(wrong()),
    }
}

// ---------------------------------------------------------------- who is here now

fn right_now(theo: &Arc<Theo>, reader: &Reader) -> Result<Out, Out> {
    let PeopleAnswer::HappeningNow(now) = overview(theo, reader, OverviewOp::HappeningNow)? else { return Err(wrong()) };
    Ok(ok(json!({
        "answering": now.answering.iter().map(|a| json!({ "name": a.name, "question": a.question, "seconds": a.seconds })).collect::<Vec<_>>(),
        "open": now.open.iter().map(|o| json!({ "name": o.name, "idle_seconds": o.idle_seconds, "questions": o.questions, "asleep": o.asleep })).collect::<Vec<_>>(),
        "recent": now.recent.iter().map(|p| json!({ "id": p.account.id, "username": p.account.username, "name": p.account.name, "last_seen": p.account.last_seen.map(moment), "questions": p.questions })).collect::<Vec<_>>(),
    })))
}

// ---------------------------------------------------------------- how answers ended

fn answers(theo: &Arc<Theo>, reader: &Reader, days: u32) -> Result<Out, Out> {
    let PeopleAnswer::AnswerReport(report) = usage(theo, UsageOp::Answers { reader: reader.clone(), days })? else { return Err(wrong()) };
    // Only the endings that happened are named, as the original's count by outcome does.
    let mut counts = serde_json::Map::new();
    for (name, n) in [("ok", report.counts.finished), ("error", report.counts.failed), ("stopped", report.counts.stopped), ("empty", report.counts.empty)] {
        if n > 0 {
            counts.insert(name.into(), json!(n));
        }
    }
    let problems: Vec<Value> = (report.problems.iter())
        .map(|p| {
            let (outcome, what, error) = match &p.outcome {
                Outcome::Failed(why) => ("error", "Error", json!(why)),
                Outcome::Empty => ("empty", "No answer written", Value::Null),
                Outcome::Stopped => ("stopped", "Stopped", Value::Null),
                Outcome::Finished => ("ok", "Answered", Value::Null),
            };
            let kind = CostKind::asked(p.kind);
            // Theo keeps every answer that ends, so none is "not saved", and the AI program's own
            // name for a chat is not known inside Theo.
            json!({ "at": moment(p.at), "user_id": p.reader, "who": p.who, "kind": kind.name(), "label": kind.label(), "outcome": outcome, "what": what, "error": error, "session": null, "saved": null, "total": seconds(p.total_ms) })
        })
        .collect();
    Ok(ok(json!({ "days": report.days, "counts": counts, "unsaved": 0, "problems": problems })))
}

// ---------------------------------------------------------------- feedback

fn feedback_kind(kind: FeedbackKind) -> &'static str {
    match kind { FeedbackKind::Suggestion => "suggestion", FeedbackKind::Feature => "feature", FeedbackKind::Problem => "problem", FeedbackKind::Content => "content", FeedbackKind::Other => "other", FeedbackKind::Answer => "answer" }
}

fn all_feedback(theo: &Arc<Theo>, reader: &Reader, days: u32) -> Result<Out, Out> {
    let Answer::Feedback(FeedbackAnswer::Entries(entries)) = feedback(theo, reader, FeedbackOp::All { days: Some(days), open_only: false })? else { return Err(wrong()) };
    let items: Vec<Value> = (entries.iter())
        .map(|e| json!({
            "id": e.entry, "at": moment(e.at), "kind": feedback_kind(e.kind), "rating": e.rating.map(|r| r.to_string()), "text": e.text,
            "question": text_or_null(&e.question), "answer": text_or_null(&e.answer), "conversation": e.conversation, "done": e.dealt_with,
            "name": text_or_null(&e.name), "username": text_or_null(&e.username),
        }))
        .collect();
    Ok(ok(json!({ "items": items, "open": entries.iter().filter(|e| !e.dealt_with).count() })))
}

// ---------------------------------------------------------------- public links

fn public_links(theo: &Arc<Theo>, reader: &Reader) -> Result<Out, Out> {
    let PeopleAnswer::PublicLinks(links) = overview(theo, reader, OverviewOp::PublicLinks)? else { return Err(wrong()) };
    let pages: Vec<Value> = (links.iter())
        .map(|l| json!({
            "key": l.key, "question": l.title, "questions": l.questions, "last": l.last, "created": moment(l.made), "views": l.views, "user_id": l.maker, "name": l.name,
            "featured": l.example,
            // The original gives when the conversation was deleted. Theo does not keep when; the
            // pages only ask whether, so they are given the plain word.
            "deleted": if l.deleted { json!("deleted") } else { Value::Null },
        }))
        .collect();
    Ok(ok(json!({ "pages": pages })))
}

// ---------------------------------------------------------------- costs

/// A sum as the pages read it. Theo's agent gives a price for each answer and no count of
/// tokens, so the token figures the original shows are always nothing here.
fn sum_json(sum: &CostSum) -> Value {
    json!({ "calls": sum.count, "cost": dollars(sum.cost_micros), "input": 0, "cache_write": 0, "cache_read": 0, "output": 0, "cached": 0, "unpriced": sum.unpriced })
}
fn with(mut sums: Value, more: Value) -> Value {
    if let (Some(sums), Value::Object(more)) = (sums.as_object_mut(), more) {
        sums.extend(more);
    }
    sums
}

fn costs(theo: &Arc<Theo>, reader: &Reader, days: u32) -> Result<Out, Out> {
    let PeopleAnswer::CostReport(report) = usage(theo, UsageOp::Costs { reader: reader.clone(), days })? else { return Err(wrong()) };
    let users: Vec<Value> = (report.readers.iter())
        .map(|r| {
            let per_question = if r.questions > 0 { json!(dollars(r.sum.cost_micros) / r.questions as f64) } else { Value::Null };
            with(sum_json(&r.sum), json!({ "user_id": r.reader, "name": r.name, "username": r.username, "questions": r.questions, "per_question": per_question }))
        })
        .collect();
    let speed: Vec<Value> = (report.speed.iter())
        .map(|s| {
            let kind = CostKind::asked(s.kind);
            let (total, start, model, tools) = (seconds(s.total_ms), seconds(s.start_ms), seconds(s.model_ms), seconds(s.lookups_ms));
            json!({
                "kind": kind.name(), "label": kind.label(), "answers": s.answers, "total": total, "slowest": seconds(s.slowest_ms), "start": start, "model": model, "tools": tools,
                "other": (total - start - model - tools).max(0.0), "turns": s.steps_thousandths as f64 / 1e3, "tool_calls": s.lookups_thousandths as f64 / 1e3,
            })
        })
        .collect();
    Ok(ok(json!({
        "days": report.days, "total": sum_json(&report.total), "users": users,
        "kinds": report.kinds.iter().map(|(kind, sum)| with(sum_json(sum), json!({ "kind": kind.name(), "label": kind.label() }))).collect::<Vec<_>>(),
        "daily": report.daily.iter().map(|(days, sum)| with(sum_json(sum), json!({ "day": day(days * DAY) }))).collect::<Vec<_>>(),
        // Which model wrote each thing is not kept.
        "models": [], "speed": speed,
    })))
}

/// `/api/costs`: what a reader's own questions cost, day by day, and what they may still ask.
pub fn my_costs(theo: &Arc<Theo>, asked: &Asked, reader: &Reader) -> Result<Out, Out> {
    let days = days(asked, 30, 365);
    let PeopleAnswer::MyUsage(mine) = usage(theo, UsageOp::MyCosts { reader: reader.clone(), days })? else { return Err(wrong()) };
    Ok(ok(json!({
        "days": mine.report.days, "cost": dollars(mine.report.total.cost_micros), "questions": mine.questions,
        "kinds": mine.report.kinds.iter().map(|(kind, sum)| json!({ "label": kind.label(), "cost": dollars(sum.cost_micros) })).collect::<Vec<_>>(),
        "daily": mine.report.daily.iter().map(|(days, sum)| json!({ "day": day(days * DAY), "cost": dollars(sum.cost_micros) })).collect::<Vec<_>>(),
        "quota": quota_json(&mine.allowance),
    })))
}

// ---------------------------------------------------------------- the addresses

/// The addresses under `/api/admin` answered here; None for any other.
pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], reader: &Reader, get: bool, post: bool, put: bool) -> Option<Result<Out, Out>> {
    Some(match path {
        ["attention"] if get => attention(theo, reader, OverviewOp::Attention),
        ["seen"] if post => match asked.body["what"].as_str() {
            Some("answers") => attention(theo, reader, OverviewOp::MarkSeen(SeenList::Answers)),
            Some("signins") => attention(theo, reader, OverviewOp::MarkSeen(SeenList::SignIns)),
            Some("signups") => attention(theo, reader, OverviewOp::MarkSeen(SeenList::SignUps)),
            _ => Err(refused(422, "Not something to mark seen.")),
        },
        ["now"] if get => right_now(theo, reader),
        ["answers"] if get => answers(theo, reader, days(asked, 7, 90)),
        ["feedback"] if get => all_feedback(theo, reader, days(asked, 365, 3650)),
        ["feedback", entry] if post => match (entry.parse::<u64>(), asked.body["done"].as_bool()) {
            (Ok(entry), Some(dealt_with)) => feedback(theo, reader, FeedbackOp::MarkDealtWith { entry, dealt_with }).map(|_| ok(json!({ "ok": true }))),
            _ => Err(refused(422, "Say which feedback, and whether it is done.")),
        },
        ["public"] if get => public_links(theo, reader),
        ["public", key, "featured"] if put => match asked.body["on"].as_bool() {
            Some(shown) => {
                let (reader, key) = (reader.clone(), key.to_string());
                (theo.other(|id, now| RootIn::LinkRequests(LinkRequest { id, now, reader: Some(reader), op: LinkOp::SetExample { key, shown } })).map_err(refusal)).map(|_| ok(json!({ "ok": true })))
            }
            None => Err(refused(422, "Say whether to show it.")),
        },
        ["costs"] if get => costs(theo, reader, days(asked, 7, 365)),
        _ => return None,
    })
}
