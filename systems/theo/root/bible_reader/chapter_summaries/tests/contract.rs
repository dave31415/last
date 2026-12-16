use c_bible_reader__chapter_summaries::{step, In, Out, State, DEFAULT_PER_DAY, INSTRUCTIONS, MIN_SHARE};
use shared::*;

const T: u64 = 1_800_000_000;

/// Stands in for the library: Calvin and Henry on Romans 8 and 9, a long work on Romans 10, and
/// a commentary still in copyright, which only the owner sees.
struct Shelf;
fn on(work: &str, author: &str, on: &str, text: &str) -> WrittenOn {
    WrittenOn { place: format!("{author}.{on}"), work: work.into(), author: author.into(), citation: format!("{author} on {on}"), on: on.into(), text: text.into(), kind: WrittenKind::Commentary, marks: Marks::default() }
}
impl Library for Shelf {
    fn understand(&self, typed: &str) -> Option<Reference> {
        let (book, chapter) = typed.rsplit_once(' ')?;
        let chapter: u32 = chapter.parse().ok()?;
        let book = match book { "Romans" | "Rom" => "Romans", "Obadiah" => "Obadiah", _ => return None };
        (chapter >= 1 && chapter <= 16).then(|| Reference { book: book.into(), from: (chapter, 0), to: (chapter, 0), written: format!("{book} {chapter}") })
    }
    fn written_on(&self, r: &Reference) -> Vec<WrittenOn> {
        if r.book != "Romans" { return vec![]; }
        let c = r.from.0;
        if c == 10 {
            return vec![on("Romans", "Calvin", "Romans 10:1-4", &"word ".repeat(MIN_SHARE * 20)), on("Romans", "Calvin", "Romans 10:5-21", "never reached"), on("Commentary", "Henry", "Romans 10", "Henry is brief.")];
        }
        let mut all = vec![
            on("Romans", "Calvin", &format!("Romans {c}:1-17"), "Calvin on the first half."),
            on("Commentary", "Henry", &format!("Romans {c}"), "Henry on  the\nwhole chapter."),
            on("Romans", "Calvin", &format!("Romans {c}:18-39"), "Calvin on the second half."),
        ];
        all.push(WrittenOn { marks: Marks { owner_only: true, ..Marks::default() }, ..on("Romans (NICNT)", "Moo", &format!("Romans {c}"), "Moo, still in copyright.") });
        all.push(WrittenOn { marks: Marks { not_for_models: true, ..Marks::default() }, ..on("Romans (Modern)", "Stott", &format!("Romans {c}"), "Stott, not for a model.") });
        all.push(WrittenOn { kind: WrittenKind::Sermon, ..on("Sermons", "Spurgeon", &format!("Romans {c}:1"), "A sermon.") });
        all
    }
    fn listed_on(&self, references: &[Reference]) -> Vec<OnPassage> {
        (references.iter().flat_map(|r| self.written_on(r)))
            .map(|w| OnPassage { place: w.place, work: w.work.clone(), sermon: w.kind == WrittenKind::Sermon, author: format!("John {}", w.author), title: w.work, span: w.on, citation: w.citation, words: 0, marks: w.marks })
            .collect()
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn ben() -> Reader { Reader { id: 2, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

fn ask(id: u64, now: u64, reader: Reader, op: ChapterSummaryOp) -> In { In::Requests(ChapterSummaryRequest { id, now, reader, op }) }
fn get(id: u64, now: u64, reader: Reader, chapter: u32) -> In { ask(id, now, reader, ChapterSummaryOp::Get { book: "Romans".into(), chapter }) }
fn look(chapter: u32) -> In { ask(99, T, ann(), ChapterSummaryOp::Look { book: "Romans".into(), chapter }) }
fn written(id: u64, text: &str) -> In { In::WritingReply(WritingResult { id, result: Ok(Written { text: text.into(), cost_micros: 120_000, model: "small".into() }) }) }

fn writings(out: &[Out]) -> Vec<&WritingRequest> { out.iter().filter_map(|o| if let Out::Writing(w) = o { Some(w) } else { None }).collect() }
fn replies(out: &[Out]) -> Vec<&Reply> { out.iter().filter_map(|o| if let Out::RequestsReply(r) = o { Some(r) } else { None }).collect() }
fn the_aid(r: &Reply) -> &StudyAid { match &r.result { Ok(Answer::Study(StudyAnswer::Aid(a))) => a, other => panic!("not a summary: {other:?}") } }
/// The number of the writing a reader was told to follow.
fn writing(out: &[Out]) -> u64 { match &replies(out)[0].result { Ok(Answer::Study(StudyAnswer::Writing(n))) => *n, other => panic!("not a writing to follow: {other:?}") } }
fn follow(state: State, writing: u64, after: u32, now: u64) -> (State, Result<SoFar, String>) {
    let (state, out) = step(state, ask(77, now, ben(), ChapterSummaryOp::Follow { writing, after }), &Shelf);
    let so_far = match &replies(&out)[0].result { Ok(Answer::Study(StudyAnswer::SoFar(s))) => Ok(s.clone()), Err(why) => Err(why.clone()), other => panic!("{other:?}") };
    (state, so_far)
}
fn source(author: &str, work: &str, on: &str) -> AidSource {
    AidSource { place: format!("{author}.{on}"), author: format!("John {author}"), name: author.into(), work: work.into(), on: on.into(), heading: String::new(), kind: SourceKind::Commentary }
}
fn words(id: u64, text: &str) -> In { In::Words(WritingWords { id, text: text.into() }) }
const GONE: &str = "That is no longer being written. Ask for it again.";
fn refusal(out: &[Out]) -> String { replies(out)[0].result.clone().unwrap_err() }
fn standing(state: State, chapter: u32) -> (State, Standing) {
    let (state, out) = step(state, look(chapter), &Shelf);
    match &replies(&out)[0].result { Ok(Answer::Study(StudyAnswer::Standing(s))) => (state, s.clone()), other => panic!("{other:?}") }
}
/// A reader asks for a chapter and the summary is written: the state after, and the request sent.
fn have_written(state: State, id: u64, now: u64, reader: Reader, chapter: u32) -> (State, WritingRequest) {
    let (state, out) = step(state, get(id, now, reader, chapter), &Shelf);
    let w = writings(&out)[0].clone();
    assert_eq!((replies(&out)[0].id, writing(&out)), (id, w.id));
    let (state, out) = step(state, written(w.id, " Paul's great chapter. \n"), &Shelf);
    assert!(out.is_empty());
    (state, w)
}

#[test]
fn summaries_are_reused() {
    let (state, standing_before) = standing(State::default(), 8);
    assert_eq!(standing_before, Standing::NoneYet);
    let (state, out) = step(state, get(1, T, ann(), 8), &Shelf);
    let w = writings(&out)[0].clone();
    assert_eq!((w.now, w.reader, w.kind), (T, Some(1), WritingKind::ChapterSummary));
    assert_eq!(w.instructions, INSTRUCTIONS);
    assert!(w.passages.starts_with("Study notes on Romans 8, from these commentaries:\n\n## Calvin: John Calvin, Romans (on Romans 8:1-17, Romans 8:18-39)\nCalvin on the first half. Calvin on the second half.\n\n## Henry: John Henry, Commentary (on Romans 8)\nHenry on the whole chapter."), "{}", w.passages);
    let (state, now_standing) = standing(state, 8);
    assert_eq!(now_standing, Standing::BeingWritten);

    let (state, out) = step(state, written(w.id, " Paul's great chapter. \n"), &Shelf);
    assert!(out.is_empty());
    let first = StudyAid { text: "Paul's great chapter.".into(), sources: vec![source("Calvin", "Romans", "Romans 8:1-17"), source("Henry", "Commentary", "Romans 8"), source("Calvin", "Romans", "Romans 8:18-39")], written: T, model: "small".into() };

    // Another reader, another day, another way of writing the book: the same summary, nothing written.
    let (state, out) = step(state, ask(2, T + 3 * DAY, ben(), ChapterSummaryOp::Get { book: "Rom".into(), chapter: 8 }), &Shelf);
    assert!(writings(&out).is_empty());
    assert_eq!((replies(&out)[0].id, the_aid(replies(&out)[0])), (2, &first));
    let (state, kept) = standing(state, 8);
    assert_eq!(kept, Standing::Kept(first));
    // A late or repeated result changes nothing.
    let (state, out) = step(state, written(w.id, "Again."), &Shelf);
    assert!(out.is_empty());
    assert!(matches!(standing(state, 8).1, Standing::Kept(aid) if aid.text == "Paul's great chapter."));
}

#[test]
fn one_writing_per_chapter() {
    let (state, out) = step(State::default(), get(1, T, ann(), 8), &Shelf);
    let w = writings(&out)[0].clone();
    let (state, out) = step(state, get(2, T, ben(), 8), &Shelf);
    assert!(writings(&out).is_empty(), "the model is not asked twice");
    assert_eq!(writing(&out), w.id, "the second reader follows the first writing");
    let (state, _) = step(state, written(w.id, "Notes."), &Shelf);
    let (state, so_far) = follow(state, w.id, 0, T);
    assert_eq!(so_far.unwrap().more, "Notes.");

    // A writing that fails is told to everyone following it, and nothing is kept.
    let (state, out) = step(state, get(3, T, ann(), 9), &Shelf);
    let w = writings(&out)[0].clone();
    let (state, out) = step(state, get(4, T, ben(), 9), &Shelf);
    assert_eq!(writing(&out), w.id);
    let (state, _) = step(state, In::WritingReply(WritingResult { id: w.id, result: Err("It couldn't be written. Please try again.".into()) }), &Shelf);
    let (state, so_far) = follow(state, w.id, 0, T);
    let so_far = so_far.unwrap();
    assert_eq!((so_far.ended, so_far.error.as_deref()), (true, Some("It couldn't be written. Please try again.")));
    let (state, after) = standing(state, 9);
    assert_eq!(after, Standing::NoneYet);
    // So is one that came back empty. The next to ask has it written afresh.
    let (state, out) = step(state, get(5, T, ann(), 9), &Shelf);
    let again = writings(&out)[0].id;
    assert_ne!(again, w.id);
    let (state, _) = step(state, written(again, "  \n"), &Shelf);
    let (state, so_far) = follow(state, again, 0, T);
    assert!(so_far.unwrap().error.is_some());
    assert_eq!(standing(state, 9).1, Standing::NoneYet);
}

#[test]
fn a_writing_can_be_followed() {
    // Answered at once, before the model has written a word.
    let (state, out) = step(State::default(), get(1, T, ann(), 8), &Shelf);
    let n = writing(&out);
    assert_eq!(n, writings(&out)[0].id);
    let (state, so_far) = follow(state, n, 0, T);
    assert_eq!(so_far, Ok(SoFar { more: String::new(), ended: false, error: None, sources: vec![] }));
    // The words as they come: each time, only what is new to the asker. Counted in characters.
    let (state, _) = step(state, words(n, "Paul — "), &Shelf);
    let (state, so_far) = follow(state, n, 0, T + 1);
    assert_eq!(so_far.unwrap().more, "Paul — ");
    let (state, _) = step(state, words(n, "no condemnation."), &Shelf);
    let (state, so_far) = follow(state, n, 7, T + 2);
    assert_eq!(so_far, Ok(SoFar { more: "no condemnation.".into(), ended: false, error: None, sources: vec![] }));
    // The end: nothing more, and what it was written from. What is kept has no stray space.
    let (state, _) = step(state, written(n, "Paul — no condemnation.\n"), &Shelf);
    let (state, so_far) = follow(state, n, 23, T + 3);
    assert_eq!(so_far, Ok(SoFar { more: "\n".into(), ended: true, error: None, sources: vec![source("Calvin", "Romans", "Romans 8:1-17"), source("Henry", "Commentary", "Romans 8"), source("Calvin", "Romans", "Romans 8:18-39")] }));
    // Words that come after the end are dropped. An hour on, it can no longer be followed.
    let (state, _) = step(state, words(n, " And more."), &Shelf);
    let (state, so_far) = follow(state, n, 0, T + 3599);
    assert_eq!(so_far.unwrap().more, "Paul — no condemnation.\n");
    let (state, so_far) = follow(state, n, 0, T + 3600);
    assert_eq!(so_far, Err(GONE.into()));
    assert!(matches!(standing(state, 8).1, Standing::Kept(aid) if aid.text == "Paul — no condemnation."));
    // A model that sends no words on the way: the whole comes at the end.
    let (state, out) = step(State::default(), get(1, T, ann(), 9), &Shelf);
    let n = writing(&out);
    let (state, _) = step(state, written(n, "All at once."), &Shelf);
    assert_eq!(follow(state, n, 0, T).1.unwrap().more, "All at once.");
    // A writing the model never finished is given up after ten minutes: the next to ask starts another.
    let (state, out) = step(State::default(), get(1, T, ann(), 9), &Shelf);
    let lost = writing(&out);
    let (state, out) = step(state, get(2, T + 599, ben(), 9), &Shelf);
    assert_eq!(writing(&out), lost);
    let (_, out) = step(state, get(3, T + 600, ben(), 9), &Shelf);
    assert_ne!(writings(&out)[0].id, lost);
}

#[test]
fn words_do_not_rewrite_the_summaries() {
    let (state, _) = have_written(State::default(), 1, T, ann(), 8);
    let (mut state, out) = step(state, get(2, T + 1, ann(), 9), &Shelf);
    let n = writing(&out);
    state.take_rows();
    let (mut state, _) = step(state, words(n, "Israel's unbelief"), &Shelf);
    let rows = state.take_rows();
    assert_eq!(rows.iter().map(|r| r.table).collect::<Vec<_>>(), ["writings"], "one row: the writing itself");
    // The end keeps the summary: its own row, and the writing's.
    let (mut state, _) = step(state, written(n, "Israel's unbelief."), &Shelf);
    let mut tables: Vec<&str> = state.take_rows().iter().map(|r| r.table).collect();
    tables.sort();
    assert_eq!(tables, ["summaries", "writings"]);
    // Following changes nothing that is kept.
    let (mut state, _) = follow(state, n, 0, T + 2);
    assert!(state.take_rows().is_empty());
}

#[test]
fn daily_limit_is_enforced() {
    let mut state = State::default();
    assert_eq!(state.daily_limit(), DEFAULT_PER_DAY);
    // Only the owner sets the limit, and only within the range.
    let (s, out) = step(state, ask(1, T, ann(), ChapterSummaryOp::SetDailyLimit(1)), &Shelf);
    assert_eq!(refusal(&out), "Only the owner can do that.");
    let (s, out) = step(s, ask(2, T, owner(), ChapterSummaryOp::SetDailyLimit(1001)), &Shelf);
    assert_eq!(refusal(&out), "New summaries a day must be between 0 and 1000.");
    assert_eq!(s.daily_limit(), DEFAULT_PER_DAY);
    let (s, out) = step(s, ask(3, T, owner(), ChapterSummaryOp::SetDailyLimit(2)), &Shelf);
    assert_eq!(replies(&out)[0].result, Ok(Answer::Done));
    state = s;

    // One finished and one still being written both count.
    let (state, _) = have_written(state, 10, T, ann(), 8);
    let (state, out) = step(state, get(11, T + 100, ann(), 9), &Shelf);
    let second = writings(&out)[0].id;
    let (state, out) = step(state, get(12, T + 200, ann(), 10), &Shelf);
    assert!(writings(&out).is_empty());
    assert_eq!(refusal(&out), "You've asked for 2 new summaries today. Ones already written are still there to read; try a new one tomorrow.");
    // What is already written is still given, and one being written may still be followed.
    let (state, out) = step(state, get(13, T + 300, ann(), 8), &Shelf);
    assert_eq!(the_aid(replies(&out)[0]).text, "Paul's great chapter.");
    let (state, out) = step(state, get(14, T + 300, ann(), 9), &Shelf);
    assert_eq!(writing(&out), second);
    let (state, _) = step(state, written(second, "Nine."), &Shelf);
    // Another reader has their own count; the owner has no limit.
    let (state, out) = step(state, get(15, T + 400, ben(), 10), &Shelf);
    let (mut state, _) = step(state, written(writings(&out)[0].id, "Ten."), &Shelf);
    for (i, chapter) in (11..=14).enumerate() {
        let (s, out) = step(state, get(20 + i as u64, T + 500, owner(), chapter), &Shelf);
        assert_eq!(writings(&out).len(), 1);
        state = s;
    }
    // A day after the first was asked for, it no longer counts; the second still does.
    let (state, out) = step(state, get(30, T + DAY - 1, ann(), 15), &Shelf);
    assert!(refusal(&out).starts_with("You've asked for 2 new summaries today."));
    let (state, out) = step(state, get(31, T + DAY, ann(), 15), &Shelf);
    assert_eq!(writings(&out).len(), 1);
    let (_, out) = step(state, get(32, T + DAY + 1, ann(), 16), &Shelf);
    assert!(refusal(&out).starts_with("You've asked for 2"));
}

#[test]
fn withdrawn_and_forgotten() {
    let chapter = || ("Romans".to_string(), 8);
    let withdraw = |id, reader, withdrawn| ask(id, T + 10, reader, ChapterSummaryOp::Withdraw { book: chapter().0, chapter: 8, withdrawn });
    let forget = |id, reader| ask(id, T + 20, reader, ChapterSummaryOp::Forget { book: chapter().0, chapter: 8 });
    let (state, _) = have_written(State::default(), 1, T, ann(), 8);

    // Only the owner may withdraw or forget.
    let (state, out) = step(state, withdraw(2, ann(), true), &Shelf);
    assert_eq!(refusal(&out), "Only the owner can do that.");
    let (state, out) = step(state, forget(3, ann()), &Shelf);
    assert_eq!(refusal(&out), "Only the owner can do that.");
    assert!(matches!(standing(State::default(), 8).1, Standing::NoneYet));
    let (state, still) = standing(state, 8);
    assert!(matches!(still, Standing::Kept(_)));

    // Withdrawn: shown to no one, not even the owner, and not written again.
    let (state, out) = step(state, withdraw(4, owner(), true), &Shelf);
    assert_eq!(replies(&out)[0].result, Ok(Answer::Done));
    let (mut state, gone) = standing(state, 8);
    assert_eq!(gone, Standing::Withdrawn);
    for (id, reader) in [(5, ann()), (6, ben()), (7, owner())] {
        let (s, out) = step(state, get(id, T + 30, reader, 8), &Shelf);
        assert!(writings(&out).is_empty());
        assert_eq!(refusal(&out), "The summary of this chapter has been withdrawn.");
        state = s;
    }
    // Put back: given again.
    let (state, _) = step(state, withdraw(8, owner(), false), &Shelf);
    let (state, out) = step(state, get(9, T + 40, ben(), 8), &Shelf);
    assert_eq!(the_aid(replies(&out)[0]).text, "Paul's great chapter.");

    // Forgotten: the next reader who asks has it written again.
    let (state, out) = step(state, forget(10, owner()), &Shelf);
    assert_eq!(replies(&out)[0].result, Ok(Answer::Done));
    let (state, none) = standing(state, 8);
    assert_eq!(none, Standing::NoneYet);
    let (state, out) = step(state, get(11, T + 50, ben(), 8), &Shelf);
    let w = writings(&out)[0].clone();
    let (state, _) = step(state, written(w.id, "A better one."), &Shelf);
    let (state, out) = step(state, get(14, T + 60, ben(), 8), &Shelf);
    assert_eq!(the_aid(replies(&out)[0]).text, "A better one.");
    // There is nothing to forget or withdraw where nothing is kept.
    let (state, out) = step(state, ask(12, T, owner(), ChapterSummaryOp::Forget { book: "Romans".into(), chapter: 9 }), &Shelf);
    assert_eq!(refusal(&out), "There is no summary of this chapter.");
    let (_, out) = step(state, ask(13, T, owner(), ChapterSummaryOp::Withdraw { book: "Romans".into(), chapter: 9, withdrawn: true }), &Shelf);
    assert_eq!(refusal(&out), "There is no summary of this chapter.");
}

#[test]
fn only_from_what_every_reader_may_see() {
    // The library hands back everything it has on the chapter, marked. The summary uses only
    // the commentaries every reader may see and a model may be given, whoever asks.
    for asker in [ann(), owner()] {
        let (state, w) = have_written(State::default(), 1, T, asker, 8);
        assert!(w.passages.contains("## Calvin") && w.passages.contains("## Henry"));
        for left_out in ["Moo", "Stott", "Spurgeon"] {
            assert!(!w.passages.contains(left_out), "{left_out} went to the model: {}", w.passages);
        }
        // So what is kept for the next reader holds nothing they may not see.
        let (_, out) = step(state, get(2, T, ben(), 8), &Shelf);
        assert_eq!(the_aid(replies(&out)[0]).sources.len(), 3, "{:?}", the_aid(replies(&out)[0]).sources);
    }
}

#[test]
fn each_commentator_is_cut_to_its_share() {
    let (_, out) = step(State::default(), get(1, T, ann(), 10), &Shelf);
    let passages = &writings(&out)[0].passages;
    let calvin = passages.split("\n\n## Henry").next().unwrap();
    // Two works: half of the 45,000 words each, then the mark that it was cut.
    assert_eq!(calvin.matches("word").count(), 22_500);
    assert!(calvin.ends_with("word […]") && !passages.contains("never reached"));
    assert!(passages.ends_with("## Henry: John Henry, Commentary (on Romans 10)\nHenry is brief."));
}

#[test]
fn what_cannot_be_summarised() {
    let (state, out) = step(State::default(), ask(1, T, ann(), ChapterSummaryOp::Get { book: "Obadiah".into(), chapter: 1 }), &Shelf);
    // Nothing to write from: the model is not asked, and whoever follows is told why at once.
    assert!(writings(&out).is_empty());
    let (state, so_far) = follow(state, writing(&out), 0, T);
    assert_eq!(so_far, Ok(SoFar { more: String::new(), ended: true, error: Some("No commentary in the library is on this chapter yet.".into()), sources: vec![] }));
    let (state, out) = step(state, ask(2, T, ann(), ChapterSummaryOp::Get { book: "Nowhere".into(), chapter: 3 }), &Shelf);
    assert_eq!(refusal(&out), "Not a Bible chapter: 'Nowhere 3'");
    let (_, out) = step(state, ask(3, T, ann(), ChapterSummaryOp::Look { book: "Romans".into(), chapter: 99 }), &Shelf);
    assert_eq!(refusal(&out), "Not a Bible chapter: 'Romans 99'");
}

#[test]
fn the_limit_read_is_the_one_enforced() {
    let read = |state, reader| {
        let (state, out) = step(state, ask(5, T, reader, ChapterSummaryOp::DailyLimit), &Shelf);
        let result = replies(&out)[0].result.clone();
        (state, result)
    };
    let (state, result) = read(State::default(), owner());
    let Ok(Answer::Limit(l)) = result else { panic!("{result:?}") };
    assert_eq!((l.key.as_str(), l.label.as_str(), l.value, l.default, l.min, l.max), ("summaries_per_day", "New summaries a day", 10, 10, 0, 1000));
    assert!(l.help.starts_with("AI summaries of a chapter's commentaries"));
    let (state, result) = read(state, ann());
    assert_eq!(result, Err("Only the owner can do that.".into()));
    let (state, out) = step(state, ask(6, T, owner(), ChapterSummaryOp::SetDailyLimit(-1)), &Shelf);
    assert_eq!(refusal(&out), "New summaries a day must be between 0 and 1000.");
    // Set to three: three is read back, and three is what is enforced.
    let (state, _) = step(state, ask(7, T, owner(), ChapterSummaryOp::SetDailyLimit(3)), &Shelf);
    assert_eq!(state.daily_limit(), 3);
    let (_, result) = read(state, owner());
    assert!(matches!(result, Ok(Answer::Limit(LimitValue { value: 3, .. }))), "{result:?}");
}
