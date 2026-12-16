#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{Caller, In, Out};

use alloc::string::String;
use alloc::vec::Vec;
use shared::{Answer, AnswerSeen, ConversationId, FeedbackAnswer, FeedbackEntry, FeedbackKind, FeedbackOp, FeedbackRequest, Reply, DAY};

/// The longest message or comment, and the longest copy of an answer, in characters.
pub const MAX_TEXT: usize = 4000;
/// The longest question, in characters.
pub const MAX_QUESTION: usize = 2000;
/// How many of their own entries a reader is shown, newest first.
pub const MOST_MINE: usize = 500;
/// How many entries the owner is shown, newest first.
pub const MOST_ALL: usize = 1000;
/// How far back the owner's list goes when no number of days is given, and the most it may go.
pub const ALL_DAYS: u32 = 365;
pub const MOST_DAYS: u32 = 3650;

#[derive(Default)]
pub struct State {
    /// Oldest first. An entry's number is its place here, counted from 1; nothing is ever removed.
    entries: Vec<FeedbackEntry>,
}
shared::stored!(struct State { entries });

impl State {
    /// How many entries are kept.
    pub fn count(&self) -> usize {
        self.entries.len()
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let In::Requests(who, request) = msg;
    let id = request.id;
    let result = handle(&mut state, request);
    (state, alloc::vec![Out::RequestsReply(who, Reply { id, result })])
}

fn handle(state: &mut State, request: FeedbackRequest) -> Result<Answer, String> {
    let FeedbackRequest { now, reader, name, username, op, .. } = request;
    match op {
        FeedbackOp::Message { kind, text, about } => {
            if text.is_empty() {
                return Err("Write a message first.".into());
            }
            fits(&text, MAX_TEXT, "message")?;
            let about = about.unwrap_or(AnswerSeen { conversation: None, question: String::new(), answer: String::new() });
            fits_answer(&about)?;
            let kind = if kind == FeedbackKind::Answer { FeedbackKind::Other } else { kind };
            let about = AnswerSeen { question: one(&about.question), ..about };
            Ok(keep(state, now, reader.id, name, username, kind, about, None, one(&text)))
        }
        FeedbackOp::Note { about, rating, text } => {
            let rating = rating.filter(|r| (1..=5).contains(r));
            if about.question.is_empty() {
                return Err("A note is about an answer: the question is missing.".into());
            }
            if rating.is_none() && text.trim().is_empty() {
                return Err("Choose how useful it was, or write a comment.".into());
            }
            fits_answer(&about)?;
            fits(&text, MAX_TEXT, "comment")?;
            let about = AnswerSeen { question: one(&about.question), ..about };
            Ok(keep(state, now, reader.id, name, username, FeedbackKind::Answer, about, rating, one(&text)))
        }
        FeedbackOp::Mine => {
            let mine = state.entries.iter().rev().filter(|e| e.reader == reader.id);
            Ok(entries(mine.take(MOST_MINE)))
        }
        FeedbackOp::OnAnswer { question, conversation } => {
            let (question, conversation) = (one(&question), well_formed(conversation));
            let notes = state.entries.iter().filter(|e| {
                e.reader == reader.id && e.kind == FeedbackKind::Answer && e.question == question
                    && (conversation.is_none() || e.conversation == conversation)
            });
            Ok(entries(notes))
        }
        FeedbackOp::All { days, open_only } => {
            owner(reader.owner)?;
            let days = days.unwrap_or(ALL_DAYS).clamp(1, MOST_DAYS) as u64;
            let since = now.saturating_sub(days * DAY);
            let recent = state.entries.iter().rev().filter(|e| e.at > since && !(open_only && e.dealt_with));
            Ok(entries(recent.take(MOST_ALL)))
        }
        FeedbackOp::MarkDealtWith { entry, dealt_with } => {
            owner(reader.owner)?;
            let place = usize::try_from(entry).ok().and_then(|n| n.checked_sub(1));
            match place.and_then(|i| state.entries.get_mut(i)) {
                Some(kept) => {
                    kept.dealt_with = dealt_with;
                    Ok(Answer::Done)
                }
                None => Err("No such feedback.".into()),
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn keep(state: &mut State, at: u64, reader: u64, name: String, username: String, kind: FeedbackKind, about: AnswerSeen, rating: Option<u8>, text: String) -> Answer {
    let entry = state.entries.len() as u64 + 1;
    let AnswerSeen { conversation, question, answer } = about;
    // Only what looks like a conversation's name is kept; anything else is dropped.
    let conversation = well_formed(conversation);
    state.entries.push(FeedbackEntry { entry, at, reader, name, username, kind, conversation, question, answer, rating, text, dealt_with: false });
    Answer::Feedback(FeedbackAnswer::Kept(entry))
}

fn entries<'a>(kept: impl Iterator<Item = &'a FeedbackEntry>) -> Answer {
    Answer::Feedback(FeedbackAnswer::Entries(kept.cloned().collect()))
}

fn owner(is_owner: bool) -> Result<(), String> {
    if is_owner { Ok(()) } else { Err("Only the owner can do that.".into()) }
}

fn fits(text: &str, most: usize, what: &str) -> Result<(), String> {
    if text.chars().count() > most {
        return Err(alloc::format!("The {what} is too long: {most} characters at most."));
    }
    Ok(())
}

fn fits_answer(about: &AnswerSeen) -> Result<(), String> {
    fits(&about.question, MAX_QUESTION, "question")?;
    fits(&about.answer, MAX_TEXT, "answer")
}

/// A text on one line: runs of spaces and line breaks made one space, none at either end.
fn one(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A conversation's name: 1 to 100 letters, digits, `_` or `-`.
fn well_formed(conversation: Option<ConversationId>) -> Option<ConversationId> {
    conversation.filter(|c| {
        let n = c.chars().count();
        (1..=100).contains(&n) && c.chars().all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-')
    })
}
