//! The door's addresses for the library, the Bible, study aids, usage and feedback.
//!
//! Several of these are rougher than the original's: Theo's parts answer with plain lines (a
//! place, a title, a detail) where the original's pages expect more (a work's year and size, the
//! path to a passage). What is not known is left empty; `STATUS.md` lists each.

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
fn lines(answer: Answer) -> Result<Vec<BrowseLine>, Out> {
    match answer { Answer::Browse(BrowseAnswer::Lines(lines)) => Ok(lines), _ => Err(wrong()) }
}
fn works(theo: &Arc<Theo>, reader: &Reader, op: WorksOp) -> Result<Answer, Out> {
    let reader = reader.clone();
    other(theo, |id, now| RootIn::WorksRequests(WorksRequest { id, now, reader, op }))
}
fn bible(theo: &Arc<Theo>, reader: &Reader, op: BibleOp) -> Result<Answer, Out> {
    let reader = reader.clone();
    other(theo, |id, now| RootIn::BibleRequests(BibleRequest { id, now, reader, op }))
}

/// The Bibles a reader can choose, as the Sources page lists them.
const BIBLES: [(&str, &str); 2] = [("kjv", "King James Version"), ("bsb", "Berean Standard Bible")];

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

/// Every work by shelf, as this reader may see it. Theo lists a shelf (its detail is "3 works"),
/// then the works on it.
pub fn library(theo: &Arc<Theo>, reader: &Reader) -> Result<Out, Out> {
    let mut shelves: Vec<Value> = Vec::new();
    for l in lines(works(theo, reader, WorksOp::Library)?)? {
        let is_shelf = l.detail.ends_with(" works") || l.detail == "1 work";
        if is_shelf || shelves.is_empty() {
            shelves.push(json!({ "id": if is_shelf { l.place.clone() } else { "other".into() }, "name": if is_shelf { l.title.clone() } else { "Other".into() }, "works": [], "groups": [] }));
            if is_shelf {
                continue;
            }
        }
        // "author — what it covers", either of which may be missing.
        let (author, covers) = l.detail.split_once(" — ").map(|(a, c)| (a.to_string(), Some(c.to_string()))).unwrap_or((l.detail.clone(), None));
        let work = json!({ "id": l.place, "author": author, "title": l.title, "year": null, "tradition": "", "words": 0, "covers": covers, "books": [], "sermons": null });
        shelves.last_mut().and_then(|s| s["works"].as_array_mut()).map(|w| w.push(work));
    }
    Ok(ok(json!({ "shelves": shelves, "bibles": BIBLES.iter().map(|(id, label)| json!({ "id": id, "label": label, "note": "" })).collect::<Vec<_>>() })))
}

fn feedback_json(e: &FeedbackEntry) -> Value {
    let kind = match e.kind { FeedbackKind::Suggestion => "suggestion", FeedbackKind::Feature => "feature", FeedbackKind::Problem => "problem", FeedbackKind::Content => "content", FeedbackKind::Other => "other", FeedbackKind::Answer => "answer" };
    json!({ "id": e.entry, "at": moment(e.at), "kind": kind, "rating": e.rating.map(|r| r.to_string()), "text": e.text, "question": if e.question.is_empty() { Value::Null } else { json!(e.question) } })
}

#[allow(clippy::too_many_arguments)]
pub fn answer(theo: &Arc<Theo>, asked: &Asked, path: &[&str], account: &Account, reader: Reader, get: bool, post: bool, _put: bool, _delete: bool) -> Result<Out, Out> {
    let version = asked.param("version").unwrap_or_else(|| "kjv".into());
    match path {
        // ---- the library
        ["shelves"] if get => {
            let found = lines(works(theo, &reader, WorksOp::Shelves)?)?;
            Ok(ok(json!(found.iter().map(|l| json!({ "id": l.place, "name": l.title })).collect::<Vec<_>>())))
        }
        ["library"] if get => library(theo, &reader),
        // A passage for the side panel. Theo gives it as text ready to show; the pieces the
        // panel shows around it (the path to it, its neighbours) are not known here.
        ["node", place] if get => {
            let (place, part) = (place.to_string(), asked.param("chunk").and_then(|c| c.parse().ok()));
            match works(theo, &reader, WorksOp::Passage { place: place.clone(), part }).map_err(|_| refused(404, format!("No such passage: {place}")))? {
                Answer::Browse(BrowseAnswer::Text(text)) => {
                    // "## title", "*citation*", a blank line, then the passage.
                    let mut parts = text.splitn(3, '\n');
                    let heading = parts.next().unwrap_or("").trim_start_matches("## ").to_string();
                    let cite = parts.next().unwrap_or("").trim_matches('*').to_string();
                    let body = parts.next().unwrap_or("").trim_start().to_string();
                    let source = cite.split(" — ").next().unwrap_or("").trim_matches('*').to_string();
                    Ok(ok(json!({ "id": place, "heading": heading, "path": [{ "id": place, "heading": heading }], "cite": cite, "source": source, "words": body.split_whitespace().count(), "markdown": body, "children": [], "prev": null, "next": null })))
                }
                // A whole work: its outline.
                Answer::Browse(BrowseAnswer::Lines(parts)) => Ok(ok(json!({
                    "id": place, "heading": place, "path": [{ "id": place, "heading": place }], "cite": "", "source": "", "words": 0,
                    "markdown": parts.iter().map(|l| format!("- `{}` {}{}", l.place, l.title, if l.detail.is_empty() { String::new() } else { format!(" ({})", l.detail) })).collect::<Vec<_>>().join("\n"),
                    "children": parts.iter().map(|l| json!({ "id": l.place, "heading": l.title, "words": 0 })).collect::<Vec<_>>(), "prev": null, "next": null,
                }))),
                _ => Err(wrong()),
            }
        }
        ["glossary"] if get => {
            let terms = lines(works(theo, &reader, WorksOp::GlossaryTerms)?)?;
            Ok(ok(json!({
                // Whether answers underline a term is not among what Theo gives, so none is.
                "terms": terms.iter().map(|l| json!({ "id": l.place, "term": l.title, "aka": [], "group": "terms", "underline": false, "related": [], "short": { "node": "", "quote": l.detail, "cite": "", "author": "" } })).collect::<Vec<_>>(),
                "groups": { "terms": "Terms" },
            })))
        }
        ["glossary", term] if get => {
            let found = lines(works(theo, &reader, WorksOp::GlossaryEntry { term: term.to_string() }).map_err(|_| refused(404, format!("No glossary term '{term}'")))?)?;
            Ok(ok(json!({
                "id": term, "term": found.first().map(|l| l.title.clone()).unwrap_or_default(), "aka": [], "group": "terms", "group_name": "Terms", "underline": false, "related": [],
                "defs": found.iter().enumerate().map(|(i, l)| json!({ "node": l.place, "quote": l.detail, "cite": l.title, "author": "", "work": "", "ord": i })).collect::<Vec<_>>(),
            })))
        }
        ["search"] if get => {
            let words: String = asked.param("q").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
            if words.is_empty() {
                return Err(refused(400, "Type something to search for"));
            }
            let given = |name: &str| asked.param(name).filter(|v| !v.is_empty());
            let (shelf, within, work, as_text) = (given("shelf"), given("within"), given("work"), given("text").is_some_and(|t| t == "true"));
            // A Bible reference alone goes to the passage.
            if !as_text && within.is_none() && work.is_none() {
                if let Ok(Answer::Browse(BrowseAnswer::GoTo(reference))) = bible(theo, &reader, BibleOp::Understand { typed: words.clone(), bible: version.clone() }) {
                    return Ok(ok(json!({ "kind": "reference", "query": words, "ref": reference })));
                }
            }
            if shelf.as_deref() == Some("bible") {
                let (searching, bible) = (reader.clone(), version.clone());
                let op = LibrarySearchOp::Scripture { words: words.clone(), bible };
                let verses = lines(other(theo, |id, now| RootIn::LibrarySearchRequests(LibrarySearchRequest { id, now, reader: searching, op }))?)?;
                return Ok(ok(json!({ "kind": "bible", "query": words, "version": version, "exact": true, "verses": verses.iter().map(|v| json!({ "ref": v.place, "snippet": { "text": v.detail, "marks": [] } })).collect::<Vec<_>>() })));
            }
            let within = match (within, work, given("author"), shelf) {
                (Some(place), ..) => SearchWithin::Place(place),
                (_, Some(work), ..) => SearchWithin::Work(work),
                (_, _, Some(author), _) => SearchWithin::Author(author),
                (_, _, _, Some(shelf)) => SearchWithin::Shelf(shelf),
                _ => SearchWithin::Everywhere,
            };
            let number = |name: &str, usual: u32| asked.param(name).and_then(|v| v.parse().ok()).unwrap_or(usual);
            let op = LibrarySearchOp::Search { words: words.clone(), within, per_work: number("k", 3), most_works: number("limit", 20).clamp(1, 60) };
            let searching = reader.clone();
            match other(theo, |id, now| RootIn::LibrarySearchRequests(LibrarySearchRequest { id, now, reader: searching, op }))? {
                Answer::Browse(BrowseAnswer::Hits { exact, hits }) => Ok(ok(json!({
                    "kind": "library", "query": words, "exact": exact,
                    "hits": hits.iter().map(|h| json!({
                        "work_id": h.work, "author": "", "title": h.citation.split(" — ").next().unwrap_or("").trim_matches('*'), "year": null, "node_id": h.place, "path": [], "page": null,
                        "cite": h.citation, "snippet": { "text": h.excerpt, "marks": h.marks.iter().map(|(start, length)| json!([start, start + length])).collect::<Vec<_>>() }, "anchor": "", "chunk_id": h.part,
                    })).collect::<Vec<_>>(),
                }))),
                _ => Err(wrong()),
            }
        }

        // ---- the Bible
        ["bible", "books"] if get => {
            let names = lines(bible(theo, &reader, BibleOp::BookNames)?)?;
            Ok(ok(Value::Object(names.into_iter().map(|l| (l.place, json!(l.title))).collect())))
        }
        ["bible", "outline"] if get => {
            let books = lines(bible(theo, &reader, BibleOp::Outline { bible: version })?)?;
            // Each line is a book; its detail is the number of verses in each chapter.
            Ok(ok(json!(books.iter().enumerate().map(|(i, l)| json!({
                "name": l.title, "ord": i + 1, "testament": if i < 39 { "ot" } else { "nt" }, "verses": l.detail.split_whitespace().filter_map(|n| n.parse::<u32>().ok()).collect::<Vec<_>>(),
            })).collect::<Vec<_>>())))
        }
        ["bible", "find"] if get => {
            let typed: String = asked.param("q").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
            if typed.is_empty() {
                return Err(refused(400, "Type a reference, such as John 3:16"));
            }
            if let Ok(Answer::Browse(BrowseAnswer::GoTo(reference))) = bible(theo, &reader, BibleOp::Understand { typed: typed.clone(), bible: version }) {
                let how = if reference.eq_ignore_ascii_case(&typed) { "exact" } else { "corrected" };
                return Ok(ok(json!({ "ref": reference, "how": how })));
            }
            // Not a reference: a small model is asked what passage the words describe.
            let description = typed.clone();
            match theo.other(|id, now| RootIn::FinderRequests(FindPassageRequest { id, now, reader, op: FindPassageOp::Find { description } })) {
                Ok(Answer::Study(StudyAnswer::Passage(reference))) => Ok(ok(json!({ "ref": reference, "how": "described" }))),
                Ok(_) => Err(wrong()),
                Err(why) if why.contains("today") => Err(refused(429, why)),
                Err(_) => Err(refused(404, format!("Couldn't find a passage for \u{201c}{typed}\u{201d}. Try a reference such as John 3:16."))),
            }
        }
        ["bible"] if get => {
            let reference = asked.param("ref").unwrap_or_default();
            match bible(theo, &reader, BibleOp::Chapter { reference, bible: version.clone() })? {
                Answer::Browse(BrowseAnswer::Chapter(c)) => {
                    // A verse this Bible leaves out comes from another, named in `from`.
                    let (own, omitted): (Vec<_>, Vec<_>) = c.verses.iter().partition(|v| v.from.is_none());
                    Ok(ok(json!({
                        "ref": c.reference, "book": c.book, "chapter": c.chapter, "version": version,
                        "verses": own.iter().map(|v| json!({ "n": v.number, "text": v.text })).collect::<Vec<_>>(),
                        "omitted": omitted.iter().map(|v| json!({ "n": v.number, "kjv": v.text })).collect::<Vec<_>>(),
                        "highlight": c.verses.iter().filter(|v| v.named).map(|v| v.number).collect::<Vec<_>>(), "prev": c.previous, "next": c.next,
                    })))
                }
                _ => Err(wrong()),
            }
        }
        ["commentary"] if get => {
            let found = lines(bible(theo, &reader, BibleOp::WrittenOn { reference: asked.param("ref").unwrap_or_default() })?)?;
            Ok(ok(json!(found.iter().map(|l| json!({
                "id": l.place, "kind": "commentary", "author": "", "work": l.title.split(" — ").next().unwrap_or("").trim_matches('*'), "span": l.detail, "cite": l.title, "words": 0,
            })).collect::<Vec<_>>())))
        }
        ["chapter-names"] if get => {
            let found = lines(bible(theo, &reader, BibleOp::NamesIn { reference: asked.param("ref").unwrap_or_default() })?)?;
            let of = |kind: &str| found.iter().filter(|l| l.detail == kind).collect::<Vec<_>>();
            Ok(ok(json!({
                "people": of("person").iter().map(|l| json!({ "id": l.place, "title": l.title, "verses": 0, "here": 0 })).collect::<Vec<_>>(),
                "places": of("place").iter().map(|l| json!({ "id": l.place, "name": l.title, "kind": "", "located": false, "here": 0 })).collect::<Vec<_>>(),
                "credits": [],
            })))
        }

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

        // ---- usage
        // What a reader's own questions cost, and what they may still ask.
        ["costs"] if get => {
            let days = asked.param("days").and_then(|d| d.parse().ok()).unwrap_or(30u32).clamp(1, 365);
            let user = reader.id;
            // The cost part answers the owner only, with a line for each reader; this reader's
            // own lines are picked out here, so the request is made in the owner's name.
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
        // How long answers usually take. Theo keeps no record of that yet, so these are the
        // original's starting values. The chat page reads both entries while an answer is
        // being written, and breaks without them.
        ["typical-times"] if get => Ok(ok(json!({
            "answer": { "usual": 75, "long": 180, "answers": 0 },
            "deeper": { "usual": 150, "long": 300, "answers": 0 },
        }))),
        // The links a reader has made to their answers. Making one, and the page it leads to,
        // are not in the door yet.
        ["public", "mine"] if get => match other(theo, |id, now| RootIn::LinkRequests(LinkRequest { id, now, reader: Some(reader), op: LinkOp::Mine }))? {
            Answer::Link(LinkAnswer::Links(links)) => Ok(ok(json!({ "pages": links.iter().map(|l| json!({
                "key": l.key, "question": l.title, "questions": 1, "last": l.title, "created": moment(l.made), "views": 0, "name": null, "featured": if l.example { json!(1) } else { Value::Null },
                "deleted": null, "url": format!("/pub/{}", l.key), "conversation": null,
            })).collect::<Vec<_>>() }))),
            _ => Err(wrong()),
        },
        _ => Err(refused(501, "This part of Theo is not in the new version yet.")),
    }
}
