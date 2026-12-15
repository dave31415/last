// Putting a timeline together from what the library finds.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use shared::{HistoryKind, Library, Reference, Timeline, TimelineEvent};

/// No more than this many events from a search by words.
const MOST_FROM_A_SEARCH: usize = 40;

/// The events found each way that was asked for, each once; the periods asked for and any
/// found, or else those the dated events begin in; the names that are no event.
pub(crate) fn gather(library: &dyn Library, events: &[String], periods: &[String], on: Option<&Reference>, words: &str, kind: Option<HistoryKind>, between: Option<(i32, i32)>) -> Timeline {
    let (mut found, mut missing) = library.events_named(events);
    if let Some(on) = on {
        found.extend(library.events_in(on, kind));
    }
    if let Some((a, b)) = between {
        found.extend(library.events_between(a.min(b), a.max(b), kind));
    }
    if !words.is_empty() {
        found.extend(library.events_matching(words, kind).into_iter().take(MOST_FROM_A_SEARCH));
    }
    let (named, no_such_period) = library.events_named(periods);
    missing.extend(no_such_period);

    let found = once(found);
    let (bands, shown): (Vec<TimelineEvent>, Vec<TimelineEvent>) = found.into_iter().partition(|e| e.kind == HistoryKind::Period);
    let mut kinds: Vec<HistoryKind> = shown.iter().map(|e| e.kind).collect();
    let mut bands = once(named.into_iter().chain(bands).collect());
    let begun: Vec<i32> = shown.iter().filter_map(|e| e.year).collect();
    if let (true, Some(first), Some(last)) = (bands.is_empty(), begun.iter().min(), begun.iter().max()) {
        let begins_in = |p: &TimelineEvent| begun.iter().any(|y| p.year.is_some_and(|from| from <= *y) && p.end_year.is_some_and(|to| *y <= to));
        bands = library.events_between(*first, *last, Some(HistoryKind::Period)).into_iter().filter(begins_in).collect();
    }
    kinds.extend(bands.iter().filter_map(|b| b.period_of));
    let mut credits: Vec<String> = [HistoryKind::Bible, HistoryKind::Church].into_iter().filter(|k| kinds.contains(k)).map(|k| k.credit().to_string()).collect();
    if credits.is_empty() {
        credits.push(HistoryKind::Bible.credit().to_string());
    }
    Timeline { events: shown, periods: bands, missing, credits }
}

/// Each event once, where it first came.
fn once(events: Vec<TimelineEvent>) -> Vec<TimelineEvent> {
    let mut out: Vec<TimelineEvent> = Vec::new();
    for e in events {
        if !out.iter().any(|have| have.id == e.id) {
            out.push(e);
        }
    }
    out
}
