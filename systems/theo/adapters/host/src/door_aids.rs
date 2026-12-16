//! The door's addresses for the Bible reader's study aids and for what to expect of an answer:
//! a chapter's summary and a quick explanation of verses, each sent as it is written; a book's
//! introduction; and how long answers usually take.
//!
//! A summary or an explanation not yet kept is written while the reader watches. Theo says at
//! once which writing to follow; the door then asks, a few times a second, what has been written
//! since it last asked, and sends that on as a line. The words are kept inside Theo (by the part
//! whose study aid it is), so a reader who leaves loses nothing: it is still finished and kept.

use crate::core::Theo;
use crate::door::{moment, settings_from};
use crate::http::{Asked, Out, ok, refused};
use serde_json::{Value, json};
use shared::*;
use std::sync::Arc;
use system::RootIn;

fn wrong() -> Out {
    refused(500, "Theo gave the wrong kind of reply.")
}

/// "Romans 8:1-4" gives ("Romans", 8): the chapter a reference starts in.
fn chapter_of(reference: &str) -> Result<(String, u32), Out> {
    let found = reference.trim().rsplit_once(' ').and_then(|(book, rest)| Some((book.trim().to_string(), rest.split([':', '-', '–']).next()?.parse().ok()?)));
    found.ok_or_else(|| refused(400, format!("Not a Bible chapter: '{}'", reference.trim())))
}

/// A summary's or an explanation's sources, as the pages list them.
fn sources_json(sources: &[AidSource]) -> Value {
    json!(sources.iter().map(|s| json!({ "id": s.place, "author": s.author, "name": s.name, "work": s.work, "span": s.on })).collect::<Vec<_>>())
}
fn text_line(text: &str) -> String {
    format!("{}\n", json!({ "type": "text", "text": text }))
}
fn done_line(error: Option<&str>, sources: &[AidSource]) -> String {
    format!("{}\n", json!({ "type": "done", "error": error, "sources": sources_json(sources) }))
}

/// The stream the pages read for a study aid: a kept one whole and at once; one being written
/// as it grows, `follow` being asked again and again for what is new after so many characters.
fn stream(begun: Answer, mut follow: impl FnMut(u64, u32) -> Result<Answer, String> + Send + 'static) -> Result<Out, Out> {
    let writing = match begun {
        Answer::Study(StudyAnswer::Aid(aid)) => {
            let mut lines = Some(text_line(&aid.text) + &done_line(None, &aid.sources));
            return Ok(Out::Lines(Box::new(move || lines.take())));
        }
        Answer::Study(StudyAnswer::Writing(writing)) => writing,
        _ => return Err(wrong()),
    };
    let (mut sent, mut over) = (0u32, false);
    Ok(Out::Lines(Box::new(move || {
        if over {
            return None;
        }
        Some(match follow(writing, sent) {
            Ok(Answer::Study(StudyAnswer::SoFar(so_far))) => {
                sent += so_far.more.chars().count() as u32;
                over = so_far.ended;
                let mut lines = if so_far.more.is_empty() { String::new() } else { text_line(&so_far.more) };
                if so_far.ended {
                    lines.push_str(&done_line(so_far.error.as_deref(), &so_far.sources));
                }
                lines
            }
            other => {
                over = true;
                done_line(Some(&other.err().unwrap_or_else(|| "Theo gave the wrong kind of reply.".into())), &[])
            }
        })
    })))
}

/// The addresses answered here; None for any other.
pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], reader: &Reader, get: bool, post: bool) -> Option<Result<Out, Out>> {
    let known = matches!(path, ["summary"] if get || post) || matches!(path, ["explain"] if post) || matches!(path, ["intro"] | ["typical-times"] if get);
    if !known {
        return None;
    }
    let reader = reader.clone();
    let summary = |theo: &Arc<Theo>, reader: Reader, op: ChapterSummaryOp| theo.other(|id, now| RootIn::ChapterSummaryRequests(ChapterSummaryRequest { id, now, reader, op }));
    let explanation = |theo: &Arc<Theo>, reader: Reader, op: ExplanationOp| theo.other(|id, now| RootIn::ExplanationRequests(ExplanationRequest { id, now, reader, op }));
    Some((|| match path {
        // Whether a chapter has a summary: kept (with it), being written, withdrawn, or none yet.
        ["summary"] if get => {
            let (book, chapter) = chapter_of(&asked.param("ref").unwrap_or_default())?;
            match summary(theo, reader, ChapterSummaryOp::Look { book, chapter }).map_err(|why| refused(400, why))? {
                Answer::Study(StudyAnswer::Standing(standing)) => {
                    // The book as Theo names it comes back with a kept summary; otherwise as it was asked for.
                    let (book, chapter) = chapter_of(&asked.param("ref").unwrap_or_default())?;
                    Ok(ok(match standing {
                        Standing::Kept(aid) => json!({ "status": "saved", "book": book, "chapter": chapter, "text": aid.text, "sources": sources_json(&aid.sources), "model": aid.model, "created": moment(aid.written), "hidden": false }),
                        Standing::BeingWritten => json!({ "status": "writing", "book": book, "chapter": chapter }),
                        Standing::Withdrawn => json!({ "status": "hidden", "book": book, "chapter": chapter }),
                        Standing::NoneYet => json!({ "status": "none", "book": book, "chapter": chapter }),
                    }))
                }
                _ => Err(wrong()),
            }
        }
        ["summary"] if post => {
            let (book, chapter) = chapter_of(&asked.text("ref"))?;
            let begun = summary(theo, reader.clone(), ChapterSummaryOp::Get { book, chapter }).map_err(|why| refused(400, why))?;
            let theo = theo.clone();
            stream(begun, move |writing, after| summary(&theo, reader.clone(), ChapterSummaryOp::Follow { writing, after }))
        }
        ["explain"] if post => {
            let op = ExplanationOp::Explain { verses: asked.text("ref"), question: asked.text("question"), settings: settings_from(&asked.body["prefs"]) };
            let begun = explanation(theo, reader.clone(), op).map_err(|why| refused(400, why))?;
            let theo = theo.clone();
            stream(begun, move |writing, after| explanation(&theo, reader.clone(), ExplanationOp::Follow { writing, after }))
        }
        ["intro"] if get => {
            let book = asked.param("book").unwrap_or_default();
            let op = IntroductionOp::Read { book: book.clone() };
            match theo.other(|id, now| RootIn::IntroductionRequests(IntroductionRequest { id, now, reader, op })) {
                Ok(Answer::Study(StudyAnswer::Introduction { book, title, aid })) => Ok(ok(json!({
                    "book": book, "title": title, "text": aid.text, "model": aid.model, "created": moment(aid.written),
                    "sources": aid.sources.iter().map(|s| json!({
                        "id": s.place, "author": s.author, "name": s.name, "work": s.work, "heading": s.heading,
                        "kind": match s.kind { SourceKind::Dictionary => "dictionary", SourceKind::Outline => "outline", _ => "intro" },
                    })).collect::<Vec<_>>(),
                }))),
                Ok(_) => Err(wrong()),
                Err(why) => Err(refused(if why.starts_with("Not a book") { 400 } else { 404 }, why)),
            }
        }
        // How long answers usually take, so the page can say what to expect while one is written.
        ["typical-times"] if get => match theo.people(|id, now| RootIn::CostRequests(CostRequest { id, now, reader, op: CostOp::Typical })).map_err(|why| refused(400, why))? {
            PeopleAnswer::Typical(times) => {
                let mut body = serde_json::Map::new();
                for t in times {
                    body.insert(CostKind::asked(t.kind).name().to_string(), json!({ "usual": t.usual, "long": t.long, "answers": t.answers }));
                }
                Ok(ok(Value::Object(body)))
            }
            _ => Err(wrong()),
        },
        _ => Err(wrong()),
    })())
}
