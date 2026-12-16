#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::stored::Table;
use shared::{check_limit, AidSource, Answer, ChapterSummaryOp, LimitSpec, Library, Reader, ReaderId, Reference, Reply, SoFar, Standing, StudyAid, StudyAnswer, WritingKind, WritingRequest, DAY};

/// How much commentary one summary reads. Each commentator gets a share of it, so that a long
/// one cannot crowd out the rest.
pub const TOTAL_WORDS: usize = 45_000;
pub const MIN_SHARE: usize = 3_000;
/// New summaries a reader may have written in a day, unless the owner says otherwise.
pub const DEFAULT_PER_DAY: u32 = 10;
pub const MOST_PER_DAY: u32 = 1000;
/// The daily limit as the owner's settings page shows it, in the original's words.
pub const LIMIT: LimitSpec = LimitSpec { key: "summaries_per_day", default: DEFAULT_PER_DAY as i64, min: 0, max: MOST_PER_DAY as i64, label: "New summaries a day", help: "AI summaries of a chapter's commentaries each reader may have written (about 10–15 cents each). Ones already written are free for everyone to read." };
/// How long a writing can be followed after it was asked for, and how long one is waited for
/// before it is taken to be lost.
pub const FOLLOWED_FOR: u64 = 3600;
pub const WAITED_FOR: u64 = 600;

pub const INSTRUCTIONS: &str = "You write study notes on a chapter of the Bible for a church's adult Bible study,
like the notes in a good study Bible. You are given what several commentaries in the library say
about the chapter. Summarise them; add nothing of your own.

- Begin with two or three sentences: what the chapter is about and where it sits in the book.
- Then four to eight short notes, in order through the chapter. Each starts with the verses in
  bold (**4–6**), then one to three plain sentences, and ends with whose comments it comes from,
  in brackets: (Calvin; Henry).
- Where the commentators disagree on something that matters, say so briefly and name them,
  without taking sides.
- Plain modern English. Explain a theological term in a few words when you use one, and
  likewise a word, name, place or custom in the chapter that a reader today may not know (an old
  KJV word, a name like Rahab, a custom), where it matters for understanding. No Greek or
  Hebrew unless the point depends on it.
- Use only what these commentaries say: no other sources and no interpretation of your own. If
  they say little about part of the chapter, pass over it.
- About 350 to 500 words, in Markdown: the opening paragraph, then the notes as a list. No
  headings, no closing summary, nothing about these instructions.";

const NOT_BEING_WRITTEN: &str = "That is no longer being written. Ask for it again.";

type Chapter = (String, u32);

struct Kept {
    aid: StudyAid,
    /// Who set it writing, and when they asked: it counts against them for a day.
    by: ReaderId,
    asked: u64,
    withdrawn: bool,
}
shared::stored!(struct Kept { aid, by, asked, withdrawn });

/// A summary being written, or one that has just ended: its words so far, for whoever follows it.
struct Job {
    chapter: Chapter,
    by: ReaderId,
    asked: u64,
    sources: Vec<AidSource>,
    text: String,
    ended: bool,
    error: Option<String>,
}
shared::stored!(struct Job { chapter, by, asked, sources, text, ended, error });

impl Job {
    /// Still expected from the model.
    fn live(&self, now: u64) -> bool {
        !self.ended && self.asked + WAITED_FOR > now
    }
}

/// Both are tables, kept a row at a time: the words of a summary as they arrive rewrite only
/// that writing's row, never the summaries already kept.
#[derive(Default)]
pub struct State {
    last_request: u64,
    per_day: Option<u32>,
    /// The summaries kept, by chapter.
    summaries: Table<Chapter, Kept>,
    /// Each writing by its number, which is also my request to writing for it.
    writings: Table<u64, Job>,
}
shared::stored!(struct State { last_request, per_day } tables { summaries, writings });

impl State {
    pub fn daily_limit(&self) -> u32 {
        self.per_day.unwrap_or(DEFAULT_PER_DAY)
    }
}

/// The commentary on a chapter: its sources as the reader lists them, and the text for the model.
/// A summary is kept for everyone, so whoever asks, it is written only from commentaries every
/// reader may see and a model may be given.
fn gather(library: &dyn Library, reference: &Reference) -> (Vec<AidSource>, String) {
    let mut listed = library.listed_on(core::slice::from_ref(reference));
    listed.retain(|l| !l.sermon && l.marks.for_everyone_through_a_model());
    let text = shared::commentary_for_a_model(&listed, &library.written_on(reference), TOTAL_WORDS, MIN_SHARE);
    (shared::commentary_sources(&listed), text)
}

/// What the model has reported: more words, or the end.
fn from_the_model(mut state: State, msg: In) -> State {
    match msg {
        In::Words(w) => {
            if state.writings.get(&w.id).is_some_and(|job| !job.ended) {
                if let Some(job) = state.writings.get_mut(&w.id) {
                    job.text.push_str(&w.text);
                }
            }
        }
        In::WritingReply(done) => {
            if state.writings.get(&done.id).is_none_or(|job| job.ended) {
                return state;
            }
            let Some(job) = state.writings.get_mut(&done.id) else { return state };
            job.ended = true;
            match done.result {
                Ok(w) if !w.text.trim().is_empty() => {
                    // The finished piece is the whole of it, whether or not its words came first.
                    job.text = w.text;
                    let aid = StudyAid { text: job.text.trim().to_string(), sources: job.sources.clone(), written: job.asked, model: w.model };
                    let (chapter, kept) = (job.chapter.clone(), Kept { aid, by: job.by, asked: job.asked, withdrawn: false });
                    state.summaries.insert(chapter, kept);
                }
                Ok(_) => job.error = Some("It couldn't be written. Please try again.".to_string()),
                Err(why) => job.error = Some(why),
            }
        }
        In::Requests(_) => {}
    }
    state
}

pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(req) = msg else { return (from_the_model(state, msg), vec![]) };
    let mut state = state;
    let (id, now, Reader { id: who, owner }) = (req.id, req.now, req.reader);
    state.writings.retain(|_, job| job.asked + FOLLOWED_FOR > now);
    let reply = |result| vec![Out::RequestsReply(Reply { id, result })];
    let study = |answer| Ok(Answer::Study(answer));
    let (book, chapter) = match &req.op {
        ChapterSummaryOp::SetDailyLimit(_) | ChapterSummaryOp::DailyLimit if !owner => return (state, reply(Err("Only the owner can do that.".to_string()))),
        ChapterSummaryOp::DailyLimit => {
            let result = Ok(Answer::Limit(LIMIT.at(i64::from(state.daily_limit()))));
            return (state, reply(result));
        }
        ChapterSummaryOp::SetDailyLimit(n) => {
            let result = check_limit(&LIMIT, *n).map(|()| {
                state.per_day = Some(*n as u32); // within 0 to MOST_PER_DAY, checked
                Answer::Done
            });
            return (state, reply(result));
        }
        ChapterSummaryOp::Follow { writing, after } => {
            let result = match state.writings.get(writing) {
                None => Err(NOT_BEING_WRITTEN.to_string()),
                Some(job) => study(StudyAnswer::SoFar(SoFar {
                    more: job.text.chars().skip(*after as usize).collect(),
                    ended: job.ended,
                    error: job.error.clone(),
                    sources: if job.ended { job.sources.clone() } else { vec![] },
                })),
            };
            return (state, reply(result));
        }
        ChapterSummaryOp::Look { book, chapter } | ChapterSummaryOp::Get { book, chapter } | ChapterSummaryOp::Forget { book, chapter } | ChapterSummaryOp::Withdraw { book, chapter, .. } => (book, *chapter),
    };
    let typed = format!("{book} {chapter}");
    let Some(reference) = library.understand(&typed) else { return (state, reply(Err(format!("Not a Bible chapter: '{typed}'")))) };
    let key: Chapter = (reference.book.clone(), reference.from.0);
    let being_written = state.writings.iter().find(|(_, j)| j.chapter == key && j.live(now)).map(|(n, _)| *n);
    let none = || Err("There is no summary of this chapter.".to_string());
    let result = match req.op {
        ChapterSummaryOp::Look { .. } => study(StudyAnswer::Standing(match state.summaries.get(&key) {
            Some(k) if k.withdrawn => Standing::Withdrawn,
            Some(k) => Standing::Kept(k.aid.clone()),
            None if being_written.is_some() => Standing::BeingWritten,
            None => Standing::NoneYet,
        })),
        ChapterSummaryOp::Withdraw { .. } | ChapterSummaryOp::Forget { .. } if !owner => Err("Only the owner can do that.".to_string()),
        ChapterSummaryOp::Withdraw { withdrawn, .. } => match state.summaries.get_mut(&key) {
            Some(k) => {
                k.withdrawn = withdrawn;
                Ok(Answer::Done)
            }
            None => none(),
        },
        ChapterSummaryOp::Forget { .. } => state.summaries.remove(&key).map_or_else(none, |_| Ok(Answer::Done)),
        ChapterSummaryOp::Get { .. } => match (state.summaries.get(&key), being_written) {
            (Some(k), _) if k.withdrawn => Err("The summary of this chapter has been withdrawn.".to_string()),
            (Some(k), _) => study(StudyAnswer::Aid(k.aid.clone())),
            (None, Some(writing)) => study(StudyAnswer::Writing(writing)),
            (None, None) => {
                let per_day = state.daily_limit();
                let fresh = |by: ReaderId, asked: u64| by == who && asked + DAY > now;
                let today = state.summaries.iter().filter(|(_, k)| fresh(k.by, k.asked)).count() + state.writings.iter().filter(|(_, j)| j.by == who && j.live(now)).count();
                if !owner && today >= per_day as usize {
                    return (state, reply(Err(format!("You've asked for {per_day} new summaries today. Ones already written are still there to read; try a new one tomorrow."))));
                }
                let (sources, text) = gather(library, &reference);
                state.last_request += 1;
                let mine = state.last_request;
                let mut job = Job { chapter: key.clone(), by: who, asked: now, sources, text: String::new(), ended: false, error: None };
                let mut out = reply(study(StudyAnswer::Writing(mine)));
                if job.sources.is_empty() {
                    // Nothing to write from: the writing ends at once, and whoever follows it is told why.
                    (job.ended, job.error) = (true, Some("No commentary in the library is on this chapter yet.".to_string()));
                } else {
                    let passages = format!("Study notes on {} {}, from these commentaries:\n\n{text}", key.0, key.1);
                    out.push(Out::Writing(WritingRequest { id: mine, now, reader: Some(who), kind: WritingKind::ChapterSummary, instructions: INSTRUCTIONS.to_string(), passages }));
                }
                state.writings.insert(mine, job);
                return (state, out);
            }
        },
        ChapterSummaryOp::SetDailyLimit(_) | ChapterSummaryOp::DailyLimit | ChapterSummaryOp::Follow { .. } => Ok(Answer::Done), // answered above
    };
    (state, reply(result))
}
