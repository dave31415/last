//! The door's addresses for feedback. The books, the Bible and the reader's search are in
//! `door_books`; the people, places and events in `door_names`; the study aids in `door_aids`.

use crate::core::Theo;
use crate::door::moment;
use crate::http::{Asked, Out, ok, refused, theo_refused};
use serde_json::{Value, json};
use shared::*;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use system::RootIn;

/// Where what readers send is also written for the developer, as the original writes its
/// `feedback.md`: set when the host starts (in the `--state` folder).
pub static FEEDBACK_FILE: OnceLock<PathBuf> = OnceLock::new();
static WRITING: Mutex<()> = Mutex::new(());

/// A text on one line, as the original tidies it.
fn one(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// The start of an answer, for the developer's file.
fn snippet(text: &str) -> String {
    let one = one(text);
    let start: String = one.chars().take(600).collect();
    if one.chars().count() > 600 { format!("{start}\u{2026}") } else { start }
}
/// A conversation's name, if what was sent looks like one: anything else could pass for a new
/// entry in the developer's file.
fn conversation(given: Option<&str>) -> Option<String> {
    given.filter(|c| (1..=100).contains(&c.chars().count()) && c.chars().all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-')).map(str::to_string)
}

/// Add an entry to the developer's copy of what readers send, in the original's words and layout.
/// Only what Theo has already kept is written; a failure to write is not the reader's problem.
fn developer_copy(account: &Account, heading: &str, lines: &[String]) {
    let Some(file) = FEEDBACK_FILE.get() else { return };
    let _one_at_a_time = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut text = String::new();
    if !file.exists() {
        text.push_str("# Feedback from Theo\n\nSent from the app's Feedback dialog and the row under each answer; triaged in dev mode alongside improvements/log.md.\n");
    }
    let day = crate::door::day(crate::core::now_ms() / 1000);
    text.push_str(&format!("\n### {day} \u{b7} {heading} \u{b7} open\n**From:** {} ({})\n", account.name, account.username));
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    let written = std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut f| f.write_all(text.as_bytes()));
    if let Err(e) = written {
        eprintln!("theo: could not write {}: {e}", file.display());
    }
}

/// How useful an answer was, in the developer's file.
fn rating_words(rating: u8) -> &'static str {
    match rating { 1 => "1/5, not useful", 2 => "2/5, a little useful", 3 => "3/5, somewhat useful", 4 => "4/5, useful", _ => "5/5, very useful" }
}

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
            let key = match asked.text("kind").as_str() { k @ ("feature" | "problem" | "content" | "suggestion") => k.to_string(), _ => "other".to_string() };
            let kind = match key.as_str() { "feature" => FeedbackKind::Feature, "problem" => FeedbackKind::Problem, "content" => FeedbackKind::Content, "suggestion" => FeedbackKind::Suggestion, _ => FeedbackKind::Other };
            let context = &asked.body["context"];
            // What the reader had open, if anything was sent about it.
            let about = context.is_object().then(|| AnswerSeen {
                conversation: context["conversation"].as_str().map(str::to_string), question: context["question"].as_str().unwrap_or("").to_string(), answer: context["answer"].as_str().unwrap_or("").to_string(),
            });
            let text = asked.text("text");
            let (name, username, op) = (account.name.clone(), account.username.clone(), FeedbackOp::Message { kind, text: text.clone(), about: about.clone() });
            other(theo, |id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name, username, op }))?;
            let mut lines = vec![format!("**Feedback:** {}", one(&text))];
            if let Some(c) = about.filter(|c| !c.question.is_empty() || !c.answer.is_empty()) {
                lines.push(format!("**Question:** {}", one(&c.question)));
                if !c.answer.is_empty() {
                    lines.push(format!("**Answer (start):** {}", snippet(&c.answer)));
                }
                if let Some(c) = conversation(c.conversation.as_deref()) {
                    lines.push(format!("**Conversation:** {c}"));
                }
            }
            developer_copy(account, &key, &lines);
            Ok(ok(json!({ "ok": true })))
        }
        ["answer-feedback"] if post => {
            // Only "1" to "5" is a rating.
            let rating = asked.body["rating"].as_str().filter(|r| matches!(*r, "1" | "2" | "3" | "4" | "5")).and_then(|r| r.parse::<u8>().ok());
            let about = AnswerSeen { conversation: asked.body["conversation"].as_str().map(str::to_string), question: asked.text("question"), answer: asked.text("answer") };
            let (name, username, text) = (account.name.clone(), account.username.clone(), asked.text("text"));
            let at = crate::core::now_ms() / 1000;
            let op = FeedbackOp::Note { about: about.clone(), rating, text: text.clone() };
            let entry = match other(theo, |id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name, username, op }))? {
                Answer::Feedback(FeedbackAnswer::Kept(entry)) => entry,
                _ => return Err(wrong()),
            };
            let mut lines = vec![format!("**Question:** {}", one(&about.question))];
            if let Some(r) = rating {
                lines.push(format!("**Rating:** {}", rating_words(r)));
            }
            if !one(&text).is_empty() {
                lines.push(format!("**Comment:** {}", one(&text)));
            }
            if !about.answer.is_empty() {
                lines.push(format!("**Answer (start):** {}", snippet(&about.answer)));
            }
            if let Some(c) = conversation(about.conversation.as_deref()) {
                lines.push(format!("**Conversation:** {c}"));
            }
            developer_copy(account, "answer", &lines);
            Ok(ok(json!({ "id": entry, "at": moment(at), "kind": "answer", "rating": rating.map(|r| r.to_string()), "text": one(&text), "question": one(&about.question) })))
        }
        ["answer-feedback"] | ["my-feedback"] if get => {
            let op = if path[0] == "my-feedback" { FeedbackOp::Mine } else { FeedbackOp::OnAnswer { question: asked.param("question").unwrap_or_default(), conversation: asked.param("conversation").filter(|c| !c.is_empty()) } };
            let (name, username) = (account.name.clone(), account.username.clone());
            match other(theo, |id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name, username, op }))? {
                Answer::Feedback(FeedbackAnswer::Entries(entries)) => Ok(ok(json!(entries.iter().map(feedback_json).collect::<Vec<_>>()))),
                _ => Err(wrong()),
            }
        }

        // The original's addresses not built here (its index has tables that ours lacks): said
        // plainly, not taken for an address the original does not have.
        ["crossrefs"] | ["harmony", ..] if get => Err(refused(501, "This part of Theo is not in the new version yet.")),
        _ => Err(crate::http::no_such_address(get)),
    }
}
