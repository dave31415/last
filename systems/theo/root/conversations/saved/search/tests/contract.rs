use c_conversations__saved__search::{step, In, Out, State, LIMIT, MARK_END, MARK_START};
use shared::*;

fn anna() -> Reader {
    Reader { id: 7, owner: false }
}

fn turn(question: &str, answer: &str) -> Turn {
    Turn {
        question: question.into(),
        asked_at: 0,
        answer: answer.into(),
        extended: None,
        short: None,
        lookups: vec![],
        read: vec![],
        settings: Settings::default(),
        timing: None,
        cost_micros: None,
        outcome: Outcome::Finished, reused: None, short_unknown: vec![]
    }
}

fn conv(id: &str, started: u64, turns: Vec<Turn>) -> Conversation {
    Conversation { id: id.into(), title: format!("Title of {id}"), started, turns }
}

/// The original's test conversations: a newer one with two questions, an older one with two.
fn library() -> Vec<Conversation> {
    let mut first = turn(
        "What do our standards say about recreation?",
        "WLC Q. 119 forbids unnecessary thoughts about our worldly recreations.\n\n**Sources**\n- *The Larger Catechism* — Q. 119",
    );
    first.extended = Some("The thorough version mentions sports and pastimes.".into());
    let mut second = turn("Which day is the Sabbath?", "WCF 21.7: the first day of the week, called the Lord's day.");
    second.short = Some("Sunday, the Christian Sabbath.".into());
    let mut god = turn("What is God?", "A Spirit, infinite and eternal.");
    god.read = vec![PassageRead { place: "hodge/st/1".into(), citation: "Hodge, ST I".into() }];
    let institutes = turn("Who wrote the Institutes? Briefly, please.", "Calvin wrote them.");
    vec![conv("old", 1_000, vec![god, institutes]), conv("sabbath", 2_000, vec![first, second])]
}

fn request(words: &str) -> SearchRequest {
    SearchRequest { id: 41, now: 5_000, reader: anna(), words: words.into(), questions_only: false, from: None, to: None }
}

/// Run one search over these conversations, checking the shape of the exchange on the way.
fn run(req: SearchRequest, conversations: Vec<Conversation>) -> Vec<SearchMatch> {
    let id = req.id;
    let (state, out) = step(State::default(), In::Requests(req));
    let out = match &out[..] {
        [Out::Turns(ask)] => {
            assert_eq!(state.waiting(), 1);
            let (state, out) = step(state, In::TurnsReply(TurnsReply { id: ask.id, result: Ok(conversations) }));
            assert_eq!(state.waiting(), 0);
            out
        }
        _ => out,
    };
    match &out[..] {
        [Out::RequestsReply(Reply { id: got, result: Ok(Answer::Saved(SavedAnswer::Found(m))) })] => {
            assert_eq!(*got, id);
            m.clone()
        }
        other => panic!("unexpected: {other:?}"),
    }
}

fn find(words: &str) -> Vec<(String, u32)> {
    run(request(words), library()).into_iter().map(|m| (m.conversation, m.turn)).collect()
}

fn at(id: &str, turn: u32) -> Vec<(String, u32)> {
    vec![(id.to_string(), turn)]
}

#[test]
fn search_covers_every_version() {
    assert_eq!(find("recreation "), at("sabbath", 0)); // the question
    assert_eq!(find("worldly"), at("sabbath", 0)); // the answer
    assert_eq!(find("PASTIMES"), at("sabbath", 0)); // the extended version, whatever the case
    assert_eq!(find("sunday"), at("sabbath", 1)); // the short version
    assert_eq!(find("Larger Catechism"), at("sabbath", 0)); // the sources in the answer
    assert_eq!(find("Hodge"), at("old", 0)); // the passages read
    assert_eq!(find("Institutes"), at("old", 1));
    assert_eq!(find("Lord's day"), at("sabbath", 1));
    assert_eq!(find("nonsense"), vec![]);

    let hit = &run(request("recreations"), library())[0];
    assert_eq!((hit.title.as_str(), hit.started), ("Title of sabbath", 2_000));
    assert_eq!(hit.question, "What do our standards say about recreation?");
    assert!(hit.snippet.contains(&format!("{MARK_START}recreations{MARK_END}")), "{:?}", hit.snippet);
    assert!(!hit.snippet.contains('*'));
    // matched in the extended version only: the snippet comes from there
    let hit = &run(request("pastimes"), library())[0];
    assert_eq!(hit.snippet, format!("The thorough version mentions sports and {MARK_START}pastimes{MARK_END}"));
}

#[test]
fn questions_only_skips_answers() {
    let only = |words: &str| {
        let mut req = request(words);
        req.questions_only = true;
        run(req, library())
    };
    assert_eq!(only("Lord's day"), vec![]);
    assert_eq!(only("worldly"), vec![]);
    assert_eq!(only("pastimes"), vec![]);
    assert_eq!(only("sunday"), vec![]);
    assert_eq!(only("Hodge"), vec![]);
    let hits = only("sabbath");
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].conversation.as_str(), hits[0].turn), ("sabbath", 1));
    // the snippet is the answer's beginning, nothing marked
    assert!(hits[0].snippet.starts_with("WCF 21.7: the first day"));
    assert!(!hits[0].snippet.contains(MARK_START));
}

#[test]
fn asks_only_for_the_searcher() {
    let (state, out) = step(State::default(), In::Requests(request("sabbath")));
    let first = match &out[..] {
        [Out::Turns(ask)] => {
            assert_eq!(ask.reader, anna());
            assert_eq!(ask.wanted, TurnsWanted::All);
            ask.id
        }
        other => panic!("unexpected: {other:?}"),
    };
    // a second reader searching at the same time is asked for separately, under another number
    let ben = Reader { id: 9, owner: true };
    let mut second = request("God");
    second.id = 42;
    second.reader = ben.clone();
    let (state, out) = step(state, In::Requests(second));
    let ben_ask = match &out[..] {
        [Out::Turns(ask)] => {
            assert_eq!(ask.reader, ben);
            assert_eq!(ask.wanted, TurnsWanted::All);
            assert_ne!(ask.id, first);
            ask.id
        }
        other => panic!("unexpected: {other:?}"),
    };
    // each reply goes to the search it was asked for, in whatever order they come
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: ben_ask, result: Ok(library()) }));
    match &out[..] {
        [Out::RequestsReply(Reply { id: 42, result: Ok(Answer::Saved(SavedAnswer::Found(m))) })] => {
            assert_eq!(m[0].conversation, "old")
        }
        other => panic!("unexpected: {other:?}"),
    }
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: first, result: Ok(vec![]) }));
    assert!(matches!(&out[..], [Out::RequestsReply(Reply { id: 41, result: Ok(Answer::Saved(SavedAnswer::Found(m))) })] if m.is_empty()));
    assert_eq!(state.waiting(), 0);
}

#[test]
fn every_word_is_needed_and_the_last_may_be_unfinished() {
    assert_eq!(find("God OR Sabbath"), vec![]);
    assert_eq!(find("sabbath OR nonsense"), vec![]);
    assert_eq!(find("sabbath christian"), at("sabbath", 1)); // words from the question and the short version
    assert_eq!(find("recr"), at("sabbath", 0)); // a word being typed
    assert_eq!(find("recr "), vec![]); // ... and finished
    assert_eq!(find("sabbath\" \"day"), at("sabbath", 1));
}

#[test]
fn a_quoted_phrase_must_appear_as_written() {
    assert_eq!(find("\"first day\""), at("sabbath", 1));
    assert_eq!(find("\"day first\""), vec![]);
    assert_eq!(find("day first"), at("sabbath", 1));
    assert_eq!(find("\"first da\""), vec![]); // a closed phrase is finished
    let hit = &run(request("\"Larger Catechism\""), library())[0];
    assert!(hit.snippet.contains(&format!("{MARK_START}Larger{MARK_END} {MARK_START}Catechism{MARK_END}")));
}

#[test]
fn nothing_typed_finds_nothing_without_asking() {
    for words in ["", "   ", "\"", "-", ")(", "^", "''", "* ", "\"\""] {
        for questions_only in [false, true] {
            let mut req = request(words);
            req.questions_only = questions_only;
            let (state, out) = step(State::default(), In::Requests(req));
            assert_eq!(state.waiting(), 0);
            assert!(matches!(&out[..], [Out::RequestsReply(Reply { id: 41, result: Ok(Answer::Saved(SavedAnswer::Found(m))) })] if m.is_empty()), "{words:?}");
        }
    }
    // odd punctuation is only a break between words
    for words in ["recreation\"", "NEAR(", "* OR", "\"sabbath -day", "{question}:", "a:b"] {
        run(request(words), library());
    }
}

#[test]
fn dates_bound_when_the_conversation_started() {
    let between = |from, to| {
        let mut req = request("the");
        req.from = from;
        req.to = to;
        let mut ids: Vec<String> = run(req, library()).into_iter().map(|m| m.conversation).collect();
        ids.dedup();
        ids
    };
    assert_eq!(between(None, None), ["sabbath", "old"]); // newest first
    assert_eq!(between(Some(2_000), None), ["sabbath"]);
    assert_eq!(between(None, Some(2_000)), ["old"]);
    assert_eq!(between(Some(1_001), Some(2_000)), Vec::<String>::new());
}

#[test]
fn at_most_fifty_newest_first() {
    let many: Vec<Conversation> = (0..60).map(|i| conv(&format!("c{i}"), i, vec![turn("What is grace?", "Favour.")])).collect();
    let hits = run(request("grace"), many);
    assert_eq!(hits.len(), LIMIT);
    assert_eq!(hits[0].conversation, "c59");
    assert_eq!(hits[49].conversation, "c10");
}

#[test]
fn a_long_answer_gives_a_few_words_around_the_match() {
    let long = format!("{} needle {}", "before ".repeat(40), "after ".repeat(40));
    let hits = run(request("needle"), vec![conv("c", 1, vec![turn("Q?", &long)])]);
    let s = &hits[0].snippet;
    assert!(s.starts_with('…') && s.ends_with('…'));
    assert!(s.contains(&format!("before {MARK_START}needle{MARK_END} after")));
    assert_eq!(s.split(' ').count(), 24);
}

#[test]
fn a_refusal_from_the_record_is_passed_on_and_strays_are_ignored() {
    let (state, out) = step(State::default(), In::Requests(request("sabbath")));
    let Out::Turns(ask) = &out[0] else { panic!() };
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: ask.id + 5, result: Ok(library()) }));
    assert!(out.is_empty());
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: ask.id, result: Err("No.".into()) }));
    assert!(matches!(&out[..], [Out::RequestsReply(Reply { id: 41, result: Err(why) })] if why == "No."));
    assert_eq!(state.waiting(), 0);
}

#[test]
fn the_words_that_matched_are_given() {
    // As the original: the words matched in the snippet and in the question, in small letters,
    // each once, in order; the last word typed matches the start of a word.
    let hit = &run(request("RECREATION"), library())[0];
    assert_eq!(hit.marks, ["recreation", "recreations"], "{hit:?}");
    let hit = &run(request("pastim"), library())[0];
    assert_eq!(hit.marks, ["pastimes"]);
    let mut req = request("recreation ");
    req.questions_only = true;
    assert_eq!(run(req, library())[0].marks, ["recreation"]);
}
