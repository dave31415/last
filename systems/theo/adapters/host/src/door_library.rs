//! The door's addresses for feedback. The books, the Bible and the reader's search are in
//! `door_books`; the people, places and events in `door_names`; the study aids in `door_aids`.

use crate::core::Theo;
use crate::door::moment;
use crate::http::{Asked, Out, ok, refused, theo_refused};
use serde_json::{Value, json};
use shared::*;
use std::sync::Arc;
use system::RootIn;

fn other(theo: &Arc<Theo>, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Answer, Out> {
    theo.other(make).map_err(theo_refused)
}
fn wrong() -> Out {
    refused(500, "Theo gave the wrong kind of reply.")
}
fn feedback_json(e: &FeedbackEntry) -> Value {
    let kind = match e.kind { FeedbackKind::Suggestion => "suggestion", FeedbackKind::Feature => "feature", FeedbackKind::Problem => "problem", FeedbackKind::Content => "content", FeedbackKind::Other => "other", FeedbackKind::Answer => "answer" };
    json!({ "id": e.entry, "at": moment(e.at), "kind": kind, "rating": e.rating.map(|r| r.to_string()), "text": e.text, "question": if e.question.is_empty() { Value::Null } else { json!(e.question) } })
}

#[allow(clippy::too_many_arguments)]
pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], account: &Account, reader: Reader, get: bool, post: bool, _put: bool, _delete: bool) -> Result<Out, Out> {
    // People, places and events, the names in a chapter and what cites a passage have a file of their own.
    if let Some(answered) = crate::door_names::answer(theo, asked, path, &reader, get) {
        return answered;
    }
    // So have the books, the Bible and the reader's search.
    if let Some(answered) = crate::door_books::answer(theo, asked, path, &reader, get) {
        return answered;
    }
    // So have the study aids, and what to expect of an answer.
    if let Some(answered) = crate::door_aids::answer(theo, asked, path, &reader, get, post) {
        return answered;
    }
    match path {
        // ---- feedback
        ["feedback"] if post => {
            let kind = match asked.text("kind").as_str() { "feature" => FeedbackKind::Feature, "problem" => FeedbackKind::Problem, "content" => FeedbackKind::Content, "suggestion" => FeedbackKind::Suggestion, _ => FeedbackKind::Other };
            let context = &asked.body["context"];
            let about = (context["question"].as_str().is_some_and(|q| !q.is_empty()) || context["answer"].as_str().is_some_and(|a| !a.is_empty())).then(|| AnswerSeen {
                conversation: context["conversation"].as_str().map(str::to_string), question: context["question"].as_str().unwrap_or("").to_string(), answer: context["answer"].as_str().unwrap_or("").to_string(),
            });
            let (name, username, op) = (account.name.clone(), account.username.clone(), FeedbackOp::Message { kind, text: asked.text("text"), about });
            other(theo, |id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name, username, op }))?;
            Ok(ok(json!({ "ok": true })))
        }
        ["answer-feedback"] if post => {
            let rating = asked.body["rating"].as_str().and_then(|r| r.parse::<u8>().ok()).filter(|r| (1..=5).contains(r));
            let about = AnswerSeen { conversation: asked.body["conversation"].as_str().map(str::to_string), question: asked.text("question"), answer: asked.text("answer") };
            let (name, username, text) = (account.name.clone(), account.username.clone(), asked.text("text"));
            let at = crate::core::now_ms() / 1000;
            let kept = text.clone();
            match other(theo, |id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name, username, op: FeedbackOp::Note { about, rating, text } }))? {
                Answer::Feedback(FeedbackAnswer::Kept(entry)) => Ok(ok(json!({ "id": entry, "at": moment(at), "kind": "answer", "rating": rating.map(|r| r.to_string()), "text": kept, "question": asked.text("question") }))),
                _ => Err(wrong()),
            }
        }
        ["answer-feedback"] | ["my-feedback"] if get => {
            let op = if path[0] == "my-feedback" { FeedbackOp::Mine } else { FeedbackOp::OnAnswer { question: asked.param("question").unwrap_or_default(), conversation: asked.param("conversation").filter(|c| !c.is_empty()) } };
            let (name, username) = (account.name.clone(), account.username.clone());
            match other(theo, |id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name, username, op }))? {
                Answer::Feedback(FeedbackAnswer::Entries(entries)) => Ok(ok(json!(entries.iter().map(feedback_json).collect::<Vec<_>>()))),
                _ => Err(wrong()),
            }
        }

        _ => Err(refused(501, "This part of Theo is not in the new version yet.")),
    }
}
