#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

mod words;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{pictures_and_words, pictures_in, AnswerPiece, Library, LinkAnswer, PagePicture, PageShown, ShownPicture, ShownTurn, Snapshot, Wording, WordingReply};

/// What Theo is, at the foot of every public page.
const ABOUT: &str = "Theo is a study tool that answers questions from a library of Scripture, the Reformed\nconfessions and catechisms, and historic Christian writers. Its answers are written by AI from that\nlibrary: check the sources.";
/// Theo's owner, at the foot of every public page; the app has the same line.
const OWNER_LINE: &str = "Theo © 2026 Dryfe Sands, LLC";
const DELETED_TITLE: &str = "This conversation was deleted";
const DELETED_NOTICE: &str = "The person who asked these questions has deleted the conversation, so its answers are no longer shown here.";
const DELETED_DESCRIPTION: &str = "A conversation on Theo that has since been deleted.";

pub struct State;
shared::stored!(struct State;);

impl Default for State {
    fn default() -> Self {
        State
    }
}

/// One answer as a visitor is shown it. `first` is the number of its first picture on the page.
fn pieces(answer: &str, first: u32, draw: bool, library: &dyn Library) -> Vec<AnswerPiece> {
    let mut out: Vec<AnswerPiece> = Vec::new();
    let mut number = first;
    let say = |out: &mut Vec<AnswerPiece>, text: &str| match out.last_mut() {
        Some(AnswerPiece::Words(words)) => words.push_str(text),
        _ => out.push(AnswerPiece::Words(text.to_string())),
    };
    for part in pictures_and_words(&words::plain_links(answer)) {
        match part {
            Err(text) => say(&mut out, &text),
            Ok((kind, text)) => {
                let instead = words::picture_in_words(kind, &text, Some(library));
                if draw {
                    out.push(AnswerPiece::Picture(ShownPicture { number, kind, instead }));
                } else {
                    say(&mut out, &instead);
                }
                number += 1;
            }
        }
    }
    out.retain(|p| !matches!(p, AnswerPiece::Words(w) if w.trim().is_empty()));
    out
}

fn page(kept: Snapshot, draw: bool, library: &dyn Library) -> PageShown {
    let fixed = |title: &str, description: String, notice: &str, when: String, deleted: bool| PageShown {
        key: kept.key.clone(), title: title.to_string(), description, turns: Vec::new(), notice: notice.to_string(), when, about: ABOUT.to_string(), owner_line: OWNER_LINE.to_string(), deleted,
    };
    if let Some(at) = kept.deleted {
        return fixed(DELETED_TITLE, DELETED_DESCRIPTION.to_string(), DELETED_NOTICE, format!("Deleted on {}.", words::long_date(at)), true);
    }
    let first = kept.turns.first();
    let mut shown = fixed(first.map_or("", |t| &t.question), first.map(|t| words::description(&t.answer)).unwrap_or_default(), "", format!("Answered by Theo on {}.", words::long_date(kept.made)), false);
    let mut pictures = 0;
    for turn in &kept.turns {
        let pieces = pieces(&turn.answer, pictures, draw, library);
        pictures += pictures_in(core::iter::once(turn.answer.as_str())).len() as u32;
        shown.turns.push(ShownTurn { question: turn.question.clone(), pieces });
    }
    shown
}

pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(request) = msg;
    let result = match request.wanted {
        Wording::Page { draw } => Ok(LinkAnswer::Page(page(request.page, draw, library))),
        // An emptied page has no pictures.
        Wording::Picture(_) if request.page.deleted.is_some() => Err("No such page.".to_string()),
        Wording::Picture(number) => pictures_in(request.page.turns.iter().map(|t| t.answer.as_str()))
            .into_iter()
            .nth(number as usize)
            .map(|(kind, source)| LinkAnswer::Picture(PagePicture { kind, source }))
            .ok_or_else(|| "No such picture.".to_string()),
    };
    (state, vec![Out::RequestsReply(WordingReply { id: request.id, result })])
}
