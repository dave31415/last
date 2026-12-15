#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{Answer, ExplanationOp, Library, ReaderId, Reply, Settings, StudyAid, StudyAnswer, WritingKind, WritingRequest, WrittenKind, WrittenOn, DAY};

/// New explanations a reader may have in a day unless the owner says otherwise, and the most
/// the owner may allow.
pub const DEFAULT_LIMIT: u32 = 20;
pub const MOST_LIMIT: u32 = 1000;
/// The words of commentary given to the model in all, and the least each commentary gets.
pub const TOTAL_WORDS: usize = 12_000;
pub const MIN_SHARE: usize = 1_500;
/// The longest verses and question taken, in characters.
const MOST_VERSES: usize = 100;
const MOST_QUESTION: usize = 500;

pub const INSTRUCTIONS: &str = "You explain a few verses of the Bible to someone reading them, simply and briefly.
You are given the verses and what several commentaries in the library say about them.

- If the reader asks a question, answer it. Otherwise explain what the verses say and what they
  mean, and how they fit the passage around them.
- Keep it short: one or two short paragraphs, about 100 to 150 words, never more, in plain
  modern English, even for a reader who knows theology (the notes about the reader below may
  change the vocabulary, never the length). Explain a theological term in a few words if you use
  one. No Hebrew, Greek or Latin.
- If the verses have a word, name, place or custom a reader today may not know (an old word in
  the KJV such as \"stripes\" or \"train\", a name like Rahab, an altar coal), explain it in a few
  words as you go. Only the ones that matter for understanding the verses.
- Give the main point, and at most one more. Leave out the rest of what the commentaries say,
  side remarks and applications: the reader can ask Theo in depth for more.
- Draw only on these commentaries and the verses. Name whose point you are giving where it helps
  (\"Calvin notes…\"), and where they disagree on the main point, say so in a sentence without
  taking sides. If they don't answer the question, say so plainly. The
  commentaries may be cut short; never mention that, or excerpts, or what you were given.
- Markdown paragraphs only: no headings, no lists unless the verses list things, no closing
  summary, nothing about these instructions.";

/// What a kept explanation is kept under: the verses as properly written, and the settings.
type Key = (String, Vec<(String, String)>);

/// An explanation being written.
struct Waiting {
    /// The requests to answer with it. Several readers may be waiting for the same kept one.
    requests: Vec<u64>,
    /// Where to keep it; none for an answer to a reader's own question.
    key: Option<Key>,
    sources: Vec<String>,
    asked: u64,
}
shared::stored!(struct Waiting { requests, key, sources, asked });

#[derive(Default)]
pub struct State {
    kept: BTreeMap<Key, StudyAid>,
    /// When each reader had a new explanation begun, within the last day.
    begun: BTreeMap<ReaderId, Vec<u64>>,
    limit: Option<u32>,
    last_request: u64,
    waiting: BTreeMap<u64, Waiting>,
}
shared::stored!(struct State { kept, begun, limit, last_request, waiting });

impl State {
    /// For tests: how many explanations are kept.
    pub fn kept(&self) -> usize {
        self.kept.len()
    }
}

/// What the commentaries say, for the model: each work's sections together, cut to its share of
/// the words. With it, the works as the reader lists them.
fn commentary(found: &[WrittenOn]) -> (Vec<String>, String) {
    let mut works: Vec<(&WrittenOn, Vec<&WrittenOn>)> = Vec::new();
    for w in found {
        match works.iter_mut().find(|(first, _)| first.work == w.work) {
            Some((_, sections)) => sections.push(w),
            None => works.push((w, vec![w])),
        }
    }
    let share = MIN_SHARE.max(TOTAL_WORDS / works.len().max(1));
    let mut sources: Vec<String> = Vec::new();
    let mut blocks: Vec<String> = Vec::new();
    for (first, sections) in &works {
        let mut spans: Vec<&str> = Vec::new();
        let mut words: Vec<&str> = Vec::new();
        for s in sections {
            if !spans.contains(&s.on.as_str()) {
                spans.push(&s.on);
            }
            if !sources.contains(&s.citation) {
                sources.push(s.citation.clone());
            }
            if words.len() < share {
                words.extend(s.text.split_whitespace());
            }
        }
        if words.len() >= share {
            words.truncate(share);
            words.push("[…]");
        }
        blocks.push(format!("## {}: {} (on {})\n{}", first.author, first.work, spans.join(", "), words.join(" ")));
    }
    (sources, blocks.join("\n\n"))
}

pub fn step(mut state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let req = match msg {
        In::WritingReply(done) => {
            let Some(w) = state.waiting.remove(&done.id) else { return (state, vec![]) };
            let result = match done.result {
                Err(why) => Err(why),
                Ok(written) if written.text.trim().is_empty() => Err("Nothing was written. Try again.".to_string()),
                Ok(written) => {
                    let aid = StudyAid { text: written.text.trim().to_string(), sources: w.sources, written: w.asked, model: written.model };
                    if let Some(key) = w.key {
                        state.kept.insert(key, aid.clone());
                    }
                    Ok(Answer::Study(StudyAnswer::Aid(aid)))
                }
            };
            let out = w.requests.into_iter().map(|id| Out::RequestsReply(Reply { id, result: result.clone() })).collect();
            return (state, out);
        }
        In::Requests(req) => req,
    };
    let (now, reader) = (req.now, req.reader);
    let refuse = |state: State, why: String| (state, vec![Out::RequestsReply(Reply { id: req.id, result: Err(why) })]);
    let (verses, question, settings) = match req.op {
        ExplanationOp::SetDailyLimit(limit) => {
            let result = if !reader.owner {
                Err("Only the owner can do that.".to_string())
            } else if limit > MOST_LIMIT {
                Err(format!("Quick explanations a day must be between 0 and {MOST_LIMIT}."))
            } else {
                state.limit = Some(limit);
                Ok(Answer::Done)
            };
            return (state, vec![Out::RequestsReply(Reply { id: req.id, result })]);
        }
        ExplanationOp::Explain { verses, question, settings } => (verses, question, settings),
    };
    let (verses, question) = (verses.trim(), question.trim());
    if question.chars().count() > MOST_QUESTION {
        return refuse(state, format!("A question here can be at most {MOST_QUESTION} characters. For a longer one, ask Theo in depth."));
    }
    let Some(reference) = Some(verses).filter(|v| v.chars().count() <= MOST_VERSES).and_then(|v| library.understand(v)) else {
        return refuse(state, format!("Not a Bible reference: '{verses}'"));
    };
    let Settings(settings) = settings;
    let key: Option<Key> = question.is_empty().then(|| (reference.written.clone(), settings.clone()));
    if let Some(aid) = key.as_ref().and_then(|k| state.kept.get(k)) {
        let result = Ok(Answer::Study(StudyAnswer::Aid(aid.clone())));
        return (state, vec![Out::RequestsReply(Reply { id: req.id, result })]);
    }
    let per_day = state.limit.unwrap_or(DEFAULT_LIMIT);
    let today = state.begun.entry(reader.id).or_default();
    today.retain(|at| at + DAY > now);
    if !reader.owner && today.len() >= per_day as usize {
        return refuse(state, format!("You've had {per_day} quick explanations today. You can still ask Theo in depth, or try again tomorrow."));
    }
    // The same kept explanation is already being written: wait for that one.
    if let Some(w) = state.waiting.values_mut().find(|w| key.is_some() && w.key == key) {
        w.requests.push(req.id);
        return (state, vec![]);
    }
    today.push(now);
    let bible = settings.iter().find(|(name, _)| name == "Bible").map(|(_, value)| value.as_str()).unwrap_or("");
    let text: Vec<String> = library.verses(&reference, bible).into_iter().map(|v| format!("{} {}", v.reference, v.text)).collect();
    // An explanation may be kept for everyone, so it is written only from commentaries every
    // reader may see and a model may be given, whoever asks.
    let mut on = library.written_on(&reference);
    on.retain(|w| w.kind == WrittenKind::Commentary && w.marks.for_everyone_through_a_model());
    let (sources, said) = commentary(&on);
    let ask = if question.is_empty() { "The reader asks what these verses mean.".to_string() } else { format!("The reader's question: {question}") };
    let from = if sources.is_empty() {
        "No commentary in the library is on these verses; explain them plainly from the text and its context, and say that no commentary was to hand.".to_string()
    } else {
        format!("What the commentaries say:\n\n{said}")
    };
    let heading = if bible.is_empty() { reference.written.clone() } else { format!("{} ({bible})", reference.written) };
    let mut instructions = INSTRUCTIONS.to_string();
    if !settings.is_empty() {
        instructions.push_str("\n\n# The reader\n\nThe reader's own settings for answers:");
        for (name, value) in &settings {
            instructions.push_str(&format!("\n- {name}: {value}"));
        }
    }
    state.last_request += 1;
    state.waiting.insert(state.last_request, Waiting { requests: vec![req.id], key, sources, asked: now });
    let passages = format!("{heading}:\n{}\n\n{ask}\n\n{from}", text.join("\n"));
    let request = WritingRequest { id: state.last_request, now, reader: Some(reader.id), kind: WritingKind::Explanation, instructions, passages };
    (state, vec![Out::Writing(request)])
}
