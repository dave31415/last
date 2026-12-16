#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

pub mod check;
mod ports;
mod prompt;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{AidSource, SourceKind, Answer, IntroductionLine, IntroductionOp, Library, Reply, StudyAid, StudyAnswer, WritingKind, WritingRequest, WrittenKind, WrittenOn};

/// The Bible whose chapters and verses the passages are checked against.
const BIBLE: &str = "kjv";
/// How much of the library's introductions one request reads: all of most books', and a share
/// of each work for the longest.
const TOTAL_WORDS: usize = 25_000;
const MIN_SHARE: usize = 2_500;
const OWNER_ONLY: &str = "Only the owner can do that.";

struct Kept {
    /// As the model wrote it; the links are made when it is read.
    text: String,
    /// The texts it was written from, as the reader lists them.
    drawn_from: Vec<AidSource>,
    model: String,
    written: u64,
    problems: Vec<String>,
    withdrawn: bool,
}
shared::stored!(struct Kept { text, drawn_from, model, written, problems, withdrawn });

/// An introduction the model has been asked for.
struct Waiting {
    request: u64,
    now: u64,
    book: String,
    /// It has already been written once and failed the check.
    again: bool,
}
shared::stored!(struct Waiting { request, now, book, again });

#[derive(Default)]
pub struct State {
    /// Book -> its introduction.
    kept: BTreeMap<String, Kept>,
    waiting: BTreeMap<u64, Waiting>,
    last_request: u64,
}
shared::stored!(struct State { kept, waiting, last_request });

/// How the reader names the book.
fn title(book: &str) -> &str {
    if book == "Psalm" { "Psalms" } else { book }
}

/// The book a name or abbreviation means ("Rom", "1 cor").
fn book_of(library: &dyn Library, typed: &str) -> Result<String, String> {
    let typed = typed.trim();
    let names = library.book_names();
    let found = names.iter().find(|(name, book)| name.eq_ignore_ascii_case(typed) || book.eq_ignore_ascii_case(typed));
    found.map(|(_, book)| book.clone()).ok_or_else(|| format!("Not a book of the Bible: '{typed}'"))
}

/// The verses in each chapter of the book; empty if the Bible has no such book.
fn verses(library: &dyn Library, book: &str) -> Vec<u32> {
    library.bible_outline(BIBLE).into_iter().find(|(name, _)| name == book).map(|(_, v)| v).unwrap_or_default()
}

/// What the model is given for a book: the sources as the reader lists them, the instructions,
/// and the library's introductions, each work's cut to its share. None if the library has none.
/// Only works every reader may see and a model may be given are asked for.
fn asking(library: &dyn Library, book: &str) -> Option<(Vec<AidSource>, String, String)> {
    let mut found = library.introductions_to(book);
    found.retain(|w| w.marks.for_everyone_through_a_model());
    let (sections, intros): (Vec<&WrittenOn>, Vec<&WrittenOn>) = found.iter().partition(|w| w.kind == WrittenKind::Section);
    let mut works: Vec<(&str, Vec<&WrittenOn>)> = Vec::new();
    for i in &intros {
        match works.iter_mut().find(|(work, _)| *work == i.work) {
            Some((_, items)) => items.push(i),
            None => works.push((&i.work, vec![i])),
        }
    }
    let share = MIN_SHARE.max(TOTAL_WORDS / works.len().max(1));
    let mut blocks = Vec::new();
    // Each source as the reader lists it: the writer in full and the work's title come from the
    // library's list of works, the heading from the passage itself.
    let listed = library.works();
    let source = |w: &WrittenOn, heading: String, kind: SourceKind| {
        let work = listed.iter().find(|l| l.place == w.work);
        let author = work.map_or(w.author.clone(), |l| l.author.clone());
        AidSource { place: w.place.clone(), name: shared::short_name(&author), author, work: work.map_or(String::new(), |l| l.title.clone()), on: String::new(), heading, kind }
    };
    let mut sources: Vec<AidSource> = (intros.iter())
        .map(|i| source(i, library.page(&i.place, None).map_or(String::new(), |p| p.page.heading), if i.kind == WrittenKind::Dictionary { SourceKind::Dictionary } else { SourceKind::Introduction }))
        .collect();
    if let Some(first) = sections.first() {
        let lines: Vec<String> = sections.iter().map(|s| format!("- {} · {}", s.on, s.text)).collect();
        blocks.push(format!("## JFB's sections of the book\n{}", lines.join("\n")));
        sources.push(AidSource { name: "JFB".to_string(), ..source(first, "Sections of the book".to_string(), SourceKind::Outline) });
    }
    for (work, items) in &works {
        let mut words: Vec<&str> = Vec::new();
        for i in items {
            words.extend(i.text.split_whitespace());
            if words.len() >= share {
                words.truncate(share);
                words.push("[…]");
                break;
            }
        }
        blocks.push(format!("## {}: {}\n{}", items[0].author, work, words.join(" ")));
    }
    let structure = if sections.is_empty() { prompt::STRUCTURE_FROM_SOURCES } else { prompt::STRUCTURE_FROM_JFB };
    let instructions = prompt::PROMPT.replace("{structure}", structure).replace("{book}", title(book));
    (!found.is_empty()).then(|| (sources, instructions, format!("The introduction to {}, from these sources:\n\n{}", title(book), blocks.join("\n\n"))))
}

/// Ask the model for the book's introduction. Refused if the library has no introduction to it.
fn ask(state: &mut State, library: &dyn Library, waiting: Waiting) -> Result<Out, String> {
    let (_, instructions, passages) = asking(library, &waiting.book).ok_or_else(|| format!("The library has no introduction to {}.", title(&waiting.book)))?;
    state.last_request += 1;
    let out = Out::Writing(WritingRequest { id: state.last_request, now: waiting.now, reader: None, kind: WritingKind::Introduction, instructions, passages });
    state.waiting.insert(state.last_request, waiting);
    Ok(out)
}

/// A kept introduction as it is shown, its passages made into links.
fn shown(library: &dyn Library, book: &str, kept: &Kept) -> Answer {
    let text = check::linked(&kept.text, title(book), verses(library, book).len() == 1);
    Answer::Study(StudyAnswer::Aid(StudyAid { text, sources: kept.drawn_from.clone(), written: kept.written, model: kept.model.clone() }))
}

fn reply(id: u64, result: Result<Answer, String>) -> Vec<Out> {
    vec![Out::RequestsReply(Reply { id, result })]
}

pub fn step(mut state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let req = match msg {
        In::WritingReply(done) => {
            let Some(waiting) = state.waiting.remove(&done.id) else { return (state, vec![]) };
            let (request, book) = (waiting.request, waiting.book.clone());
            let written = match done.result {
                Ok(written) => written,
                Err(why) => return (state, reply(request, Err(why))),
            };
            let text = written.text.trim();
            let problems = if text.is_empty() { vec!["The model wrote nothing.".to_string()] } else { check::check(text, title(&book), &verses(library, &book)) };
            if !problems.is_empty() && !waiting.again {
                // Written again once; the second is kept whatever the check says.
                if let Ok(out) = ask(&mut state, library, Waiting { again: true, ..waiting }) {
                    return (state, vec![out]);
                }
            } else if text.is_empty() {
                return (state, reply(request, Err(format!("The model wrote nothing for {}.", title(&book)))));
            } else {
                let sources = asking(library, &book).map(|a| a.0).unwrap_or_default();
                let kept = Kept { text: text.to_string(), drawn_from: sources, model: written.model, written: waiting.now, problems, withdrawn: false };
                let out = reply(request, Ok(shown(library, &book, &kept)));
                state.kept.insert(book, kept);
                return (state, out);
            }
            return (state, reply(request, Err(format!("The library has no introduction to {}.", title(&book)))));
        }
        In::Requests(req) => req,
    };
    if !req.reader.owner && !matches!(req.op, IntroductionOp::Read { .. }) {
        return (state, reply(req.id, Err(OWNER_ONLY.to_string())));
    }
    let none_yet = |book: &str| format!("No introduction to {} yet.", title(book));
    let result = match req.op {
        IntroductionOp::Read { book } => book_of(library, &book).and_then(|book| match state.kept.get(&book) {
            Some(kept) if !kept.withdrawn => match shown(library, &book, kept) {
                Answer::Study(StudyAnswer::Aid(aid)) => Ok(Answer::Study(StudyAnswer::Introduction { title: title(&book).to_string(), book, aid })),
                other => Ok(other),
            },
            _ => Err(none_yet(&book)),
        }),
        IntroductionOp::Write { book } => match book_of(library, &book).and_then(|book| ask(&mut state, library, Waiting { request: req.id, now: req.now, book, again: false })) {
            Ok(out) => return (state, vec![out]),
            Err(why) => Err(why),
        },
        IntroductionOp::Withdraw { book, withdrawn } => book_of(library, &book).and_then(|book| match state.kept.get_mut(&book) {
            Some(kept) => {
                kept.withdrawn = withdrawn;
                Ok(Answer::Done)
            }
            None => Err(none_yet(&book)),
        }),
        IntroductionOp::List => {
            // In the Bible's order.
            let order: Vec<String> = library.bible_outline(BIBLE).into_iter().map(|(name, _)| name).collect();
            let mut lines: Vec<IntroductionLine> = state.kept.iter().map(|(book, k)| IntroductionLine { book: book.clone(), written: k.written, withdrawn: k.withdrawn, problems: k.problems.clone() }).collect();
            lines.sort_by_key(|l| order.iter().position(|b| *b == l.book).unwrap_or(usize::MAX));
            Ok(Answer::Study(StudyAnswer::Introductions(lines)))
        }
    };
    (state, reply(req.id, result))
}
