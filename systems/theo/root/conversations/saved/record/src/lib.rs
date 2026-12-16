#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{Caller, In, Out};

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{Answer, AskKind, Conversation, Outcome, ConversationId, ConversationLine, ConversationRemoved, FinishedAnswer, LiveChat, LiveChatOp, LiveChatRequest, Reader, ReaderId, Reply, SavedAnswer, SavedOp, ShortVersion, Turn, TurnsReply, TurnsWanted};

const NO_SUCH: &str = "No such conversation";
const CANNOT_CONTINUE: &str = "That conversation can't be continued (its transcript is missing).";
const OWNER_ONLY: &str = "Only the owner can do that.";
const STOPPED: &str = "The answer was stopped.";
const NO_ANSWER: &str = "No answer was written to this question.";
const BEYOND: &str = "Beyond your library";
/// A title is at most this many characters.
const TITLE: usize = 50;
const SMALL: [&str; 15] = ["a", "an", "and", "the", "of", "to", "in", "on", "for", "or", "with", "by", "about", "what", "how"];

struct Kept {
    owner: ReaderId,
    conversation: Conversation,
}
shared::stored!(struct Kept { owner, conversation });

/// What a request to answering was for.
enum Waiting {
    Continue { request: u64 },
    Delete { request: u64, conversation: ConversationId, now: u64 },
}
shared::stored!(enum Waiting { Continue { request }, Delete { request, conversation, now } });

#[derive(Default)]
pub struct State {
    kept: BTreeMap<ConversationId, Kept>,
    last_request: u64,
    waiting: BTreeMap<u64, Waiting>,
}
shared::stored!(struct State { kept, last_request, waiting });

impl State {
    /// Whether any kept question, answer, extended or short version contains these words. For the contract tests.
    pub fn holds_words(&self, words: &str) -> bool {
        self.kept.values().flat_map(|k| &k.conversation.turns).any(|t| t.question.contains(words) || t.answer.contains(words) || t.extended.as_deref().is_some_and(|e| e.contains(words)) || t.short.as_deref().is_some_and(|s| s.contains(words)))
    }
}

/// A title from a conversation's first question: without a leading instruction ("Briefly: ..."), cut at a word, with "…".
fn short_title(question: &str) -> String {
    let mut q = question.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((lead, rest)) = q.split_once(": ") {
        let plain = lead.starts_with(|c: char| c.is_ascii_alphabetic()) && lead.chars().all(|c| c.is_ascii_alphabetic() || " ,'".contains(c));
        if plain && lead.len() <= 41 && lead.split(' ').filter(|w| !w.is_empty()).count() <= 5 && !rest.is_empty() {
            q = rest.to_string();
        }
    }
    let mut chars: Vec<char> = q.chars().collect();
    if let Some(first) = chars.first_mut() {
        *first = first.to_uppercase().next().unwrap_or(*first);
    }
    if chars.len() <= TITLE {
        return chars.into_iter().collect();
    }
    // The first sentence, if it is a question or exclamation that fits.
    if let Some(end) = (12..=TITLE).find(|&n| matches!(chars.get(n), Some('?' | '!')) && chars.get(n + 1) == Some(&' ')) {
        return chars[..=end].iter().collect();
    }
    let cut: String = chars[..=TITLE].iter().collect();
    let mut words: Vec<&str> = cut.split(' ').filter(|w| !w.is_empty()).collect();
    words.pop(); // the word the limit cut
    while words.len() > 1 && words.last().is_some_and(|w| SMALL.contains(&w.to_lowercase().trim_matches([',', ';', ':']))) {
        words.pop();
    }
    let title = if words.is_empty() { chars[..TITLE].iter().collect() } else { words.join(" ") };
    title.trim_end_matches([',', ';', ':', '.', '-', '—']).to_string() + "…"
}

/// The "Beyond your library" notes in one answer, each from its heading to the next heading, rule or Sources.
fn wishes(text: &str, out: &mut Vec<String>) {
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        if !["**", "## ", "- **"].iter().any(|mark| line.strip_prefix(mark).is_some_and(|rest| rest.starts_with(BEYOND))) {
            continue;
        }
        let mut note = line.to_string();
        while let Some(next) = lines.next_if(|l| !["<details", "## ", "---", "**Sources"].iter().any(|end| l.starts_with(end))) {
            note = note + "\n" + next;
        }
        if note.trim().chars().count() > 40 {
            out.push(note.trim().to_string());
        }
    }
}

fn keep(state: &mut State, f: FinishedAnswer) {
    let kept = state.kept.entry(f.conversation.clone()).or_insert_with(|| Kept { owner: f.reader, conversation: Conversation { id: f.conversation.clone(), title: short_title(&f.question), started: f.asked_at, turns: vec![] } });
    if kept.owner != f.reader {
        return;
    }
    if let (AskKind::Deeper, Some(turn)) = (f.kind, kept.conversation.turns.last_mut()) {
        if f.answer.trim().is_empty() {
            return; // a go-deeper that wrote nothing: the answer stays as it was
        }
        turn.extended = Some(f.answer);
        for lookup in f.lookups {
            if !turn.lookups.contains(&lookup) {
                turn.lookups.push(lookup);
            }
        }
        for passage in f.read {
            if !turn.read.contains(&passage) {
                turn.read.push(passage);
            }
        }
        if let Some(cost) = f.cost_micros {
            turn.cost_micros = Some(turn.cost_micros.unwrap_or(0).saturating_add(cost));
        }
        return;
    }
    kept.conversation.turns.push(Turn { question: f.question, asked_at: f.asked_at, answer: f.answer, extended: None, short: None, lookups: f.lookups, read: f.read, settings: f.settings, timing: Some(f.timing), cost_micros: f.cost_micros, outcome: f.outcome, reused: Some(f.reused), short_unknown: vec![] });
}

fn keep_short(state: &mut State, s: ShortVersion) {
    let Some(kept) = state.kept.get_mut(&s.conversation).filter(|k| k.owner == s.reader) else { return };
    if s.text.trim().is_empty() {
        return;
    }
    for turn in kept.conversation.turns.iter_mut().filter(|t| t.question.trim() == s.question.trim()) {
        turn.short = Some(s.text.clone());
        turn.short_unknown = s.unknown_citations.clone();
    }
}

/// This reader's conversations, newest first.
fn own(state: &State, reader: ReaderId) -> Vec<&Conversation> {
    let mut mine: Vec<&Conversation> = state.kept.values().filter(|k| k.owner == reader).map(|k| &k.conversation).collect();
    mine.sort_by(|a, b| b.started.cmp(&a.started));
    mine
}

/// The conversation, only if it is this reader's. Missing and someone else's look the same.
fn mine<'a>(state: &'a State, reader: &Reader, id: &str) -> Result<&'a Conversation, String> {
    state.kept.get(id).filter(|k| k.owner == reader.id).map(|k| &k.conversation).ok_or_else(|| NO_SUCH.to_string())
}

/// When the conversation's last answer ended, in seconds.
fn last_answered(c: &Conversation) -> u64 {
    c.turns.iter().map(|t| t.asked_at + t.timing.as_ref().map_or(0, |t| t.total_ms / 1000)).max().unwrap_or(c.started)
}

/// A conversation as it is opened: a question with no answer says why, in the original's words
/// (stopped, or no answer written), whatever went wrong; one with an answer says nothing went wrong.
fn as_shown(c: &Conversation) -> Conversation {
    let mut c = c.clone();
    for t in &mut c.turns {
        t.outcome = match (t.answer.trim().is_empty(), &t.outcome) {
            (false, _) => Outcome::Finished,
            (true, Outcome::Stopped) => Outcome::Failed(STOPPED.to_string()),
            (true, _) => Outcome::Failed(NO_ANSWER.to_string()),
        };
    }
    c
}

fn ask_answering(state: &mut State, waiting: Waiting, now: u64, reader: Reader, op: LiveChatOp) -> Vec<Out> {
    state.last_request += 1;
    state.waiting.insert(state.last_request, waiting);
    vec![Out::LiveChats(LiveChatRequest { id: state.last_request, now, reader, op })]
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let req = match msg {
        In::Finished(finished) => {
            keep(&mut state, finished);
            return (state, vec![]);
        }
        In::ShortVersions(short) => {
            keep_short(&mut state, short);
            return (state, vec![]);
        }
        In::Turns(caller, req) => {
            let result = match req.wanted {
                TurnsWanted::All => Ok(own(&state, req.reader.id).into_iter().cloned().collect()),
                TurnsWanted::One { conversation, up_to } => mine(&state, &req.reader, &conversation).map(|c| {
                    let mut c = c.clone();
                    c.turns.truncate(up_to.map_or(usize::MAX, |n| n as usize + 1));
                    vec![c]
                }),
            };
            return (state, vec![Out::TurnsReply(caller, TurnsReply { id: req.id, result })]);
        }
        In::LiveChatsReply(reply) => {
            let mut out = vec![];
            let (id, result) = match (state.waiting.remove(&reply.id), reply.result) {
                (None, _) => return (state, out),
                (Some(Waiting::Continue { request }), Ok(LiveChat::Opened(chat))) => (request, Ok(Answer::Saved(SavedAnswer::Chat(chat)))),
                (Some(Waiting::Delete { request, conversation, now }), Ok(LiveChat::LetGo)) => {
                    if state.kept.remove(&conversation).is_some() {
                        out.push(Out::Removed(ConversationRemoved { conversation, at: now }));
                    }
                    (request, Ok(Answer::Done))
                }
                (Some(Waiting::Continue { request }), Ok(_)) => (request, Err(CANNOT_CONTINUE.to_string())),
                (Some(Waiting::Delete { request, .. }), Ok(_)) => (request, Err("The conversation could not be deleted.".to_string())),
                (Some(Waiting::Continue { request } | Waiting::Delete { request, .. }), Err(why)) => (request, Err(why)),
            };
            out.push(Out::RequestsReply(Reply { id, result }));
            return (state, out);
        }
        In::Requests(req) => req,
    };
    let result = match req.op {
        SavedOp::List => {
            // The most recently answered first, as the original lists its files by when each was last written.
            let mut mine = own(&state, req.reader.id);
            mine.sort_by_key(|c| core::cmp::Reverse(last_answered(c)));
            Ok(SavedAnswer::List(mine.into_iter().map(|c| ConversationLine { id: c.id.clone(), title: c.title.clone(), started: c.started }).collect()))
        }
        SavedOp::Open { conversation } => mine(&state, &req.reader, &conversation).map(|c| SavedAnswer::Conversation(as_shown(c))),
        SavedOp::Continue { conversation, random, settings } => match mine(&state, &req.reader, &conversation) {
            Err(_) => Err(CANNOT_CONTINUE.to_string()),
            Ok(_) => {
                let out = ask_answering(&mut state, Waiting::Continue { request: req.id }, req.now, req.reader, LiveChatOp::Continue { conversation, random, settings });
                return (state, out);
            }
        },
        SavedOp::Delete { conversation } => match mine(&state, &req.reader, &conversation) {
            Err(why) => Err(why),
            Ok(_) => {
                let out = ask_answering(&mut state, Waiting::Delete { request: req.id, conversation: conversation.clone(), now: req.now }, req.now, req.reader, LiveChatOp::LetGo { conversation });
                return (state, out);
            }
        },
        SavedOp::WishedBooks if !req.reader.owner => Err(OWNER_ONLY.to_string()),
        SavedOp::WishedBooks => {
            let mut all: Vec<&Conversation> = state.kept.values().map(|k| &k.conversation).collect();
            all.sort_by_key(|c| c.started);
            let mut notes = vec![];
            for turn in all.into_iter().flat_map(|c| &c.turns) {
                wishes(&turn.answer, &mut notes);
                wishes(turn.extended.as_deref().unwrap_or(""), &mut notes);
            }
            Ok(SavedAnswer::WishedBooks(notes))
        }
    };
    (state, vec![Out::RequestsReply(Reply { id: req.id, result: result.map(Answer::Saved) })])
}
