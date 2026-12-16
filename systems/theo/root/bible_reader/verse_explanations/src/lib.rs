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
use shared::stored::Table;
use shared::{check_limit, AidSource, Answer, ExplanationOp, LimitSpec, Library, ReaderId, Reply, SoFar, StudyAid, StudyAnswer, WritingKind, WritingRequest, DAY};

/// New explanations a reader may have in a day unless the owner says otherwise, and the most
/// the owner may allow.
pub const DEFAULT_LIMIT: u32 = 20;
pub const MOST_LIMIT: u32 = 1000;
/// The daily limit as the owner's settings page shows it, in the original's words.
pub const LIMIT: LimitSpec = LimitSpec { key: "explains_per_day", default: DEFAULT_LIMIT as i64, min: 0, max: MOST_LIMIT as i64, label: "Quick explanations a day", help: "Ask Theo on verses chosen in the Bible reader: a short explanation from the commentaries (a few cents each). Separate from the questions a day; ones already written for the same verses are free." };
/// The words of commentary given to the model in all, and the least each commentary gets.
pub const TOTAL_WORDS: usize = 12_000;
pub const MIN_SHARE: usize = 1_500;
/// How long a writing can be followed after it was asked for, and how long one is waited for
/// before it is taken to be lost.
pub const FOLLOWED_FOR: u64 = 3600;
pub const WAITED_FOR: u64 = 600;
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

/// What a kept explanation is kept under: the verses as the reader gave them, and the reader's
/// four choices (about you, church background, lens, Bible), as the original keeps them.
type Key = (String, Vec<(String, String)>);

const NOT_BEING_WRITTEN: &str = "That is no longer being written. Ask for it again.";

/// An explanation being written, or one that has just ended: its words so far, for whoever
/// follows it.
struct Job {
    /// Where to keep it; none for an answer to a reader's own question.
    key: Option<Key>,
    /// Whose it is, and the question they put (empty: what do these verses mean?).
    by: ReaderId,
    question: String,
    sources: Vec<AidSource>,
    asked: u64,
    text: String,
    ended: bool,
    error: Option<String>,
}
shared::stored!(struct Job { key, by, question, sources, asked, text, ended, error });

/// The explanations and the writings are tables, kept a row at a time: the words of an
/// explanation as they arrive rewrite only that writing's row.
#[derive(Default)]
pub struct State {
    /// When each reader had a new explanation begun, within the last day.
    begun: BTreeMap<ReaderId, Vec<u64>>,
    limit: Option<u32>,
    last_request: u64,
    explanations: Table<Key, StudyAid>,
    /// Each writing by its number, which is also my request to writing for it.
    writings: Table<u64, Job>,
}
shared::stored!(struct State { begun, limit, last_request } tables { explanations, writings });

impl State {
    /// For tests: how many explanations are kept.
    pub fn kept(&self) -> usize {
        self.explanations.len()
    }
}

/// What the model has reported: more words, or the end.
fn from_the_model(mut state: State, msg: In) -> State {
    let id = match &msg {
        In::Words(w) => w.id,
        In::WritingReply(done) => done.id,
        In::Requests(_) => return state,
    };
    if state.writings.get(&id).is_none_or(|job| job.ended) {
        return state;
    }
    let Some(job) = state.writings.get_mut(&id) else { return state };
    match msg {
        In::Words(w) => job.text.push_str(&w.text),
        In::WritingReply(done) => {
            job.ended = true;
            match done.result {
                Err(why) => job.error = Some(why),
                Ok(written) if written.text.trim().is_empty() => job.error = Some("Nothing was written. Try again.".to_string()),
                Ok(written) => {
                    // The finished piece is the whole of it, whether or not its words came first.
                    job.text = written.text;
                    if let Some(key) = job.key.clone() {
                        let aid = StudyAid { text: job.text.trim().to_string(), sources: job.sources.clone(), written: job.asked, model: written.model };
                        state.explanations.insert(key, aid);
                    }
                }
            }
        }
        In::Requests(_) => {}
    }
    state
}

pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(req) = msg else { return (from_the_model(state, msg), vec![]) };
    let mut state = state;
    let (now, reader) = (req.now, req.reader);
    state.writings.retain(|_, job| job.asked + FOLLOWED_FOR > now);
    let refuse = |state: State, why: String| (state, vec![Out::RequestsReply(Reply { id: req.id, result: Err(why) })]);
    let (verses, question, settings) = match req.op {
        ExplanationOp::SetDailyLimit(_) | ExplanationOp::DailyLimit if !reader.owner => return refuse(state, "Only the owner can do that.".to_string()),
        ExplanationOp::DailyLimit => {
            let result = Ok(Answer::Limit(LIMIT.at(i64::from(state.limit.unwrap_or(DEFAULT_LIMIT)))));
            return (state, vec![Out::RequestsReply(Reply { id: req.id, result })]);
        }
        ExplanationOp::SetDailyLimit(limit) => {
            let result = check_limit(&LIMIT, limit).map(|()| {
                state.limit = Some(limit as u32); // within 0 to MOST_LIMIT, checked
                Answer::Done
            });
            return (state, vec![Out::RequestsReply(Reply { id: req.id, result })]);
        }
        ExplanationOp::Follow { writing, after } => {
            // An answer to a reader's own question is that reader's alone.
            let result = match state.writings.get(&writing).filter(|job| job.key.is_some() || job.by == reader.id) {
                None => Err(NOT_BEING_WRITTEN.to_string()),
                Some(job) => Ok(Answer::Study(StudyAnswer::SoFar(SoFar {
                    more: job.text.chars().skip(after as usize).collect(),
                    ended: job.ended,
                    error: job.error.clone(),
                    sources: if job.ended { job.sources.clone() } else { vec![] },
                }))),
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
    // The reader's four choices, as the original keeps an explanation under them: an unknown
    // choice is the default, and the shelves play no part.
    let chosen = shared::reader_wording::chosen(&settings);
    let choices = [("audience", chosen.audience.0), ("tradition", chosen.tradition.map_or("", |t| t.id)), ("lens", chosen.lens.0), ("bible", chosen.bible.0)];
    let key: Option<Key> = question.is_empty().then(|| (verses.to_string(), choices.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect()));
    if let Some(aid) = key.as_ref().and_then(|k| state.explanations.get(k)) {
        let result = Ok(Answer::Study(StudyAnswer::Aid(aid.clone())));
        return (state, vec![Out::RequestsReply(Reply { id: req.id, result })]);
    }
    let per_day = state.limit.unwrap_or(DEFAULT_LIMIT);
    let today = state.begun.entry(reader.id).or_default();
    today.retain(|at| at + DAY > now);
    if !reader.owner && today.len() >= per_day as usize {
        return refuse(state, format!("You've had {per_day} quick explanations today. You can still ask Theo in depth, or try again tomorrow."));
    }
    // The same explanation is already being written, or this reader's same question is being
    // answered: follow that one.
    let same = |job: &Job| job.key == key && job.question == question && (key.is_some() || job.by == reader.id);
    let under_way = state.writings.iter().find(|(_, job)| !job.ended && job.asked + WAITED_FOR > now && same(job)).map(|(writing, _)| *writing);
    if let Some(writing) = under_way {
        let result = Ok(Answer::Study(StudyAnswer::Writing(writing)));
        return (state, vec![Out::RequestsReply(Reply { id: req.id, result })]);
    }
    state.begun.entry(reader.id).or_default().push(now);
    let bible = chosen.bible.0;
    let text: Vec<String> = library.verses(&reference, bible).into_iter().map(|v| format!("{}:{} {}", v.chapter, v.verse, v.text)).collect();
    // An explanation may be kept for everyone, so it is written only from commentaries every
    // reader may see and a model may be given, whoever asks.
    let mut listed = library.listed_on(core::slice::from_ref(&reference));
    listed.retain(|l| !l.sermon && l.marks.for_everyone_through_a_model());
    let (sources, said) = (shared::commentary_sources(&listed), shared::commentary_for_a_model(&listed, &library.written_on(&reference), TOTAL_WORDS, MIN_SHARE));
    let ask = if question.is_empty() { "The reader asks what these verses mean.".to_string() } else { format!("The reader's question: {question}") };
    let from = if sources.is_empty() {
        "No commentary in the library is on these verses; explain them plainly from the text and its context, and say that no commentary was to hand.".to_string()
    } else {
        format!("What the commentaries say:\n\n{said}")
    };
    // As the original: the reference as the reader gave it, and who the reader is in the
    // original's own words, without the note on their Bible.
    let heading = format!("{verses} ({})", bible.to_uppercase());
    let who = chosen.section(false);
    let instructions = if who.is_empty() { INSTRUCTIONS.to_string() } else { format!("{INSTRUCTIONS}\n\n{who}") };
    state.last_request += 1;
    let writing = state.last_request;
    state.writings.insert(writing, Job { key, by: reader.id, question: question.to_string(), sources, asked: now, text: String::new(), ended: false, error: None });
    let passages = format!("{heading}:\n{}\n\n{ask}\n\n{from}", text.join("\n"));
    let request = WritingRequest { id: writing, now, reader: Some(reader.id), kind: WritingKind::Explanation, instructions, passages };
    (state, vec![Out::RequestsReply(Reply { id: req.id, result: Ok(Answer::Study(StudyAnswer::Writing(writing))) }), Out::Writing(request)])
}
