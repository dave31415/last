#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use shared::{Answer, Conversation, Reply, SavedAnswer, SearchMatch, SearchRequest, Turn, TurnsRequest, TurnsWanted};

/// The most matches one search gives.
pub const LIMIT: usize = 50;
/// The marks put round each matched word of a snippet; the browser turns them into emphasis.
pub const MARK_START: char = '\u{2}';
pub const MARK_END: char = '\u{3}';
/// How many words a snippet holds, and how many of them come before the first match.
const SNIPPET_WORDS: usize = 24;
const WORDS_BEFORE: usize = 8;

/// Only the searches waiting for the record's reply.
#[derive(Default)]
pub struct State {
    next: u64,
    waiting: BTreeMap<u64, SearchRequest>,
}
shared::stored!(struct State { next, waiting });

impl State {
    /// How many searches are waiting for the record.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let mut out = Vec::new();
    match msg {
        In::Requests(req) => {
            if units(&req.words).is_empty() {
                out.push(found(req.id, Vec::new()));
            } else {
                state.next += 1;
                out.push(Out::Turns(TurnsRequest { id: state.next, reader: req.reader.clone(), wanted: TurnsWanted::All }));
                state.waiting.insert(state.next, req);
            }
        }
        In::TurnsReply(reply) => {
            if let Some(req) = state.waiting.remove(&reply.id) {
                out.push(match reply.result {
                    Ok(conversations) => found(req.id, search(&req, conversations)),
                    Err(why) => Out::RequestsReply(Reply { id: req.id, result: Err(why) }),
                });
            }
        }
    }
    (state, out)
}

fn found(id: u64, matches: Vec<SearchMatch>) -> Out {
    Out::RequestsReply(Reply { id, result: Ok(Answer::Saved(SavedAnswer::Found(matches))) })
}

/// The matches in these conversations: the newest conversation first, its questions in order.
fn search(req: &SearchRequest, mut conversations: Vec<Conversation>) -> Vec<SearchMatch> {
    let wanted = units(&req.words);
    conversations.retain(|c| req.from.is_none_or(|from| c.started >= from) && req.to.is_none_or(|to| c.started < to));
    conversations.sort_by(|a, b| b.started.cmp(&a.started));
    let mut matches = Vec::new();
    for c in &conversations {
        for (i, turn) in c.turns.iter().enumerate() {
            if matches.len() == LIMIT {
                return matches;
            }
            if let Some((snippet, marks)) = snippet_if_matching(turn, &wanted, req.questions_only) {
                matches.push(SearchMatch {
                    conversation: c.id.clone(),
                    title: c.title.clone(),
                    started: c.started,
                    turn: i as u32,
                    question: turn.question.clone(),
                    snippet,
                    marks,
                });
            }
        }
    }
    matches
}

/// One thing the reader typed: a word, or the words of a "quoted phrase", which must follow one
/// another. `prefix`: the last word is still being typed, so it matches the start of a word.
struct Unit {
    words: Vec<String>,
    prefix: bool,
}

/// A word of a text, in small letters, with where it starts and ends.
struct Word {
    start: usize,
    end: usize,
    text: String,
}

fn words(text: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push(Word { start: s, end: i, text: text[s..i].to_lowercase() });
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(Word { start: s, end: text.len(), text: text[s..].to_lowercase() });
    }
    out
}

/// What the reader typed, as the things to find. Punctuation is only a break between words.
fn units(typed: &str) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::new();
    let mut last_is_phrase = false;
    let parts: Vec<&str> = typed.split('"').collect();
    for (i, part) in parts.iter().enumerate() {
        let quoted = i % 2 == 1 && i + 1 < parts.len();
        let pieces: Vec<&str> = if quoted {
            alloc::vec![*part]
        } else {
            part.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’')).collect()
        };
        for piece in pieces {
            let found: Vec<String> = words(piece).into_iter().map(|w| w.text).collect();
            if !found.is_empty() {
                out.push(Unit { words: found, prefix: false });
                last_is_phrase = quoted;
            }
        }
    }
    let typing = typed.chars().last().is_some_and(|c| !c.is_whitespace());
    if let Some(last) = out.last_mut() {
        last.prefix = typing && !last_is_phrase;
    }
    out
}

/// Which words of a text are part of a match of this unit.
fn hits(text: &[Word], unit: &Unit) -> Vec<usize> {
    let n = unit.words.len();
    let mut out = Vec::new();
    for at in 0..(text.len() + 1).saturating_sub(n) {
        let same = unit.words.iter().enumerate().all(|(k, w)| {
            let have = &text[at + k].text;
            if unit.prefix && k + 1 == n { have.starts_with(w.as_str()) } else { have == w }
        });
        if same {
            out.extend(at..at + n);
        }
    }
    out
}

/// A turn's snippet if every unit is found in it, and the words that matched (as the original:
/// those marked in the snippet, and those found in the question); None if it does not match.
fn snippet_if_matching(turn: &Turn, wanted: &[Unit], questions_only: bool) -> Option<(String, Vec<String>)> {
    let read: Vec<&str> = turn.read.iter().map(|p| p.citation.as_str()).collect();
    let read = read.join("\n");
    let none = String::new();
    let bodies = [&turn.answer, turn.extended.as_ref().unwrap_or(&none), turn.short.as_ref().unwrap_or(&none), &read];
    let bodies: Vec<String> = bodies.iter().map(|b| plain(b)).collect();
    let body_words: Vec<Vec<Word>> = bodies.iter().map(|b| words(b)).collect();
    let question = words(&turn.question);
    let mut marked: Vec<BTreeSet<usize>> = bodies.iter().map(|_| BTreeSet::new()).collect();
    let mut marks: BTreeSet<String> = BTreeSet::new();
    for unit in wanted {
        let in_question = hits(&question, unit);
        marks.extend(in_question.iter().map(|&k| question[k].text.clone()));
        let mut found = !in_question.is_empty();
        if !questions_only {
            for (i, text) in body_words.iter().enumerate() {
                let at = hits(text, unit);
                found |= !at.is_empty();
                marked[i].extend(at);
            }
        }
        if !found {
            return None;
        }
    }
    // The first version of the answer with a match; else the answer's beginning.
    let i = marked.iter().position(|m| !m.is_empty()).unwrap_or(0);
    let snippet = snippet(&bodies[i], &body_words[i], &marked[i]);
    for between in snippet.split(MARK_START).skip(1) {
        let word = between.split(MARK_END).next().unwrap_or("").to_lowercase();
        if !word.trim().is_empty() {
            marks.insert(word);
        }
    }
    Some((snippet, marks.into_iter().collect()))
}

/// A few words of `text` around its first marked word, the marked words between the two marks.
fn snippet(text: &str, all: &[Word], marked: &BTreeSet<usize>) -> String {
    let first = marked.iter().next().copied().unwrap_or(0);
    let start = first.saturating_sub(WORDS_BEFORE);
    let end = all.len().min(start + SNIPPET_WORDS);
    let mut raw = String::new();
    for k in start..end {
        if k > start {
            raw.push_str(&text[all[k - 1].end..all[k].start]);
        }
        if marked.contains(&k) {
            raw.push(MARK_START);
        }
        raw.push_str(&text[all[k].start..all[k].end]);
        if marked.contains(&k) {
            raw.push(MARK_END);
        }
    }
    let mut out = String::from(if start > 0 { "…" } else { "" });
    out.push_str(&raw.split_whitespace().collect::<Vec<&str>>().join(" "));
    if end < all.len() {
        out.push('…');
    }
    out
}

/// A text without Markdown's emphasis, code, heading and link marks.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let rest = line.trim_start_matches('#');
        let line = if rest.len() < line.len() && rest.starts_with(' ') { &rest[1..] } else { line };
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '*' | '`' | '[' => {}
                ']' if chars.peek() == Some(&'(') => {
                    for d in chars.by_ref() {
                        if d == ')' {
                            break;
                        }
                    }
                }
                _ => out.push(c),
            }
        }
        out.push('\n');
    }
    out
}
