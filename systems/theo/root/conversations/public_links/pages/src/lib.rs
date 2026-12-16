#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

mod owner;

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::stored::Table;
use shared::{Answer, Conversation, ConversationId, LinkAnswer, LinkLine, LinkOp, LinkRequest, LookRequest, PublicTurn, Reader, ReaderId, Reply, Snapshot, TurnsRequest, TurnsWanted, Wording, WordingRequest};

const NOT_YET: &str = "This answer can't be found in the conversation yet. Try again in a moment.";
const NO_LINK: &str = "No such public link.";
const NO_PAGE: &str = "This page isn't here: the link may be mistyped, or it was taken down.";
const NO_SUCH_PAGE: &str = "No such page.";
const NOT_MADE: &str = "That link could not be made. Try again.";
const OWNER_ONLY: &str = "Only the owner can do that.";
const SIGN_IN: &str = "Sign in to do that.";
/// What a key is written in: no 0 or o, no 1, l or i, so it is easy to read out or retype.
const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";

struct Kept {
    maker: ReaderId,
    conversation: ConversationId,
    made: u64,
    /// Its place among all links ever made: of two made in the same second, the later is higher.
    order: u64,
    /// Empty once the conversation was deleted.
    turns: Vec<PublicTurn>,
    /// Its place among the front page's examples, if the owner chose it.
    example: Option<u64>,
    /// When its conversation was deleted, if it was.
    deleted: Option<u64>,
}
shared::stored!(struct Kept { maker, conversation, made, order, turns, example, deleted });

/// A preview or a link waiting for saved to give the turns.
struct Waiting {
    request: u64,
    now: u64,
    maker: ReaderId,
    conversation: ConversationId,
    question: String,
    /// Publish it; otherwise only preview.
    publish: bool,
    earlier: bool,
    extended: bool,
    random: Vec<u8>,
}
shared::stored!(struct Waiting { request, now, maker, conversation, question, publish, earlier, extended, random });

#[derive(Default)]
pub struct State {
    /// Every link, by its key.
    links: Table<String, Kept>,
    /// How many times each page was opened, by its key. Apart from the links, so that counting
    /// one more does not write a page's words again.
    views: Table<String, u64>,
    last_request: u64,
    last_order: u64,
    waiting: BTreeMap<u64, Waiting>,
    /// Requests handed to showing or lookups: my number for each, and the visitor's request.
    handed: BTreeMap<u64, u64>,
}
shared::stored!(struct State { last_request, last_order, waiting, handed } tables { links, views });

impl State {
    /// How many pages are kept, emptied ones included.
    pub fn pages(&self) -> usize {
        self.links.len()
    }
    /// Whether these words are anywhere in what is kept of the pages.
    pub fn holds(&self, words: &str) -> bool {
        self.links.iter().any(|(_, k)| k.turns.iter().any(|t| t.question.contains(words) || t.answer.contains(words)))
    }
}

/// A new key from random bytes: 8 characters, each equally likely, and not one already in use.
fn new_key(random: &[u8], links: &Table<String, Kept>) -> Option<String> {
    // 248 is 8 times 31: bytes above it are passed over so that no character is favoured.
    let letters: Vec<u8> = random.iter().filter(|b| **b < 248).map(|b| ALPHABET[(*b % 31) as usize]).collect();
    letters.chunks_exact(8).map(|c| c.iter().map(|b| *b as char).collect::<String>()).find(|k| !links.contains_key(k))
}

/// The turns to publish for the answer to `question` (its latest asking): the answered questions
/// before it too, each with its regular answer. Questions that were stopped or failed are passed over.
fn choose(conversation: Conversation, question: &str, extended: bool) -> Option<Vec<PublicTurn>> {
    let answered: Vec<_> = conversation.turns.into_iter().filter(|t| !t.answer.trim().is_empty()).collect();
    let at = answered.iter().rposition(|t| t.question.trim() == question.trim())?;
    let mut chosen: Vec<PublicTurn> = answered[..at].iter().map(|t| PublicTurn { question: t.question.trim().to_string(), answer: t.answer.trim().to_string() }).collect();
    let last = &answered[at];
    let deeper = last.extended.as_ref().filter(|d| extended && !d.trim().is_empty());
    chosen.push(PublicTurn { question: last.question.trim().to_string(), answer: deeper.unwrap_or(&last.answer).trim().to_string() });
    Some(chosen)
}

fn line(key: &str, kept: &Kept, views: &Table<String, u64>) -> LinkLine {
    LinkLine {
        key: key.to_string(),
        title: kept.turns.first().map(|t| t.question.clone()).unwrap_or_default(),
        // An emptied page still counts as one question, with no words.
        questions: kept.turns.len().max(1) as u32,
        last: kept.turns.last().map(|t| t.question.clone()).unwrap_or_default(),
        made: kept.made,
        views: views.get(&key.to_string()).copied().unwrap_or(0),
        conversation: kept.conversation.clone(),
        example: kept.example,
        deleted: kept.deleted,
    }
}

fn links(lines: Vec<LinkLine>) -> Result<Answer, String> {
    Ok(Answer::Link(LinkAnswer::Links(lines)))
}

fn ask_saved(mut state: State, reader: Reader, waiting: Waiting) -> (State, Vec<Out>) {
    state.last_request += 1;
    let wanted = TurnsWanted::One { conversation: waiting.conversation.clone(), up_to: None };
    state.waiting.insert(state.last_request, waiting);
    let id = state.last_request;
    (state, vec![Out::Turns(TurnsRequest { id, reader, wanted })])
}

/// Saved has answered: show the preview, or keep the page and give its key.
fn finish(state: &mut State, w: Waiting, given: Result<Vec<Conversation>, String>) -> Result<Answer, String> {
    let conversation = given?.into_iter().find(|c| c.id == w.conversation).ok_or(NOT_YET)?;
    let mut turns = choose(conversation, &w.question, w.extended).ok_or(NOT_YET)?;
    if !w.publish {
        return Ok(Answer::Link(LinkAnswer::Preview(turns.into_iter().map(|t| t.question).collect())));
    }
    if !w.earlier {
        turns = turns.split_off(turns.len() - 1);
    }
    if let Some((key, _)) = state.links.iter().find(|(_, k)| k.maker == w.maker && k.turns == turns) {
        return Ok(Answer::Link(LinkAnswer::Made(key.clone())));
    }
    let key = new_key(&w.random, &state.links).ok_or(NOT_MADE)?;
    state.last_order += 1;
    state.links.insert(key.clone(), Kept { maker: w.maker, conversation: w.conversation, made: w.now, order: state.last_order, turns, example: None, deleted: None });
    Ok(Answer::Link(LinkAnswer::Made(key)))
}

fn snapshot(key: &str, kept: &Kept) -> Snapshot {
    Snapshot { key: key.to_string(), made: kept.made, turns: kept.turns.clone(), deleted: kept.deleted }
}

/// Hand a visitor's request on to showing or lookups, remembering whose reply theirs will be.
fn hand_on(mut state: State, request: u64, make: impl FnOnce(u64) -> Out) -> (State, Vec<Out>) {
    state.last_request += 1;
    state.handed.insert(state.last_request, request);
    let out = make(state.last_request);
    (state, vec![out])
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let LinkRequest { id, now, reader, op } = match msg {
        In::Removed(gone) => {
            let emptied: Vec<String> = state.links.iter().filter(|(_, k)| k.conversation == gone.conversation && k.deleted.is_none()).map(|(key, _)| key.clone()).collect();
            for key in emptied {
                if let Some(kept) = state.links.get_mut(&key) {
                    kept.turns.clear();
                    kept.example = None;
                    kept.deleted = Some(gone.at);
                }
            }
            return (state, vec![]);
        }
        In::TurnsReply(reply) => {
            let Some(w) = state.waiting.remove(&reply.id) else { return (state, vec![]) };
            let request = w.request;
            let result = finish(&mut state, w, reply.result);
            return (state, vec![Out::RequestsReply(Reply { id: request, result })]);
        }
        In::WordingReply(reply) => {
            let Some(request) = state.handed.remove(&reply.id) else { return (state, vec![]) };
            return (state, vec![Out::RequestsReply(Reply { id: request, result: reply.result.map(Answer::Link) })]);
        }
        In::LookingReply(reply) => {
            let Some(request) = state.handed.remove(&reply.id) else { return (state, vec![]) };
            return (state, vec![Out::RequestsReply(Reply { id: request, result: reply.result.map(Answer::Browse) })]);
        }
        In::Everyone(request) => {
            let reply = owner::everyone(&state, request);
            return (state, vec![Out::EveryoneReply(reply)]);
        }
        In::Requests(req) => req,
    };
    let result = match (op, reader) {
        (LinkOp::Examples, _) => {
            let mut chosen: Vec<(&String, &Kept)> = state.links.iter().filter(|(_, k)| k.example.is_some()).collect();
            chosen.sort_by_key(|(_, k)| k.example);
            links(chosen.into_iter().map(|(key, k)| line(key, k, &state.views)).collect())
        }
        (LinkOp::Page { key, draw }, _) => match state.links.get(&key).map(|kept| snapshot(&key, kept)) {
            Some(page) => {
                let seen = state.views.get(&key).copied().unwrap_or(0);
                state.views.insert(key, seen + 1);
                return hand_on(state, id, |id| Out::Wording(WordingRequest { id, page, wanted: Wording::Page { draw } }));
            }
            None => Err(NO_PAGE.to_string()),
        },
        (LinkOp::Picture { key, number }, _) => match state.links.get(&key).filter(|k| k.deleted.is_none()).map(|kept| snapshot(&key, kept)) {
            Some(page) => return hand_on(state, id, |id| Out::Wording(WordingRequest { id, page, wanted: Wording::Picture(number) })),
            None => Err(NO_SUCH_PAGE.to_string()),
        },
        (LinkOp::Look { key, wanted }, _) => match state.links.get(&key).filter(|k| k.deleted.is_none()) {
            Some(kept) => {
                let answers = kept.turns.iter().map(|t| t.answer.clone()).collect();
                return hand_on(state, id, |id| Out::Looking(LookRequest { id, answers, wanted }));
            }
            None => Err(NO_SUCH_PAGE.to_string()),
        },
        (_, None) => Err(SIGN_IN.to_string()),
        (LinkOp::Preview { conversation, question }, Some(reader)) => {
            let waiting = Waiting { request: id, now, maker: reader.id, conversation, question, publish: false, earlier: true, extended: false, random: Vec::new() };
            return ask_saved(state, reader, waiting);
        }
        (LinkOp::Make { conversation, question, earlier, extended, random }, Some(reader)) => {
            let waiting = Waiting { request: id, now, maker: reader.id, conversation, question, publish: true, earlier, extended, random };
            return ask_saved(state, reader, waiting);
        }
        (LinkOp::Mine { conversation }, Some(reader)) => {
            // Newest first; of two made in the same second, the later one first.
            let mut mine: Vec<(&String, &Kept)> = state.links.iter().filter(|(_, k)| k.maker == reader.id && conversation.as_ref().is_none_or(|c| *c == k.conversation)).collect();
            mine.sort_by_key(|(_, k)| core::cmp::Reverse((k.made, k.order)));
            links(mine.into_iter().map(|(key, k)| line(key, k, &state.views)).collect())
        }
        (LinkOp::TakeDown { key }, Some(reader)) => match state.links.get(&key).is_some_and(|k| reader.owner || k.maker == reader.id) {
            true => {
                state.links.remove(&key);
                state.views.remove(&key);
                Ok(Answer::Done)
            }
            false => Err(NO_LINK.to_string()),
        },
        (LinkOp::SetExample { .. }, Some(reader)) if !reader.owner => Err(OWNER_ONLY.to_string()),
        (LinkOp::SetExample { key, shown }, Some(_)) => {
            let next = state.links.iter().filter_map(|(_, k)| k.example).max().unwrap_or(0) + 1;
            match state.links.get(&key).is_some_and(|k| !(shown && k.deleted.is_some())) {
                true => {
                    if let Some(kept) = state.links.get_mut(&key) {
                        kept.example = if shown { kept.example.or(Some(next)) } else { None };
                    }
                    Ok(Answer::Done)
                }
                false => Err(NO_LINK.to_string()),
            }
        }
    };
    (state, vec![Out::RequestsReply(Reply { id, result })])
}
