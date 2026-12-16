use c_conversations__public_links__pages::{step, In, Out, State};
use shared::*;

const T: u64 = 1_800_000_000;

fn anna() -> Reader { Reader { id: 1, owner: false } }
fn ruth() -> Reader { Reader { id: 2, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

fn turn(question: &str, answer: &str) -> Turn {
    Turn {
        question: question.into(), asked_at: T - 500, answer: answer.into(), extended: None, short: None,
        lookups: vec![Lookup { label: "Reading Hodge".into(), detail: "st read hodge.3.1 for anna@example.com".into() }],
        read: vec![PassageRead { place: "hodge.3.1".into(), citation: "Hodge 3.1".into() }],
        settings: Settings(vec![("Reader".into(), "Anna".into())]),
        timing: Some(Timing::default()), cost_micros: Some(90_000), outcome: Outcome::Finished, reused: None, short_unknown: vec![]
    }
}
const FIRST: &str = "What is justification?";
const SECOND: &str = "And sanctification?";
const THIRD: &str = "Is it ever finished?";
/// The conversation as saved holds it: three answered questions, and one that was stopped.
fn chat() -> Conversation {
    let mut second = turn(SECOND, "It is God making us holy. See [Hodge \\[3.1\\]](#node:hodge.3.1).\n\n```map\nplaces: lystra\n```\n");
    second.extended = Some("The thorough version.".into());
    second.short = Some("Holiness, briefly.".into());
    let mut first = turn(FIRST, "God declaring a sinner righteous.");
    first.extended = Some("Justification at length.".into());
    let mut stopped = turn("A question that was stopped?", "  ");
    stopped.outcome = Outcome::Stopped;
    Conversation { id: "c1".into(), title: FIRST.into(), started: T - 600, turns: vec![first, stopped, second, turn(THIRD, "Not in this life.")] }
}

fn request(id: u64, now: u64, reader: Option<Reader>, op: LinkOp) -> In { In::Requests(LinkRequest { id, now, reader, op }) }
fn reply(out: &[Out]) -> Result<Answer, String> {
    match out { [Out::RequestsReply(r)] => r.result.clone(), other => panic!("expected one reply, got {other:?}") }
}
fn asked(out: &[Out]) -> TurnsRequest {
    match out { [Out::Turns(t)] => t.clone(), other => panic!("expected a request to saved, got {other:?}") }
}
/// Ask, and get the reply at once (for requests that do not wait).
fn ask(state: State, reader: Option<Reader>, op: LinkOp) -> (State, Result<Answer, String>) {
    let (state, out) = step(state, request(7, T, reader, op));
    (state, reply(&out))
}
/// Sixteen random bytes that spell a key of this one letter, eight times, twice over.
fn random(letter: u8) -> Vec<u8> { vec![letter; 16] }
/// Make a link, with saved giving `conversation`.
fn make_at(state: State, reader: Reader, conversation: &Conversation, question: &str, earlier: bool, extended: bool, letter: u8, now: u64) -> (State, Result<Answer, String>) {
    let (state, out) = step(state, request(5, now, Some(reader), LinkOp::Make { conversation: conversation.id.clone(), question: question.into(), earlier, extended, random: random(letter) }));
    let to_saved = asked(&out);
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: to_saved.id, result: Ok(vec![conversation.clone()]) }));
    (state, reply(&out))
}
fn key_of(result: Result<Answer, String>) -> String {
    match result { Ok(Answer::Link(LinkAnswer::Made(key))) => key, other => panic!("not made: {other:?}") }
}
fn make(state: State, reader: Reader, question: &str, letter: u8) -> (State, String) {
    let (state, result) = make_at(state, reader, &chat(), question, true, false, letter, T);
    (state, key_of(result))
}
/// A visitor opens the page: what is handed to showing.
fn opened(state: State, key: &str) -> (State, WordingRequest) {
    let (state, out) = step(state, request(8, T + 50, None, LinkOp::Page { key: key.into(), draw: true }));
    match out.as_slice() { [Out::Wording(w)] => (state, w.clone()), other => panic!("expected a request to showing, got {other:?}") }
}
fn kept(state: State, key: &str) -> (State, Snapshot) {
    let (state, handed) = opened(state, key);
    (state, handed.page)
}
fn lines(result: Result<Answer, String>) -> Vec<LinkLine> {
    match result { Ok(Answer::Link(LinkAnswer::Links(l))) => l, other => panic!("no links: {other:?}") }
}
fn mine(state: State, reader: Reader) -> (State, Vec<LinkLine>) {
    let (state, result) = ask(state, Some(reader), LinkOp::Mine { conversation: None });
    (state, lines(result))
}
fn pairs(page: &Snapshot) -> Vec<(&str, &str)> {
    page.turns.iter().map(|t| (t.question.as_str(), t.answer.as_str())).collect()
}

#[test]
fn pages_come_only_from_saved() {
    // Making a link asks saved, for the reader who asked, and says nothing until saved answers.
    let (state, out) = step(State::default(), request(5, T, Some(anna()), LinkOp::Make { conversation: "c1".into(), question: format!(" {SECOND} "), earlier: true, extended: false, random: random(0) }));
    let to_saved = asked(&out);
    assert_eq!(to_saved.reader, anna());
    assert_eq!(to_saved.wanted, TurnsWanted::One { conversation: "c1".into(), up_to: None });
    assert_eq!(state.pages(), 0);
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: to_saved.id, result: Ok(vec![chat()]) }));
    assert_eq!(reply(&out), Ok(Answer::Link(LinkAnswer::Made("aaaaaaaa".into()))));
    // Exactly the questions up to the one named, with saved's words; the stopped one and what came after are not there.
    let (state, page) = kept(state, "aaaaaaaa");
    assert_eq!(pairs(&page), [(FIRST, "God declaring a sinner righteous."), (SECOND, chat().turns[2].answer.trim())]);
    assert_eq!((page.made, page.deleted), (T, None));

    // A question asked twice names its latest answer.
    let mut twice = chat();
    twice.turns.push(turn(FIRST, "Answered again, differently."));
    let (state, again) = make_at(state, anna(), &twice, FIRST, true, false, 1, T);
    let (state, page) = kept(state, &key_of(again));
    assert_eq!(page.turns.len(), 4);
    assert_eq!(page.turns[3].answer, "Answered again, differently.");

    // The preview names the questions a link would hold, and keeps nothing.
    let (state, out) = step(state, request(6, T, Some(anna()), LinkOp::Preview { conversation: "c1".into(), question: THIRD.into() }));
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: asked(&out).id, result: Ok(vec![chat()]) }));
    assert_eq!(reply(&out), Ok(Answer::Link(LinkAnswer::Preview(vec![FIRST.into(), SECOND.into(), THIRD.into()]))));
    assert_eq!(state.pages(), 2);

    // What saved refuses is not published, and the reader is told saved's sentence.
    let (state, out) = step(state, request(6, T, Some(ruth()), LinkOp::Make { conversation: "c1".into(), question: SECOND.into(), earlier: true, extended: false, random: random(2) }));
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: asked(&out).id, result: Err("No such conversation.".into()) }));
    assert_eq!(reply(&out), Err("No such conversation.".into()));
    // A question saved does not have, or one that was stopped, is not published either.
    let (state, result) = make_at(state, anna(), &chat(), "Something never asked?", true, false, 3, T);
    assert!(result.unwrap_err().contains("can't be found"));
    let (state, result) = make_at(state, anna(), &chat(), "A question that was stopped?", true, false, 3, T);
    assert!(result.unwrap_err().contains("can't be found"));
    assert_eq!(state.pages(), 2);
    // A reply nobody is waiting for does nothing.
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: 99, result: Ok(vec![chat()]) }));
    assert!(out.is_empty());
    // A visitor cannot make one.
    let (state, result) = ask(state, None, LinkOp::Make { conversation: "c1".into(), question: SECOND.into(), earlier: true, extended: false, random: random(4) });
    assert_eq!(result, Err("Sign in to do that.".into()));
    assert_eq!(state.pages(), 2);
}

#[test]
fn pages_do_not_change() {
    let (state, key) = make(State::default(), anna(), SECOND, 1);
    let (state, before) = kept(state, &key);
    // The conversation goes on and its answers change; other links are made; the owner features it; it is opened.
    let mut later = chat();
    later.turns[0].answer = "Something else entirely.".into();
    later.turns[2].answer = "Rewritten.".into();
    let (state, other) = make_at(state, anna(), &later, THIRD, true, false, 2, T + 100);
    assert!(other.is_ok());
    let (state, _) = ask(state, Some(owner()), LinkOp::SetExample { key: key.clone(), shown: true });
    let (state, after) = kept(state, &key);
    assert_eq!(before, after);
    // Taken down, it is gone.
    let (state, done) = ask(state, Some(anna()), LinkOp::TakeDown { key: key.clone() });
    assert_eq!(done, Ok(Answer::Done));
    let (_, result) = ask(state, None, LinkOp::Page { key, draw: true });
    assert!(result.unwrap_err().contains("isn't here"));
}

#[test]
fn deleted_pages_are_emptied() {
    let (state, k1) = make(State::default(), anna(), FIRST, 1);
    let (state, k2) = make(state, anna(), THIRD, 2);
    let mut other = chat();
    other.id = "c2".into();
    let (state, k3) = make_at(state, ruth(), &other, FIRST, true, false, 3, T);
    let k3 = key_of(k3);
    let mut state = state;
    for k in [&k1, &k2, &k3] {
        state = ask(state, Some(owner()), LinkOp::SetExample { key: k.clone(), shown: true }).0;
    }
    let (state, examples) = ask(state, None, LinkOp::Examples);
    assert_eq!(lines(examples).iter().map(|l| (l.key.clone(), l.questions)).collect::<Vec<_>>(), [(k1.clone(), 1), (k2.clone(), 3), (k3.clone(), 1)]);

    let (state, out) = step(state, In::Removed(ConversationRemoved { conversation: "c1".into(), at: T + 900 }));
    assert!(out.is_empty());
    let mut state = state;
    for k in [&k1, &k2] {
        let (s, page) = kept(state, k); // still opens
        state = s;
        assert_eq!((page.deleted, page.turns.len()), (Some(T + 900), 0));
        assert!(!format!("{page:?}").contains("justification"));
    }
    let (state, other_page) = kept(state, &k3);
    assert!(other_page.deleted.is_none() && other_page.turns.len() == 1);
    let (state, examples) = ask(state, None, LinkOp::Examples);
    assert_eq!(lines(examples).iter().map(|l| l.key.clone()).collect::<Vec<_>>(), [k3]);
    // Deleted a second time, the first time stands.
    let (state, _) = step(state, In::Removed(ConversationRemoved { conversation: "c1".into(), at: T + 5000 }));
    // It cannot be put back among the examples, and its maker still sees it listed, without words.
    let (state, again) = ask(state, Some(owner()), LinkOp::SetExample { key: k1.clone(), shown: true });
    assert_eq!(again, Err("No such public link.".into()));
    let (_, hers) = mine(state, anna());
    assert_eq!(hers.len(), 2);
    assert!(hers.iter().all(|l| l.deleted == Some(T + 900) && l.example.is_none() && l.title.is_empty() && l.last.is_empty() && l.questions == 1 && l.conversation == "c1"));
}

#[test]
fn only_maker_or_owner_takes_down() {
    let (state, key) = make(State::default(), anna(), SECOND, 1);
    let (state, by_other) = ask(state, Some(ruth()), LinkOp::TakeDown { key: key.clone() });
    assert_eq!(by_other, Err("No such public link.".into()));
    let (state, by_visitor) = ask(state, None, LinkOp::TakeDown { key: key.clone() });
    assert!(by_visitor.is_err());
    assert_eq!(state.pages(), 1); // still there
    // Each reader's list holds only their own; a visitor has none.
    let (state, hers) = mine(state, ruth());
    assert!(hers.is_empty());
    let (state, visitor) = ask(state, None, LinkOp::Mine { conversation: None });
    assert!(visitor.is_err());
    // Her list: newest first, each with its first and last question; and those of one conversation alone.
    let mut other = chat();
    other.id = "c2".into();
    let (state, second) = make_at(state, anna(), &other, FIRST, true, false, 2, T + 60);
    let second = key_of(second);
    let (state, all) = mine(state, anna());
    assert_eq!(all.iter().map(|l| (l.key.as_str(), l.title.as_str(), l.last.as_str(), l.questions, l.made, l.conversation.as_str())).collect::<Vec<_>>(), [(second.as_str(), FIRST, FIRST, 1, T + 60, "c2"), (key.as_str(), FIRST, SECOND, 2, T, "c1")]);
    let (state, of_one) = ask(state, Some(anna()), LinkOp::Mine { conversation: Some("c1".into()) });
    assert_eq!(lines(of_one).iter().map(|l| l.key.clone()).collect::<Vec<_>>(), [key.clone()]);
    let (state, by_maker) = ask(state, Some(anna()), LinkOp::TakeDown { key: key.clone() });
    assert_eq!(by_maker, Ok(Answer::Done));
    assert_eq!(state.pages(), 1);
    // The owner may take down anyone's.
    let (state, by_owner) = ask(state, Some(owner()), LinkOp::TakeDown { key: second.clone() });
    assert_eq!(by_owner, Ok(Answer::Done));
    let (_, gone) = ask(state, None, LinkOp::Page { key: second, draw: false });
    assert!(gone.is_err());
}

#[test]
fn pages_are_anonymous() {
    let (state, key) = make(State::default(), anna(), SECOND, 1);
    let (state, handed) = opened(state, &key);
    // Only each question and the one answer published: nothing else saved gave is kept or handed on.
    let shown = format!("{handed:?}");
    for word in ["Anna", "anna@example.com", "Reading Hodge", "Hodge 3.1", "90000", "thorough", "at length", "briefly"] {
        assert!(!shown.contains(word) && !state.holds(word), "{word}");
    }
    // The lists a visitor can get name no one either.
    let (state, _) = ask(state, Some(owner()), LinkOp::SetExample { key, shown: true });
    let (_, examples) = ask(state, None, LinkOp::Examples);
    assert!(!format!("{examples:?}").contains("Anna"));
}

#[test]
fn same_answers_same_link() {
    let (state, key) = make(State::default(), anna(), SECOND, 1);
    let (state, again) = make(state, anna(), SECOND, 2);
    assert_eq!(again, key);
    assert_eq!(state.pages(), 1);
    // Another question, that answer alone, its go-deeper version, another reader, or other words: a new link each time.
    let (state, further) = make(state, anna(), THIRD, 3);
    let (state, alone) = make_at(state, anna(), &chat(), SECOND, false, false, 4, T);
    let (state, deeper) = make_at(state, anna(), &chat(), SECOND, true, true, 5, T);
    let (state, theirs) = make(state, ruth(), SECOND, 6);
    let mut changed = chat();
    changed.turns[2].answer = "Answered again.".into();
    let (state, reworded) = make_at(state, anna(), &changed, SECOND, true, false, 7, T);
    let (alone, deeper) = (key_of(alone), key_of(deeper));
    let mut all = vec![key.clone(), further, alone.clone(), deeper.clone(), theirs, key_of(reworded)];
    all.sort();
    all.dedup();
    assert_eq!((all.len(), state.pages()), (6, 6));
    // Go deeper chooses the last answer only; earlier ones are the regular answers.
    let (state, page) = kept(state, &deeper);
    assert_eq!(pairs(&page), [(FIRST, "God declaring a sinner righteous."), (SECOND, "The thorough version.")]);
    let (state, page) = kept(state, &alone);
    assert_eq!(page.turns.len(), 1);
    assert_eq!(page.turns[0].question, SECOND);
    // An answer with no go-deeper version is published as it is, so it is the link already made.
    let (state, plain) = make_at(state, anna(), &chat(), THIRD, true, true, 8, T);
    assert_eq!(all.iter().filter(|k| **k == key_of(plain.clone())).count(), 1);

    // Keys: 8 characters from the easy ones. Random bytes that spell a key in use are passed over
    // for the next eight; when every key they spell is in use, no link is made.
    assert!(all.iter().all(|k| k.len() == 8 && k.chars().all(|c| "abcdefghjkmnpqrstuvwxyz23456789".contains(c))));
    let mut bytes = vec![250, 255]; // too high to be a letter without favouring some: skipped
    bytes.extend([1u8; 8]); // "bbbbbbbb", in use
    bytes.extend([0, 1, 2, 3, 4, 5, 6, 30]);
    let mut other = chat();
    other.id = "c2".into();
    other.turns[0].answer = "Another conversation.".into();
    let (state, out) = step(state, request(5, T, Some(anna()), LinkOp::Make { conversation: "c2".into(), question: FIRST.into(), earlier: true, extended: false, random: bytes }));
    let (state, out) = step(state, In::TurnsReply(TurnsReply { id: asked(&out).id, result: Ok(vec![other.clone()]) }));
    assert_eq!(key_of(reply(&out)), "abcdefg9");
    other.turns[0].answer = "Yet another.".into();
    let (state, unlucky) = make_at(state, anna(), &other, FIRST, true, false, 1, T);
    assert_eq!(unlucky, Err("That link could not be made. Try again.".into()));
    assert_eq!(state.pages(), 7);
}

#[test]
fn the_owner_chooses_the_examples() {
    let (state, k1) = make(State::default(), anna(), FIRST, 1);
    let (state, k2) = make(state, anna(), SECOND, 2);
    let (state, by_reader) = ask(state, Some(anna()), LinkOp::SetExample { key: k2.clone(), shown: true });
    assert_eq!(by_reader, Err("Only the owner can do that.".into()));
    let (state, none) = ask(state, None, LinkOp::Examples);
    assert!(lines(none).is_empty());
    let mut state = state;
    for k in [&k2, &k1, &k2] { // in the order chosen; choosing again does not move it
        state = ask(state, Some(owner()), LinkOp::SetExample { key: k.clone(), shown: true }).0;
    }
    let (state, shown) = ask(state, None, LinkOp::Examples);
    assert_eq!(lines(shown).iter().map(|l| (l.key.clone(), l.example, l.title.clone(), l.questions)).collect::<Vec<_>>(), [(k2.clone(), Some(1), FIRST.to_string(), 2), (k1.clone(), Some(2), FIRST.to_string(), 1)]);
    let (state, _) = ask(state, Some(owner()), LinkOp::SetExample { key: k2, shown: false });
    let (state, shown) = ask(state, None, LinkOp::Examples);
    assert_eq!(lines(shown).iter().map(|l| l.key.clone()).collect::<Vec<_>>(), [k1]);
    let (_, missing) = ask(state, Some(owner()), LinkOp::SetExample { key: "zz".into(), shown: true });
    assert_eq!(missing, Err("No such public link.".into()));
}

#[test]
fn views_are_counted() {
    let (state, key) = make(State::default(), anna(), SECOND, 1);
    let (mut state, before) = mine(state, anna());
    assert_eq!(before[0].views, 0);
    let _ = Stored::take_rows(&mut state); // what making the link wrote
    // Opened three times; a picture fetched and a lookup made in between.
    let (state, _) = opened(state, &key);
    let (state, out) = step(state, request(8, T, None, LinkOp::Picture { key: key.clone(), number: 0 }));
    assert!(matches!(out.as_slice(), [Out::Wording(_)]));
    let (state, out) = step(state, request(8, T, None, LinkOp::Look { key: key.clone(), wanted: PictureData::Family("abraham_58".into()) }));
    assert!(matches!(out.as_slice(), [Out::Looking(_)]));
    let (state, _) = opened(state, &key);
    let (mut state, _) = opened(state, &key);
    // Only the count was written: one row, in the table of counts, and none of the page's words.
    let rows = Stored::take_rows(&mut state);
    assert_eq!(rows.iter().map(|r| r.table).collect::<Vec<_>>(), ["views"]);
    let (state, after) = mine(state, anna());
    assert_eq!(after[0].views, 3);
    // A page that is not there counts nothing; an emptied page still counts; taken down, its count goes too.
    let (state, missing) = ask(state, None, LinkOp::Page { key: "zzzzzzzz".into(), draw: true });
    assert!(missing.is_err());
    let (state, _) = step(state, In::Removed(ConversationRemoved { conversation: "c1".into(), at: T + 9 }));
    let (state, _) = opened(state, &key);
    let (state, after) = mine(state, anna());
    assert_eq!(after[0].views, 4);
    let (state, _) = ask(state, Some(anna()), LinkOp::TakeDown { key });
    let (state, key) = make(state, anna(), SECOND, 1);
    let (_, fresh) = mine(state, anna());
    assert_eq!((fresh[0].key.clone(), fresh[0].views), (key, 0));
}

#[test]
fn visitors_are_answered_by_showing_and_lookups() {
    let (state, key) = make(State::default(), anna(), SECOND, 1);
    let mut other = chat();
    other.id = "c2".into();
    other.turns[0].answer = "Words of another page.".into();
    let (state, _) = make_at(state, ruth(), &other, FIRST, true, false, 2, T);

    // Opening a page: showing is handed that page, and what it says is the visitor's reply, unchanged.
    let (state, out) = step(state, request(31, T, None, LinkOp::Page { key: key.clone(), draw: false }));
    let [Out::Wording(handed)] = out.as_slice() else { panic!("{out:?}") };
    assert_eq!((handed.wanted, handed.page.key.as_str(), handed.page.turns.len()), (Wording::Page { draw: false }, key.as_str(), 2));
    let said = LinkAnswer::Picture(PagePicture { kind: PictureKind::Map, source: "whatever showing says".into() });
    let (state, out) = step(state, In::WordingReply(WordingReply { id: handed.id, result: Ok(said.clone()) }));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Reply { id: 31, result: Ok(Answer::Link(a)) })] if *a == said));
    // The same reply a second time goes nowhere.
    let (state, out) = step(state, In::WordingReply(WordingReply { id: handed.id, result: Ok(said) }));
    assert!(out.is_empty());

    // One picture: the same page, and which picture.
    let (state, out) = step(state, request(32, T, None, LinkOp::Picture { key: key.clone(), number: 4 }));
    let [Out::Wording(handed)] = out.as_slice() else { panic!("{out:?}") };
    assert_eq!((handed.wanted, handed.page.key.as_str()), (Wording::Picture(4), key.as_str()));
    let (state, out) = step(state, In::WordingReply(WordingReply { id: handed.id, result: Err("No such picture.".into()) }));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Reply { id: 32, result: Err(why) })] if why == "No such picture."));

    // A lookup: lookups is handed this page's answers and no other page's.
    let wanted = PictureData::Places { names: vec!["lystra".into()], passage: String::new() };
    let (state, out) = step(state, request(33, T, None, LinkOp::Look { key: key.clone(), wanted: wanted.clone() }));
    let [Out::Looking(look)] = out.as_slice() else { panic!("{out:?}") };
    assert_eq!(look.wanted, wanted);
    assert_eq!(look.answers.len(), 2);
    assert!(look.answers[1].contains("places: lystra") && !format!("{look:?}").contains("another page"));
    let (state, out) = step(state, In::LookingReply(LookReply { id: look.id, result: Err("Not shown on this page.".into()) }));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Reply { id: 33, result: Err(why) })] if why == "Not shown on this page."));
    let (state, out) = step(state, request(34, T, None, LinkOp::Look { key: key.clone(), wanted: wanted.clone() }));
    let [Out::Looking(look)] = out.as_slice() else { panic!("{out:?}") };
    let (state, out) = step(state, In::LookingReply(LookReply { id: look.id, result: Ok(BrowseAnswer::Map { places: vec![], missing: vec![] }) }));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Reply { id: 34, result: Ok(Answer::Browse(BrowseAnswer::Map { .. })) })]));

    // A key that is no page, and a page that was emptied: nothing is handed on.
    for op in [LinkOp::Picture { key: "zz".into(), number: 0 }, LinkOp::Look { key: "zz".into(), wanted: wanted.clone() }] {
        assert_eq!(ask(State::default(), None, op).1, Err("No such page.".into()));
    }
    let (state, _) = step(state, In::Removed(ConversationRemoved { conversation: "c1".into(), at: T }));
    let (state, picture) = ask(state, None, LinkOp::Picture { key: key.clone(), number: 0 });
    let (_, look) = ask(state, None, LinkOp::Look { key, wanted });
    assert_eq!((picture, look), (Err("No such page.".into()), Err("No such page.".into())));
}

// ---- the owner's list of every link (kept apart: see src/owner.rs)

#[test]
fn only_the_owner_lists_every_link() {
    let everyone = |state: State, reader: Reader| {
        let (state, out) = step(state, In::Everyone(AllLinksRequest { id: 31, now: T + 100, reader }));
        match out.as_slice() {
            [Out::EveryoneReply(AllLinksReply { id: 31, result })] => (state, result.clone()),
            other => panic!("{other:?}"),
        }
    };
    let whole = chat();
    let (state, first) = make_at(State::default(), anna(), &whole, FIRST, true, false, b'a', T);
    let (state, second) = make_at(state, anna(), &whole, SECOND, true, false, b'b', T + 10);
    let (first, second) = (key_of(first), key_of(second));
    // A visitor opens the first page twice; the owner makes the second a front-page example.
    let (state, _) = opened(state, &first);
    let (state, _) = opened(state, &first);
    let (state, done) = ask(state, Some(owner()), LinkOp::SetExample { key: second.clone(), shown: true });
    assert_eq!(done, Ok(Answer::Done));
    // Anyone but the owner is refused, the maker too.
    let (state, refused) = everyone(state, anna());
    assert_eq!(refused, Err("Only the owner can do that.".to_string()));
    // The owner: every link, newest first, with how many questions it holds, the last of them, and how often it was opened.
    let (state, all) = everyone(state, owner());
    let all = all.unwrap();
    assert_eq!(all.iter().map(|l| (l.key.as_str(), l.questions, l.views, l.example, l.deleted)).collect::<Vec<_>>(), [(second.as_str(), 2, 0, Some(1), None), (first.as_str(), 1, 2, None, None)]);
    assert_eq!((all[0].title.as_str(), all[0].last.as_str(), all[0].made), (FIRST, SECOND, T + 10));
    // Who made each is a reader's number and nothing more: no name is kept here.
    assert!(all.iter().all(|l| l.maker == 1 && l.name.is_none()));
    // Once the conversation is deleted the links are still listed, emptied, with when that happened.
    let (state, _) = step(state, In::Removed(ConversationRemoved { conversation: whole.id.clone(), at: T + 200 }));
    let (_, all) = everyone(state, owner());
    let all = all.unwrap();
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|l| l.deleted == Some(T + 200) && l.questions == 1 && l.title.is_empty() && l.last.is_empty() && l.example.is_none()));
}
