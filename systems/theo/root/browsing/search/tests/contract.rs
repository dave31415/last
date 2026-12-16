use std::cell::RefCell;

use c_browsing__search::{step, In, Out, State, MOST_DAYS, MOST_PER_WORK, MOST_WORKS, PER_MINUTE};
use shared::*;

const T: u64 = 1_800_000_000;

/// Stands in for the library: two works, one of them for the owner's eyes only; a Bible; and a
/// note of every search it was asked to make.
#[derive(Default)]
struct Shelf {
    asked: RefCell<Vec<(String, u32, u32)>>,
    passed_over: RefCell<Vec<Vec<String>>>,
}
impl Library for Shelf {
    fn works(&self) -> Vec<Work> {
        let work = |place: &str, marks: Marks| Work { place: place.into(), shelf: "confessions".into(), title: place.to_uppercase(), author: String::new(), covers: String::new(), marks };
        vec![work("wsc", Marks::default()), work("hc", Marks { owner_only: true, ..Marks::default() }), work("hc-old", Marks { others_only: true, ..Marks::default() })]
    }
    /// A careless library: it notes what it was told to pass over, and finds something in every work regardless.
    fn search(&self, words: &str, _: &SearchWithin, leave_out: &[String], per_work: u32, most_works: u32) -> (bool, Vec<SearchHit>) {
        self.asked.borrow_mut().push((words.to_string(), per_work, most_works));
        self.passed_over.borrow_mut().push(leave_out.to_vec());
        let hit = |work: &str, place: &str| SearchHit { place: place.into(), work: work.into(), author: String::new(), title: work.to_uppercase(), year: Some(1647), path: vec![place.to_uppercase()], page: None, citation: place.to_uppercase(), excerpt: "my only comfort".into(), marks: vec![(8, 7)], anchor: "my only comfort".into(), piece: Some(1) };
        (words.starts_with('"'), vec![hit("wsc", "wsc.q1"), hit("hc", "hc.ld1.q1"), hit("hc-old", "hc-old.q1")])
    }
    fn citation(&self, place: &str) -> Option<String> {
        ["wsc.q1", "hc.ld1.q1", "hc-old.q1"].contains(&place).then(|| place.to_uppercase())
    }
    fn bibles(&self) -> Vec<BibleListed> {
        vec![BibleListed { id: "kjv".into(), label: "KJV".into(), note: None }]
    }
    fn find_verses(&self, words: &str, bible: &str) -> (bool, Vec<VerseFound>) {
        let found = VerseFound { reference: "Psalm 23:1".into(), excerpt: "The LORD is my shepherd".into(), marks: vec![(15, 8)] };
        (false, if bible == "kjv" && words == "shepherd" { vec![found] } else { vec![] })
    }
    /// What was typed, read forgivingly: a misspelt book is guessed at.
    fn typed_reference(&self, typed: &str) -> Option<(String, bool)> {
        match typed {
            "rom 8 28" => Some(("Romans 8:28".into(), false)),
            "Ruth" => Some(("Ruth".into(), false)),
            _ => None,
        }
    }
}

fn owner() -> Reader { Reader { id: 1, owner: true } }
fn anna() -> Reader { Reader { id: 2, owner: false } }

fn ask(state: State, shelf: &Shelf, reader: Reader, now: u64, op: LibrarySearchOp) -> (State, Result<BrowseAnswer, String>) {
    let (state, out) = step(state, In::Requests(LibrarySearchRequest { id: 7, now, reader, op }), shelf);
    assert_eq!(out.len(), 1);
    let Out::RequestsReply(reply) = out.into_iter().next().unwrap();
    assert_eq!(reply.id, 7);
    (state, reply.result.map(|a| match a { Answer::Browse(b) => b, other => panic!("{other:?}") }))
}
fn words(w: &str) -> LibrarySearchOp {
    LibrarySearchOp::Search { words: w.into(), within: SearchWithin::Everywhere, per_work: 3, most_works: 25, as_words: false }
}
fn places(answer: Result<BrowseAnswer, String>) -> Vec<String> {
    match answer { Ok(BrowseAnswer::Hits { hits, .. }) => hits.into_iter().map(|h| h.place).collect(), other => panic!("{other:?}") }
}

#[test]
fn search_respects_hidden_works() {
    let shelf = Shelf::default();
    // The owner has the work itself, and so not the free text that stands in for it.
    let (state, found) = ask(State::default(), &shelf, owner(), T, words("comfort"));
    assert_eq!(places(found), ["wsc.q1", "hc.ld1.q1"]);
    // Anyone else has the stand-in, and nothing from the owner's copy.
    let (_, found) = ask(state, &shelf, anna(), T, words("comfort"));
    assert_eq!(places(found), ["wsc.q1", "hc-old.q1"]);
    // The library was told which works to pass over, and what it found in them anyway was dropped here.
    assert_eq!(*shelf.passed_over.borrow(), [vec!["hc-old".to_string()], vec!["hc".to_string()]]);
}

#[test]
fn a_phrase_inside_a_place_the_reader_may_not_see_is_refused_as_if_it_were_not_there() {
    let shelf = Shelf::default();
    let inside = |place: &str, words: &str| LibrarySearchOp::Search { words: words.into(), within: SearchWithin::Place(place.into()), per_work: 3, most_works: 25, as_words: false };
    let (state, missing) = ask(State::default(), &shelf, anna(), T, inside("nothing.q1", "\"only comfort\""));
    assert_eq!(missing, Err("No such node: nothing.q1".to_string()));
    let (state, kept) = ask(state, &shelf, anna(), T, inside("hc.ld1.q1", "\"only comfort\""));
    assert_eq!(kept, Err("No such node: hc.ld1.q1".to_string()));
    let (state, whole) = ask(state, &shelf, anna(), T, inside("hc", "\"only comfort\""));
    assert_eq!(whole, Err("No such node: hc".to_string()));
    let (state, stand_in) = ask(state, &shelf, owner(), T, inside("hc-old", "\"only comfort\""));
    assert_eq!(stand_in, Err("No such node: hc-old".to_string()));
    // What the reader may see is searched, a whole work or a place in it.
    let (state, found) = ask(state, &shelf, anna(), T, inside("wsc", "\"only comfort\""));
    assert_eq!(places(found), ["wsc.q1", "hc-old.q1"]);
    let (_, found) = ask(state, &shelf, owner(), T, inside("hc.ld1.q1", "\"only comfort\""));
    assert_eq!(places(found), ["wsc.q1", "hc.ld1.q1"]);
}

#[test]
fn search_words_are_not_kept() {
    let shelf = Shelf::default();
    let (state, found) = ask(State::default(), &shelf, anna(), T, words("a very private sorrow"));
    assert!(found.is_ok());
    let (state, found) = ask(state, &shelf, anna(), T + 5, LibrarySearchOp::Scripture { words: "shepherd".into(), bible: "kjv".into(), as_words: false });
    assert!(found.is_ok());
    // All that is remembered is who searched and when.
    assert_eq!(state.remembered(), [(2, T), (2, T + 5)]);
    let all = format!("{state:?}");
    for word in ["private", "sorrow", "shepherd", "kjv"] {
        assert!(!all.contains(word), "{all}");
    }
    // The owner sees how many, and nothing else.
    let (_, counts) = ask(state, &shelf, owner(), T + 10, LibrarySearchOp::Counts { days: 30 });
    assert_eq!(counts, Ok(BrowseAnswer::Counts(vec![(2, 2)])));
}

#[test]
fn searches_per_minute_are_limited() {
    let shelf = Shelf::default();
    let mut state = State::default();
    for _ in 0..PER_MINUTE {
        let (next, found) = ask(state, &shelf, anna(), T, words("grace"));
        assert!(found.is_ok());
        state = next;
    }
    let (state, refused) = ask(state, &shelf, anna(), T + 60, words("grace"));
    assert_eq!(refused, Err("That's a lot of searches in a minute. Wait a moment, then try again.".to_string()));
    assert_eq!(shelf.asked.borrow().len(), PER_MINUTE); // the refused search was not made
    let (state, refused) = ask(state, &shelf, anna(), T + 60, LibrarySearchOp::Scripture { words: "shepherd".into(), bible: "kjv".into(), as_words: false });
    assert!(refused.is_err());
    let (state, other) = ask(state, &shelf, owner(), T + 60, words("grace")); // someone else is not held up
    assert!(other.is_ok());
    let (state, found) = ask(state, &shelf, anna(), T + 61, words("grace")); // a minute later
    assert!(found.is_ok());
    assert_eq!(state.remembered().len(), PER_MINUTE + 2); // a refused search is not counted
}

#[test]
fn a_reference_is_not_a_search() {
    let shelf = Shelf::default();
    let (state, answer) = ask(State::default(), &shelf, anna(), T, words("  rom  8 28 "));
    assert_eq!(answer, Ok(BrowseAnswer::GoTo("Romans 8:28".into())));
    assert!(shelf.asked.borrow().is_empty());
    assert_eq!(state.remembered().len(), 1); // it is counted all the same
    // A book's name alone, and a number that is no reference, are words to search for.
    let (state, answer) = ask(state, &shelf, anna(), T, words("Ruth"));
    assert!(matches!(answer, Ok(BrowseAnswer::Hits { .. })));
    let (state, answer) = ask(state, &shelf, anna(), T, words("1689 confession"));
    assert!(matches!(answer, Ok(BrowseAnswer::Hits { .. })));
    // Inside one work, what was typed is searched for whatever it looks like.
    let inside = LibrarySearchOp::Search { words: "rom 8 28".into(), within: SearchWithin::Work("calvin_romans".into()), per_work: 3, most_works: 25, as_words: false };
    let (state, answer) = ask(state, &shelf, anna(), T, inside);
    assert!(matches!(answer, Ok(BrowseAnswer::Hits { .. })));
    // And so it is when the reader asks for the words themselves.
    let as_words = LibrarySearchOp::Search { words: "rom 8 28".into(), within: SearchWithin::Everywhere, per_work: 3, most_works: 25, as_words: true };
    let (state, answer) = ask(state, &shelf, anna(), T, as_words);
    assert!(matches!(answer, Ok(BrowseAnswer::Hits { .. })));
    assert_eq!(shelf.asked.borrow().len(), 4);
    // The same in a search of the Bible's own words.
    let (state, answer) = ask(state, &shelf, anna(), T, LibrarySearchOp::Scripture { words: "rom 8 28".into(), bible: "kjv".into(), as_words: false });
    assert_eq!(answer, Ok(BrowseAnswer::GoTo("Romans 8:28".into())));
    let (_, answer) = ask(state, &shelf, anna(), T, LibrarySearchOp::Scripture { words: "rom 8 28".into(), bible: "kjv".into(), as_words: true });
    assert_eq!(answer, Ok(BrowseAnswer::Verses { exact: false, verses: vec![] }));
}

#[test]
fn the_search_is_tidied_and_kept_within_bounds() {
    let shelf = Shelf::default();
    let op = LibrarySearchOp::Search { words: " \"faithful   Saviour\" ".into(), within: SearchWithin::Shelf("standards".into()), per_work: 500, most_works: 500, as_words: false };
    let (state, answer) = ask(State::default(), &shelf, anna(), T, op);
    assert!(matches!(answer, Ok(BrowseAnswer::Hits { exact: true, .. })));
    let op = LibrarySearchOp::Search { words: "x".repeat(400), within: SearchWithin::Everywhere, per_work: 0, most_works: 0, as_words: false };
    let (state, _) = ask(state, &shelf, anna(), T, op);
    assert_eq!(*shelf.asked.borrow(), [("\"faithful Saviour\"".to_string(), MOST_PER_WORK, MOST_WORKS), ("x".repeat(300), 1, 1)]);
    let (state, nothing) = ask(state, &shelf, anna(), T, words("   "));
    assert_eq!(nothing, Err("Type something to search for".to_string()));
    assert_eq!(state.remembered().len(), 2);
}

#[test]
fn scripture_is_searched_by_its_words() {
    let shelf = Shelf::default();
    let (state, answer) = ask(State::default(), &shelf, anna(), T, LibrarySearchOp::Scripture { words: "shepherd".into(), bible: "kjv".into(), as_words: false });
    assert_eq!(answer, Ok(BrowseAnswer::Verses { exact: false, verses: vec![VerseFound { reference: "Psalm 23:1".into(), excerpt: "The LORD is my shepherd".into(), marks: vec![(15, 8)] }] }));
    let (_, answer) = ask(state, &shelf, anna(), T, LibrarySearchOp::Scripture { words: "shepherd".into(), bible: "nope".into(), as_words: false });
    assert_eq!(answer, Err("No Bible 'nope'".to_string()));
}

#[test]
fn counts_are_the_owners_and_old_ones_are_dropped() {
    let shelf = Shelf::default();
    let (state, _) = ask(State::default(), &shelf, anna(), T, words("grace"));
    let (state, _) = ask(state, &shelf, anna(), T + 10 * DAY, words("grace"));
    let (state, _) = ask(state, &shelf, owner(), T + 10 * DAY, words("grace"));
    let (state, refused) = ask(state, &shelf, anna(), T + 11 * DAY, LibrarySearchOp::Counts { days: 30 });
    assert_eq!(refused, Err("Only the owner can do that.".to_string()));
    let (state, counts) = ask(state, &shelf, owner(), T + 11 * DAY, LibrarySearchOp::Counts { days: 30 });
    assert_eq!(counts, Ok(BrowseAnswer::Counts(vec![(1, 1), (2, 2)])));
    let (state, counts) = ask(state, &shelf, owner(), T + 11 * DAY, LibrarySearchOp::Counts { days: 7 });
    assert_eq!(counts, Ok(BrowseAnswer::Counts(vec![(1, 1), (2, 1)])));
    let (state, too_far) = ask(state, &shelf, owner(), T + 11 * DAY, LibrarySearchOp::Counts { days: MOST_DAYS + 1 });
    assert!(too_far.is_err());
    // Past the longest window, a search is forgotten altogether.
    let later = T + (MOST_DAYS as u64 + 5) * DAY;
    let (state, counts) = ask(state, &shelf, owner(), later, LibrarySearchOp::Counts { days: MOST_DAYS });
    assert_eq!(counts, Ok(BrowseAnswer::Counts(vec![(1, 1), (2, 1)])));
    assert_eq!(state.remembered(), [(1, T + 10 * DAY), (2, T + 10 * DAY)]);
    let (state, _) = ask(state, &shelf, anna(), later + 10 * DAY, words("grace"));
    assert_eq!(state.remembered(), [(2, later + 10 * DAY)]);
}
