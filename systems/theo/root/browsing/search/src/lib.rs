#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{Answer, BrowseAnswer, BrowseLine, Library, LibrarySearchOp, Reader, ReaderId, Reply, SearchWithin, DAY};

/// Searches a reader may make in a minute.
pub const PER_MINUTE: usize = 60;
/// The most works a library-wide result may come from, and the most hits from one work.
pub const MOST_WORKS: u32 = 60;
pub const MOST_PER_WORK: u32 = 20;
/// The longest time the owner can ask about. A search older than this is forgotten.
pub const MOST_DAYS: u32 = 90;
/// Only this much of what was typed is searched for.
const MOST_LETTERS: usize = 300;

const TOO_MANY: &str = "That's a lot of searches in a minute. Wait a moment, then try again.";
const NOTHING_TYPED: &str = "Type something to search for";
const OWNER_ONLY: &str = "Only the owner can do that.";

/// All that is remembered: when each reader searched. Never what they searched for.
#[derive(Default, Debug)]
pub struct State {
    made: BTreeMap<ReaderId, Vec<u64>>,
}
shared::stored!(struct State { made });

impl State {
    /// Everything this part remembers: each search as (reader, when).
    pub fn remembered(&self) -> Vec<(ReaderId, u64)> {
        self.made.iter().flat_map(|(reader, times)| times.iter().map(move |at| (*reader, *at))).collect()
    }

    /// Forget every search older than the longest time anyone can ask about.
    fn forget_old(&mut self, now: u64) {
        let since = now.saturating_sub(MOST_DAYS as u64 * DAY);
        self.made.retain(|_, times| {
            times.retain(|at| *at > since);
            !times.is_empty()
        });
    }

    fn in_last_minute(&self, reader: ReaderId, now: u64) -> usize {
        let since = now.saturating_sub(60);
        self.made.get(&reader).map_or(0, |times| times.iter().filter(|at| **at >= since).count())
    }

    fn count(&mut self, reader: ReaderId, now: u64) {
        self.forget_old(now);
        self.made.entry(reader).or_default().push(now);
    }
}

pub fn step(mut state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(req) = msg;
    let result = match req.op {
        LibrarySearchOp::Search { words, within, per_work, most_works } => {
            // Inside one work the words are always searched for, even if they read as a reference.
            let may_go = !matches!(within, SearchWithin::Work(_) | SearchWithin::Place(_));
            search(&mut state, &req.reader, req.now, &words, may_go, library, |words| {
                // The works this reader may not see are passed over, and anything found in one all the same is dropped.
                let hidden: Vec<String> = library.works().into_iter().filter(|w| !w.marks.shown_to(&req.reader)).map(|w| w.place).collect();
                let (exact, mut hits) = library.search(words, &within, &hidden, per_work.clamp(1, MOST_PER_WORK), most_works.clamp(1, MOST_WORKS));
                hits.retain(|h| !hidden.contains(&h.work));
                BrowseAnswer::Hits { exact, hits }
            })
        }
        LibrarySearchOp::Scripture { words, bible } => search(&mut state, &req.reader, req.now, &words, true, library, |words| {
            let verses = library.search_scripture(words, &bible);
            BrowseAnswer::Lines(verses.into_iter().map(|v| BrowseLine { place: v.reference, title: String::new(), detail: v.text }).collect())
        }),
        LibrarySearchOp::Counts { days } => counts(&mut state, &req.reader, req.now, days),
    };
    (state, vec![Out::RequestsReply(Reply { id: req.id, result: result.map(Answer::Browse) })])
}

/// The steps every search goes through: the limit, a reference on its own, then the search itself,
/// which is counted. `words` is dropped when this returns; only the time is kept.
fn search(state: &mut State, reader: &Reader, now: u64, words: &str, may_go: bool, library: &dyn Library, find: impl FnOnce(&str) -> BrowseAnswer) -> Result<BrowseAnswer, String> {
    let words: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MOST_LETTERS).collect();
    if words.is_empty() {
        return Err(NOTHING_TYPED.to_string());
    }
    if state.in_last_minute(reader.id, now) >= PER_MINUTE {
        return Err(TOO_MANY.to_string());
    }
    if may_go && let Some(written) = reference(&words, library) {
        return Ok(BrowseAnswer::GoTo(written));
    }
    state.count(reader.id, now);
    Ok(find(&words))
}

/// The words as a Bible reference, when they are nothing else. A book name alone is not one:
/// "Ruth" and "Job" are also words to search for.
fn reference(words: &str, library: &dyn Library) -> Option<String> {
    if !words.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    library.understand(words).map(|found| found.written)
}

fn counts(state: &mut State, reader: &Reader, now: u64, days: u32) -> Result<BrowseAnswer, String> {
    if !reader.owner {
        return Err(OWNER_ONLY.to_string());
    }
    if days > MOST_DAYS {
        return Err(alloc::format!("Searches are counted for the last {MOST_DAYS} days only."));
    }
    state.forget_old(now);
    let since = now.saturating_sub(days as u64 * DAY);
    let per_reader = state.made.iter().map(|(reader, times)| (*reader, times.iter().filter(|at| **at > since).count() as u32));
    Ok(BrowseAnswer::Counts(per_reader.filter(|(_, n)| *n > 0).collect()))
}
