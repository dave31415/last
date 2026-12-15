#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

mod owner;
mod pictures;

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{name_from, Answer, Conversation, ConversationId, Library, LinkAnswer, LinkLine, LinkOp, LinkRequest, Outcome, PublicPage, Reader, ReaderId, Reply, Settings, Turn, TurnsRequest, TurnsWanted, Version};

const NOT_YET: &str = "This answer can't be found in the conversation yet. Try again in a moment.";
const NO_LINK: &str = "No such public link.";
const NO_PAGE: &str = "This page isn't here: the link may be mistyped, or it was taken down.";
const OWNER_ONLY: &str = "Only the owner can do that.";
const SIGN_IN: &str = "Sign in to do that.";

struct Kept {
    key: String,
    maker: ReaderId,
    conversation: ConversationId,
    up_to: u32,
    page: PublicPage,
    /// Its place among the front page's examples, if the owner chose it.
    example: Option<u64>,
    /// How many times a visitor has opened it.
    views: u64,
}
shared::stored!(struct Kept { key, maker, conversation, up_to, page, example, views });

/// A preview or a link waiting for saved to give the turns.
struct Waiting {
    request: u64,
    now: u64,
    maker: ReaderId,
    conversation: ConversationId,
    up_to: u32,
    version: Version,
    /// The key the link will have; None for a preview.
    key: Option<String>,
}
shared::stored!(struct Waiting { request, now, maker, conversation, up_to, version, key });

#[derive(Default)]
pub struct State {
    /// In the order they were made.
    pages: Vec<Kept>,
    last_request: u64,
    waiting: BTreeMap<u64, Waiting>,
}
shared::stored!(struct State { pages, last_request, waiting });

impl State {
    /// How many pages are kept, emptied ones included.
    pub fn pages(&self) -> usize {
        self.pages.len()
    }
}

/// Links into the app's side panel, `[words](#place)`, become their words: a visitor cannot open the library.
fn plain_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('[') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match inner_link(&rest[1..]) {
            Some((label, len)) => {
                out.push_str(&label);
                rest = &rest[1 + len..];
            }
            None => {
                out.push('[');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// If `after` (what follows a `[`) is the rest of a link into the app: its words, and how long it is.
fn inner_link(after: &str) -> Option<(String, usize)> {
    let mut label = String::new();
    let mut chars = after.char_indices();
    let close = loop {
        match chars.next()? {
            (_, '\\') => label.push(chars.next()?.1),
            (i, ']') => break i,
            (_, c) => label.push(c),
        }
    };
    let target = after[close + 1..].strip_prefix("(#")?;
    Some((label, close + 3 + target.find(')')? + 1))
}

/// One turn as a page holds it: the question and the one answer shown, and nothing else kept about it.
fn bare(turn: Turn, answer: &str) -> Turn {
    let outcome = match turn.outcome {
        Outcome::Failed(_) => Outcome::Failed(String::new()),
        other => other,
    };
    Turn { question: turn.question, asked_at: turn.asked_at, answer: plain_links(answer), extended: None, short: None, lookups: Vec::new(), read: Vec::new(), settings: Settings::default(), timing: None, cost_micros: None, outcome }
}

/// The page for what saved gave: earlier questions with their regular answers, the last in the version asked for.
fn page_of(conversation: Conversation, up_to: u32, version: Version, now: u64) -> Option<PublicPage> {
    let mut turns = conversation.turns;
    turns.truncate(up_to as usize + 1);
    if turns.len() != up_to as usize + 1 {
        return None;
    }
    let last = turns.pop()?;
    if last.answer.trim().is_empty() {
        return None; // stopped, or failed
    }
    let has = |text: &Option<String>| text.as_ref().filter(|t| !t.trim().is_empty()).cloned();
    let (version, shown) = match version {
        Version::Extended => has(&last.extended).map(|t| (Version::Extended, t)),
        Version::Short => has(&last.short).map(|t| (Version::Short, t)),
        Version::Regular => None,
    }
    .unwrap_or_else(|| (Version::Regular, last.answer.clone()));
    let mut shown_turns: Vec<Turn> = turns.into_iter().filter(|t| !t.answer.trim().is_empty()).map(|t| { let a = t.answer.clone(); bare(t, &a) }).collect();
    shown_turns.push(bare(last, &shown));
    Some(PublicPage { title: shown_turns[0].question.clone(), made: now, version, turns: shown_turns, deleted: false })
}

fn line(kept: &Kept) -> LinkLine {
    LinkLine { key: kept.key.clone(), title: kept.page.title.clone(), made: kept.page.made, example: kept.example.is_some(), deleted: kept.page.deleted }
}

fn links(lines: Vec<LinkLine>) -> Result<Answer, String> {
    Ok(Answer::Link(LinkAnswer::Links(lines)))
}

fn ask_saved(mut state: State, reader: Reader, waiting: Waiting) -> (State, Vec<Out>) {
    state.last_request += 1;
    let wanted = TurnsWanted::One { conversation: waiting.conversation.clone(), up_to: Some(waiting.up_to) };
    state.waiting.insert(state.last_request, waiting);
    let id = state.last_request;
    (state, vec![Out::Turns(TurnsRequest { id, reader, wanted })])
}

/// Saved has answered: show the preview, or keep the page and give its key.
fn finish(state: &mut State, w: Waiting, given: Result<Vec<Conversation>, String>) -> Result<Answer, String> {
    let conversation = given?.into_iter().find(|c| c.id == w.conversation).ok_or(NOT_YET)?;
    let page = page_of(conversation, w.up_to, w.version, w.now).ok_or(NOT_YET)?;
    let Some(key) = w.key else { return Ok(Answer::Link(LinkAnswer::Preview(page))) };
    let same = |k: &&Kept| k.maker == w.maker && k.conversation == w.conversation && k.up_to == w.up_to && k.page.version == page.version && k.page.turns == page.turns;
    if let Some(already) = state.pages.iter().find(same) {
        return Ok(Answer::Link(LinkAnswer::Made(already.key.clone())));
    }
    if state.pages.iter().any(|k| k.key == key) {
        return Err("That link could not be made. Try again.".to_string());
    }
    state.pages.push(Kept { key: key.clone(), maker: w.maker, conversation: w.conversation, up_to: w.up_to, page, example: None, views: 0 });
    Ok(Answer::Link(LinkAnswer::Made(key)))
}

pub fn step(mut state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let LinkRequest { id, now, reader, op } = match msg {
        In::Removed(gone) => {
            for kept in state.pages.iter_mut().filter(|k| k.conversation == gone.conversation) {
                kept.page.turns.clear();
                kept.page.title.clear();
                kept.page.deleted = true;
                kept.example = None;
            }
            return (state, vec![]);
        }
        In::TurnsReply(reply) => {
            let Some(w) = state.waiting.remove(&reply.id) else { return (state, vec![]) };
            let request = w.request;
            let result = finish(&mut state, w, reply.result);
            return (state, vec![Out::RequestsReply(Reply { id: request, result })]);
        }
        In::Everyone(request) => {
            let reply = owner::everyone(&state, request);
            return (state, vec![Out::EveryoneReply(reply)]);
        }
        In::Requests(req) => req,
    };
    let result = match (op, reader) {
        (LinkOp::Examples, _) => {
            let mut chosen: Vec<&Kept> = state.pages.iter().filter(|k| k.example.is_some()).collect();
            chosen.sort_by_key(|k| k.example);
            links(chosen.into_iter().map(line).collect())
        }
        (LinkOp::Page { key }, _) => match state.pages.iter_mut().find(|k| k.key == key) {
            Some(kept) => {
                kept.views += 1; // counted for the owner's list
                Ok(Answer::Link(LinkAnswer::Page(kept.page.clone())))
            }
            None => Err(NO_PAGE.to_string()),
        },
        (LinkOp::Picture { key, wanted }, _) => match state.pages.iter().find(|k| k.key == key && !k.page.deleted) {
            Some(kept) => pictures::answer(&kept.page.turns, wanted, library).map(|text| Answer::Link(LinkAnswer::Picture(text))),
            None => Err("No such page.".to_string()),
        },
        (_, None) => Err(SIGN_IN.to_string()),
        (LinkOp::Preview { conversation, up_to, version }, Some(reader)) => {
            let waiting = Waiting { request: id, now, maker: reader.id, conversation, up_to, version, key: None };
            return ask_saved(state, reader, waiting);
        }
        (LinkOp::Make { conversation, up_to, version, random }, Some(reader)) => match name_from(&random) {
            Some(key) => {
                let waiting = Waiting { request: id, now, maker: reader.id, conversation, up_to, version, key: Some(key) };
                return ask_saved(state, reader, waiting);
            }
            None => Err("That link could not be made. Try again.".to_string()),
        },
        (LinkOp::Mine, Some(reader)) => {
            // Newest first; of two made at the same moment, the later one first.
            let mut mine: Vec<&Kept> = state.pages.iter().rev().filter(|k| k.maker == reader.id).collect();
            mine.sort_by_key(|k| core::cmp::Reverse(k.page.made));
            links(mine.into_iter().map(line).collect())
        }
        (LinkOp::TakeDown { key }, Some(reader)) => match state.pages.iter().position(|k| k.key == key && (reader.owner || k.maker == reader.id)) {
            Some(at) => {
                state.pages.remove(at);
                Ok(Answer::Done)
            }
            None => Err(NO_LINK.to_string()),
        },
        (LinkOp::SetExample { .. }, Some(reader)) if !reader.owner => Err(OWNER_ONLY.to_string()),
        (LinkOp::SetExample { key, shown }, Some(_)) => {
            let next = state.pages.iter().filter_map(|k| k.example).max().unwrap_or(0) + 1;
            match state.pages.iter_mut().find(|k| k.key == key && !(shown && k.page.deleted)) {
                Some(kept) => {
                    kept.example = if shown { kept.example.or(Some(next)) } else { None };
                    Ok(Answer::Done)
                }
                None => Err(NO_LINK.to_string()),
            }
        }
    };
    (state, vec![Out::RequestsReply(Reply { id, result })])
}
