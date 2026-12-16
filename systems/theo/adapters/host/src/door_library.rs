//! The door's addresses for study aids, usage and feedback. The books, the Bible and the
//! reader's search are in `door_books`; the people, places and events in `door_names`.

use crate::core::Theo;
use crate::door::{moment, settings_from};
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
/// "Romans 8:1-4" gives ("Romans", 8): the chapter a reference starts in.
fn chapter_of(reference: &str) -> Option<(String, u32)> {
    let (book, rest) = reference.trim().rsplit_once(' ')?;
    let chapter = rest.split([':', '-', '–']).next()?.parse().ok()?;
    Some((book.to_string(), chapter))
}

/// A study aid's sources as the pages list them. Theo keeps each as one line.
fn sources_json(sources: &[String]) -> Value {
    json!(sources.iter().map(|s| json!({ "id": s, "author": "", "name": s, "work": "", "span": "" })).collect::<Vec<_>>())
}

/// A study aid that arrives whole, sent as the stream the pages read: its text, then the end.
fn aid_stream(make: impl FnOnce() -> Result<StudyAid, String> + Send + 'static) -> Out {
    let mut make = Some(make);
    Out::Lines(Box::new(move || {
        let made = make.take()?();
        Some(match made {
            Ok(aid) => format!("{}\n{}\n", json!({ "type": "text", "text": aid.text }), json!({ "type": "done", "error": null, "sources": sources_json(&aid.sources) })),
            Err(why) => format!("{}\n", json!({ "type": "done", "error": why, "sources": [] })),
        })
    }))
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
    match path {
        // ---- study aids
        ["summary"] if get => {
            let (book, chapter) = chapter_of(&asked.param("ref").unwrap_or_default()).ok_or_else(|| refused(400, "A chapter is needed, such as Romans 8"))?;
            let op = ChapterSummaryOp::Look { book: book.clone(), chapter };
            match other(theo, |id, now| RootIn::ChapterSummaryRequests(ChapterSummaryRequest { id, now, reader, op }))? {
                Answer::Study(StudyAnswer::Standing(standing)) => Ok(ok(match standing {
                    Standing::Kept(aid) => json!({ "status": "saved", "book": book, "chapter": chapter, "text": aid.text, "sources": sources_json(&aid.sources), "model": aid.model, "created": moment(aid.written), "hidden": false }),
                    Standing::BeingWritten => json!({ "status": "writing", "book": book, "chapter": chapter }),
                    Standing::Withdrawn => json!({ "status": "hidden", "book": book, "chapter": chapter }),
                    Standing::NoneYet => json!({ "status": "none", "book": book, "chapter": chapter }),
                })),
                _ => Err(wrong()),
            }
        }
        ["summary"] if post => {
            let (book, chapter) = chapter_of(&asked.text("ref")).ok_or_else(|| refused(400, "A chapter is needed, such as Romans 8"))?;
            let theo = theo.clone();
            Ok(aid_stream(move || match theo.other(|id, now| RootIn::ChapterSummaryRequests(ChapterSummaryRequest { id, now, reader, op: ChapterSummaryOp::Get { book, chapter } }))? {
                Answer::Study(StudyAnswer::Aid(aid)) => Ok(aid),
                _ => Err("Theo gave the wrong kind of reply.".into()),
            }))
        }
        ["explain"] if post => {
            let op = ExplanationOp::Explain { verses: asked.text("ref"), question: asked.text("question"), settings: settings_from(&asked.body["prefs"]) };
            let theo = theo.clone();
            Ok(aid_stream(move || match theo.other(|id, now| RootIn::ExplanationRequests(ExplanationRequest { id, now, reader, op }))? {
                Answer::Study(StudyAnswer::Aid(aid)) => Ok(aid),
                _ => Err("Theo gave the wrong kind of reply.".into()),
            }))
        }
        ["intro"] if get => {
            let book = asked.param("book").unwrap_or_default();
            let op = IntroductionOp::Read { book: book.clone() };
            match theo.other(|id, now| RootIn::IntroductionRequests(IntroductionRequest { id, now, reader, op })) {
                Ok(Answer::Study(StudyAnswer::Aid(aid))) => Ok(ok(json!({
                    "book": book, "title": book, "text": aid.text, "model": aid.model, "created": moment(aid.written),
                    "sources": aid.sources.iter().map(|s| json!({ "id": s, "author": "", "name": s, "work": "", "heading": "", "kind": "intro" })).collect::<Vec<_>>(),
                }))),
                Ok(_) => Err(wrong()),
                Err(why) => Err(refused(404, why)),
            }
        }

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

        // How long answers usually take. Theo keeps no record of that yet, so these are the
        // original's starting values. The chat page reads both entries while an answer is
        // being written, and breaks without them.
        ["typical-times"] if get => Ok(ok(json!({
            "answer": { "usual": 75, "long": 180, "answers": 0 },
            "deeper": { "usual": 150, "long": 300, "answers": 0 },
        }))),
        _ => Err(refused(501, "This part of Theo is not in the new version yet.")),
    }
}
