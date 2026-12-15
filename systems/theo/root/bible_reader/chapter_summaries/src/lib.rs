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
use shared::{Answer, ChapterSummaryOp, Library, Reader, ReaderId, Reference, Reply, Standing, StudyAid, StudyAnswer, WritingKind, WritingRequest, WrittenKind, DAY};

/// How much commentary one summary reads. Each commentator gets a share of it, so that a long
/// one cannot crowd out the rest.
pub const TOTAL_WORDS: usize = 45_000;
pub const MIN_SHARE: usize = 3_000;
/// New summaries a reader may have written in a day, unless the owner says otherwise.
pub const DEFAULT_PER_DAY: u32 = 10;
pub const MOST_PER_DAY: u32 = 1000;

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

type Chapter = (String, u32);

struct Kept {
    aid: StudyAid,
    /// Who set it writing, and when they asked: it counts against them for a day.
    by: ReaderId,
    asked: u64,
    withdrawn: bool,
}
shared::stored!(struct Kept { aid, by, asked, withdrawn });

/// A summary being written.
struct Job {
    chapter: Chapter,
    by: ReaderId,
    asked: u64,
    sources: Vec<String>,
    /// The requests to answer when it arrives.
    waiting: Vec<u64>,
}
shared::stored!(struct Job { chapter, by, asked, sources, waiting });

#[derive(Default)]
pub struct State {
    kept: BTreeMap<Chapter, Kept>,
    /// My request to writing -> what it is writing.
    writing: BTreeMap<u64, Job>,
    last_request: u64,
    per_day: Option<u32>,
}
shared::stored!(struct State { kept, writing, last_request, per_day });

impl State {
    pub fn daily_limit(&self) -> u32 {
        self.per_day.unwrap_or(DEFAULT_PER_DAY)
    }
}

/// The commentary on a passage: the sources as the reader lists them, and the text for the
/// model, each work's sections together and cut to its share of the words.
/// A summary is kept for everyone, so whoever asks, it is written only from commentaries every
/// reader may see and a model may be given.
fn gather(library: &dyn Library, reference: &Reference) -> (Vec<String>, String) {
    let mut items = library.written_on(reference);
    items.retain(|i| i.kind == WrittenKind::Commentary && i.marks.for_everyone_through_a_model());
    let mut works: Vec<(&str, &str)> = Vec::new();
    for i in &items {
        if !works.contains(&(i.work.as_str(), i.author.as_str())) {
            works.push((&i.work, &i.author));
        }
    }
    let share = MIN_SHARE.max(TOTAL_WORDS / works.len().max(1));
    let mut blocks = Vec::new();
    for (work, author) in works {
        let mine = || items.iter().filter(|i| i.work == work && i.author == author);
        let mut words: Vec<&str> = mine().flat_map(|i| i.text.split_whitespace()).take(share + 1).collect();
        if words.len() > share {
            words[share] = "[…]";
        }
        let mut spans: Vec<&str> = Vec::new();
        for i in mine() {
            if !spans.contains(&i.on.as_str()) {
                spans.push(&i.on);
            }
        }
        blocks.push(format!("## {author}: {work} (on {})\n{}", spans.join(", "), words.join(" ")));
    }
    let sources = items.iter().map(|i| if i.citation.is_empty() { format!("{}, {}", i.author, i.work) } else { i.citation.clone() }).collect();
    (sources, blocks.join("\n\n"))
}

fn aid(text: Result<StudyAid, String>) -> Result<Answer, String> {
    text.map(|a| Answer::Study(StudyAnswer::Aid(a)))
}

pub fn step(mut state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let req = match msg {
        In::WritingReply(done) => {
            let Some(job) = state.writing.remove(&done.id) else { return (state, vec![]) };
            let result = match done.result {
                Ok(w) if !w.text.trim().is_empty() => Ok(StudyAid { text: w.text.trim().to_string(), sources: job.sources, written: job.asked, model: w.model }),
                Ok(_) => Err("It couldn't be written. Please try again.".to_string()),
                Err(why) => Err(why),
            };
            if let Ok(a) = &result {
                state.kept.insert(job.chapter, Kept { aid: a.clone(), by: job.by, asked: job.asked, withdrawn: false });
            }
            let out = job.waiting.into_iter().map(|id| Out::RequestsReply(Reply { id, result: aid(result.clone()) })).collect();
            return (state, out);
        }
        In::Requests(req) => req,
    };
    let (id, now, Reader { id: who, owner }) = (req.id, req.now, req.reader);
    let reply = |result| vec![Out::RequestsReply(Reply { id, result })];
    let (book, chapter) = match &req.op {
        ChapterSummaryOp::SetDailyLimit(n) => {
            let result = if !owner {
                Err("Only the owner can do that.".to_string())
            } else if *n > MOST_PER_DAY {
                Err(format!("New summaries a day must be between 0 and {MOST_PER_DAY}."))
            } else {
                state.per_day = Some(*n);
                Ok(Answer::Done)
            };
            return (state, reply(result));
        }
        ChapterSummaryOp::Look { book, chapter } | ChapterSummaryOp::Get { book, chapter } | ChapterSummaryOp::Forget { book, chapter } | ChapterSummaryOp::Withdraw { book, chapter, .. } => (book, *chapter),
    };
    let typed = format!("{book} {chapter}");
    let Some(reference) = library.understand(&typed) else { return (state, reply(Err(format!("Not a Bible chapter: '{typed}'")))) };
    let key: Chapter = (reference.book.clone(), reference.from.0);
    let being_written = state.writing.iter_mut().find(|(_, j)| j.chapter == key).map(|(_, j)| j);
    let none = || Err("There is no summary of this chapter.".to_string());
    let result = match req.op {
        ChapterSummaryOp::Look { .. } => Ok(Answer::Study(StudyAnswer::Standing(match state.kept.get(&key) {
            Some(k) if k.withdrawn => Standing::Withdrawn,
            Some(k) => Standing::Kept(k.aid.clone()),
            None if being_written.is_some() => Standing::BeingWritten,
            None => Standing::NoneYet,
        }))),
        ChapterSummaryOp::Withdraw { .. } | ChapterSummaryOp::Forget { .. } if !owner => Err("Only the owner can do that.".to_string()),
        ChapterSummaryOp::Withdraw { withdrawn, .. } => match state.kept.get_mut(&key) {
            Some(k) => {
                k.withdrawn = withdrawn;
                Ok(Answer::Done)
            }
            None => none(),
        },
        ChapterSummaryOp::Forget { .. } => state.kept.remove(&key).map_or_else(none, |_| Ok(Answer::Done)),
        ChapterSummaryOp::Get { .. } => match state.kept.get(&key) {
            Some(k) if k.withdrawn => Err("The summary of this chapter has been withdrawn.".to_string()),
            Some(k) => aid(Ok(k.aid.clone())),
            None => {
                if let Some(job) = being_written {
                    job.waiting.push(id);
                    return (state, vec![]);
                }
                let per_day = state.daily_limit();
                let fresh = |by: ReaderId, asked: u64| by == who && asked + DAY > now;
                let today = state.kept.values().filter(|k| fresh(k.by, k.asked)).count() + state.writing.values().filter(|j| fresh(j.by, j.asked)).count();
                if !owner && today >= per_day as usize {
                    return (state, reply(Err(format!("You've asked for {per_day} new summaries today. Ones already written are still there to read; try a new one tomorrow."))));
                }
                let (sources, text) = gather(library, &reference);
                if sources.is_empty() {
                    return (state, reply(Err("No commentary in the library is on this chapter yet.".to_string())));
                }
                state.last_request += 1;
                let mine = state.last_request;
                let passages = format!("Study notes on {} {}, from these commentaries:\n\n{text}", key.0, key.1);
                state.writing.insert(mine, Job { chapter: key, by: who, asked: now, sources, waiting: vec![id] });
                return (state, vec![Out::Writing(WritingRequest { id: mine, now, reader: Some(who), kind: WritingKind::ChapterSummary, instructions: INSTRUCTIONS.to_string(), passages })]);
            }
        },
        ChapterSummaryOp::SetDailyLimit(_) => Ok(Answer::Done), // answered above
    };
    (state, reply(result))
}
