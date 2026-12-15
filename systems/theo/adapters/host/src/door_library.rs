//! The door's addresses for the library, the Bible, study aids, usage and feedback.

use crate::core::Theo;
use crate::door::day;
use crate::http::{Asked, Out, ok, refused};
use serde_json::{Value, json};
use shared::*;
use std::sync::Arc;
use system::RootIn;

fn other(theo: &Arc<Theo>, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Answer, Out> {
    theo.other(make).map_err(|why| refused(400, why))
}
fn wrong() -> Out {
    refused(500, "Theo gave the wrong kind of reply.")
}
fn lines(answer: Answer) -> Result<Vec<BrowseLine>, Out> {
    match answer { Answer::Browse(BrowseAnswer::Lines(lines)) => Ok(lines), _ => Err(wrong()) }
}

#[allow(clippy::too_many_arguments)]
pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], account: &Account, reader: Reader, get: bool, _post: bool, _put: bool, _delete: bool) -> Result<Out, Out> {
    let _ = account;
    match path {
        // The shelves a reader can favour.
        ["shelves"] if get => {
            let found = lines(other(theo, |id, now| RootIn::WorksRequests(WorksRequest { id, now, reader, op: WorksOp::Shelves }))?)?;
            Ok(ok(json!(found.iter().map(|l| json!({ "id": l.place, "name": l.title })).collect::<Vec<_>>())))
        }
        // A passage for the side panel. Theo gives it as text ready to show; the pieces the
        // panel shows around it (the path to it, its parts, its neighbours) are not known here.
        ["node", place] if get => {
            let (place, part) = (place.to_string(), asked.param("chunk").and_then(|c| c.parse().ok()));
            let wanted = place.clone();
            match other(theo, |id, now| RootIn::WorksRequests(WorksRequest { id, now, reader, op: WorksOp::Passage { place: wanted, part } }))? {
                Answer::Browse(BrowseAnswer::Text(text)) => {
                    // "## title", "*citation*", a blank line, then the passage.
                    let mut parts = text.splitn(3, '\n');
                    let heading = parts.next().unwrap_or("").trim_start_matches("## ").to_string();
                    let cite = parts.next().unwrap_or("").trim_matches('*').to_string();
                    let body = parts.next().unwrap_or("").trim_start().to_string();
                    Ok(ok(json!({ "id": place, "heading": heading, "path": [], "cite": cite, "source": cite, "words": body.split_whitespace().count(), "markdown": body, "children": [], "prev": null, "next": null })))
                }
                Answer::Browse(BrowseAnswer::Lines(parts)) => Ok(ok(json!({
                    "id": place, "heading": place, "path": [], "cite": "", "source": "", "words": 0, "markdown": "",
                    "children": parts.iter().map(|l| json!({ "id": l.place, "heading": l.title, "words": 0 })).collect::<Vec<_>>(), "prev": null, "next": null,
                }))),
                _ => Err(wrong()),
            }
        }
        // What a reader's own questions cost, and what they may still ask.
        ["costs"] if get => {
            let days = asked.param("days").and_then(|d| d.parse().ok()).unwrap_or(30u32).clamp(1, 365);
            let user = reader.id;
            let lines = match theo.people(|id, now| RootIn::CostRequests(CostRequest { id, now, reader: Reader { id: user, owner: true }, op: CostOp::Totals { days } })) {
                Ok(PeopleAnswer::Costs(lines)) => lines.into_iter().filter(|l| l.reader == Some(user)).collect::<Vec<_>>(),
                _ => Vec::new(),
            };
            let questions = match theo.people(|id, now| RootIn::UsageRequests(UsageRequest { id, now, op: UsageOp::QuestionsIn { user, days: days.into() } })) { Ok(PeopleAnswer::Number(n)) => n, _ => 0 };
            let quota = match theo.people(|id, now| RootIn::UsageRequests(UsageRequest { id, now, op: UsageOp::Allowance { user } })) {
                Ok(PeopleAnswer::Allowance(a)) => json!({ "kind": match a.kind { AllowanceKind::None => "none", AllowanceKind::Trial => "trial", AllowanceKind::Daily => "daily" }, "used": a.used, "limit": a.limit }),
                _ => json!({ "kind": "none", "used": 0, "limit": null }),
            };
            let label = |what: &CostFor| match what { CostFor::Answers => "Answers", CostFor::ShortVersions => "Short versions", CostFor::StudyAids => "Study aids" };
            Ok(ok(json!({
                "days": days, "cost": lines.iter().map(|l| l.cost_micros).sum::<u64>() as f64 / 1e6, "questions": questions,
                "kinds": lines.iter().map(|l| json!({ "label": label(&l.what), "cost": l.cost_micros as f64 / 1e6 })).collect::<Vec<_>>(),
                // Theo keeps totals for the period, not a figure for each day.
                "daily": [], "quota": quota,
            })))
        }
        // How long answers usually take: not kept by the new Theo yet; the pages do without.
        ["typical-times"] if get => Ok(ok(json!({}))),
        _ => {
            let _ = day;
            Err(refused(501, "This part of Theo is not in the new version yet."))
        }
    }
}
#[allow(dead_code)]
fn unused(_: Value) {}
