use c_conversations__public_links::{step, In, Out, State};
use shared::*;

const T: u64 = 1_800_000_000;

/// Stands in for the library: a few places, one family, two events.
struct Shelf;
fn record(name: &str, kind: NameKind, related: &[&str]) -> NameRecord {
    NameRecord { name: name.into(), kind, title: name.into(), text: format!("about {name}"), entries: vec![], related: related.iter().map(|r| r.to_string()).collect() }
}
impl Library for Shelf {
    fn understand(&self, typed: &str) -> Option<Reference> {
        typed.starts_with("Acts").then(|| Reference { book: "Acts".into(), from: (14, 0), to: (14, 0), written: typed.into() })
    }
    fn family(&self, who: &str) -> Option<NameRecord> {
        match who.to_lowercase().as_str() {
            "abraham_58" => Some(record("abraham_58", NameKind::Person, &["isaac_616", "sarah_1"])),
            "isaac_616" => Some(record("isaac_616", NameKind::Person, &["abraham_58", "jacob_683"])),
            "jacob_683" => Some(record("jacob_683", NameKind::Person, &["isaac_616"])),
            _ => None,
        }
    }
    fn places_for(&self, places: &[String], reference: Option<&Reference>) -> Vec<NameRecord> {
        let mut found: Vec<NameRecord> = places.iter().filter(|p| ["antioch-1", "lystra", "jerusalem", "egypt", "shechem"].contains(&p.to_lowercase().as_str())).map(|p| record(&p.to_lowercase(), NameKind::Place, &[])).collect();
        if reference.is_some() {
            found.push(record("iconium", NameKind::Place, &[]));
        }
        found
    }
    fn events_for(&self, events: &[String], _periods: &[String], _reference: Option<&Reference>, _words: &str) -> Vec<NameRecord> {
        events.iter().filter_map(|e| match e.to_lowercase().as_str() {
            "kingdom-divided" => Some(record("kingdom-divided", NameKind::Event, &["shechem"])),
            "exodus-from-egypt" => Some(record("exodus-from-egypt", NameKind::Event, &["egypt"])),
            _ => None,
        }).collect()
    }
}

fn anna() -> Reader { Reader { id: 1, owner: false } }
fn ruth() -> Reader { Reader { id: 2, owner: false } }
fn owner() -> Reader { Reader { id: 9, owner: true } }

fn turn(question: &str, answer: &str) -> Turn {
    Turn {
        question: question.into(), asked_at: T - 500, answer: answer.into(), extended: None, short: None,
        lookups: vec![Lookup { label: "Reading Hodge".into(), detail: "st read hodge.3.1 for anna@example.com".into() }],
        read: vec![PassageRead { place: "hodge.3.1".into(), citation: "Hodge 3.1".into() }],
        settings: Settings(vec![("Reader".into(), "Anna".into())]),
        timing: Some(Timing::default()), cost_micros: Some(90_000), outcome: Outcome::Finished,
    }
}
fn chat() -> Conversation {
    let mut second = turn("And sanctification?", "It is God making us holy. See [Hodge \\[3.1\\]](#node:hodge.3.1) and [a site](https://example.com).");
    second.extended = Some("The thorough version.".into());
    second.short = Some("Holiness, briefly.".into());
    let mut first = turn("What is justification?", "God declaring a sinner righteous.");
    first.extended = Some("Justification at length.".into());
    Conversation { id: "c1".into(), title: "What is justification?".into(), started: T - 600, turns: vec![first, second, turn("Is it ever finished?", "Not in this life.")] }
}
/// What saved would give for `up_to`.
fn saved(conversation: &Conversation, up_to: u32) -> Conversation {
    let mut c = conversation.clone();
    c.turns.truncate(up_to as usize + 1);
    c
}

fn send(state: State, msg: In) -> (State, Vec<Out>) { step(state, msg, &Shelf) }
fn request(id: u64, now: u64, reader: Option<Reader>, op: LinkOp) -> In { In::Requests(LinkRequest { id, now, reader, op }) }
fn reply(out: &[Out]) -> Result<Answer, String> {
    match out { [Out::RequestsReply(r)] => r.result.clone(), other => panic!("expected one reply, got {other:?}") }
}
fn asked(out: &[Out]) -> TurnsRequest {
    match out { [Out::Turns(t)] => t.clone(), other => panic!("expected a request to saved, got {other:?}") }
}
/// Ask, and get the reply at once (for requests that do not wait).
fn ask(state: State, reader: Option<Reader>, op: LinkOp) -> (State, Result<Answer, String>) {
    let (state, out) = send(state, request(7, T, reader, op));
    (state, reply(&out))
}
/// Make a link, with saved giving `conversation` cut at `up_to`.
fn make_at(state: State, reader: Reader, conversation: &Conversation, up_to: u32, version: Version, random: u8, now: u64) -> (State, Result<Answer, String>) {
    let (state, out) = send(state, request(5, now, Some(reader), LinkOp::Make { conversation: conversation.id.clone(), up_to, version, random: vec![random; 16] }));
    let to_saved = asked(&out);
    let (state, out) = send(state, In::TurnsReply(TurnsReply { id: to_saved.id, result: Ok(vec![saved(conversation, up_to)]) }));
    (state, reply(&out))
}
fn make(state: State, reader: Reader, up_to: u32, version: Version, random: u8) -> (State, String) {
    let (state, result) = make_at(state, reader, &chat(), up_to, version, random, T);
    match result { Ok(Answer::Link(LinkAnswer::Made(key))) => (state, key), other => panic!("not made: {other:?}") }
}
fn page(state: State, key: &str) -> (State, PublicPage) {
    let (state, result) = ask(state, None, LinkOp::Page { key: key.into() });
    match result { Ok(Answer::Link(LinkAnswer::Page(p))) => (state, p), other => panic!("no page: {other:?}") }
}
fn lines(result: Result<Answer, String>) -> Vec<LinkLine> {
    match result { Ok(Answer::Link(LinkAnswer::Links(l))) => l, other => panic!("no links: {other:?}") }
}

#[test]
fn pages_come_only_from_saved() {
    // Making a link asks saved, for the reader who asked, and says nothing until saved answers.
    let (state, out) = send(State::default(), request(5, T, Some(anna()), LinkOp::Make { conversation: "c1".into(), up_to: 1, version: Version::Regular, random: vec![0xab; 16] }));
    let to_saved = asked(&out);
    assert_eq!(to_saved.reader, anna());
    assert_eq!(to_saved.wanted, TurnsWanted::One { conversation: "c1".into(), up_to: Some(1) });
    assert_eq!(state.pages(), 0);
    let (state, out) = send(state, In::TurnsReply(TurnsReply { id: to_saved.id, result: Ok(vec![saved(&chat(), 1)]) }));
    let key = "ab".repeat(16);
    assert_eq!(reply(&out), Ok(Answer::Link(LinkAnswer::Made(key.clone()))));
    let (state, p) = page(state, &key);
    // Exactly the questions saved gave, with saved's words; nothing after them.
    assert_eq!(p.title, "What is justification?");
    assert_eq!(p.turns.iter().map(|t| t.question.as_str()).collect::<Vec<_>>(), ["What is justification?", "And sanctification?"]);
    assert_eq!(p.turns[0].answer, "God declaring a sinner righteous.");
    assert!(p.turns[1].answer.starts_with("It is God making us holy."));
    assert_eq!((p.made, p.version, p.deleted), (T, Version::Regular, false));

    // What saved refuses is not published, and the reader is told saved's sentence.
    let (state, out) = send(state, request(6, T, Some(ruth()), LinkOp::Make { conversation: "c1".into(), up_to: 1, version: Version::Regular, random: vec![1; 16] }));
    let (state, out) = send(state, In::TurnsReply(TurnsReply { id: asked(&out).id, result: Err("No such conversation.".into()) }));
    assert_eq!(reply(&out), Err("No such conversation.".into()));
    assert_eq!(state.pages(), 1);
    // An answer saved does not have yet is not published either.
    let (state, result) = make_at(state, anna(), &chat(), 5, Version::Regular, 2, T);
    assert!(result.unwrap_err().contains("can't be found"));
    // A reply nobody is waiting for does nothing.
    let (state, out) = send(state, In::TurnsReply(TurnsReply { id: 99, result: Ok(vec![chat()]) }));
    assert!(out.is_empty());
    assert_eq!(state.pages(), 1);
    // A visitor cannot make one.
    let (_, result) = ask(state, None, LinkOp::Make { conversation: "c1".into(), up_to: 1, version: Version::Regular, random: vec![3; 16] });
    assert!(result.is_err());
}

#[test]
fn pages_do_not_change() {
    let (state, key) = make(State::default(), anna(), 1, Version::Regular, 1);
    let (state, before) = page(state, &key);
    // The conversation goes on and its answers change; other links are made and previewed.
    let mut later = chat();
    later.turns[0].answer = "Something else entirely.".into();
    later.turns[1].answer = "Rewritten.".into();
    let (state, other) = make_at(state, anna(), &later, 2, Version::Regular, 2, T + 100);
    assert!(other.is_ok());
    let (state, out) = send(state, request(8, T + 200, Some(anna()), LinkOp::Preview { conversation: "c1".into(), up_to: 1, version: Version::Regular }));
    let (state, out) = send(state, In::TurnsReply(TurnsReply { id: asked(&out).id, result: Ok(vec![saved(&later, 1)]) }));
    match reply(&out) { Ok(Answer::Link(LinkAnswer::Preview(p))) => assert_eq!(p.turns[1].answer, "Rewritten."), other => panic!("{other:?}") }
    assert_eq!(state.pages(), 2); // a preview keeps nothing
    let (state, _) = ask(state, Some(owner()), LinkOp::SetExample { key: key.clone(), shown: true });
    let (state, after) = page(state, &key);
    assert_eq!(before, after);
    // Taken down, it is gone.
    let (state, done) = ask(state, Some(anna()), LinkOp::TakeDown { key: key.clone() });
    assert_eq!(done, Ok(Answer::Done));
    let (_, result) = ask(state, None, LinkOp::Page { key });
    assert!(result.unwrap_err().contains("isn't here"));
}

#[test]
fn deleted_pages_are_emptied() {
    let (state, k1) = make(State::default(), anna(), 0, Version::Regular, 1);
    let (state, k2) = make(state, anna(), 2, Version::Regular, 2);
    let mut other = chat();
    other.id = "c2".into();
    let (state, k3) = make_at(state, ruth(), &other, 0, Version::Regular, 3, T);
    let k3 = match k3 { Ok(Answer::Link(LinkAnswer::Made(k))) => k, other => panic!("{other:?}") };
    let mut state = state;
    for k in [&k1, &k2, &k3] {
        state = ask(state, Some(owner()), LinkOp::SetExample { key: k.clone(), shown: true }).0;
    }
    let (state, examples) = ask(state, None, LinkOp::Examples);
    assert_eq!(lines(examples).iter().map(|l| l.key.clone()).collect::<Vec<_>>(), [k1.clone(), k2.clone(), k3.clone()]);

    let (state, out) = send(state, In::Removed(ConversationRemoved { conversation: "c1".into() }));
    assert!(out.is_empty());
    let mut state = state;
    for k in [&k1, &k2] {
        let (s, p) = page(state, k); // still opens
        state = s;
        assert!(p.deleted && p.turns.is_empty());
        assert!(!format!("{p:?}").contains("justification"));
    }
    let (state, p3) = page(state, &k3);
    assert!(!p3.deleted && p3.turns.len() == 1);
    let (state, examples) = ask(state, None, LinkOp::Examples);
    assert_eq!(lines(examples).iter().map(|l| l.key.clone()).collect::<Vec<_>>(), [k3]);
    // It cannot be put back among the examples, its pictures answer nothing, and its maker still sees it listed.
    let (state, again) = ask(state, Some(owner()), LinkOp::SetExample { key: k1.clone(), shown: true });
    assert!(again.is_err());
    let (state, picture) = ask(state, None, LinkOp::Picture { key: k1.clone(), wanted: PictureData::Places(vec![]) });
    assert!(picture.is_err());
    let (_, mine) = ask(state, Some(anna()), LinkOp::Mine);
    let mine = lines(mine);
    assert_eq!(mine.len(), 2);
    assert!(mine.iter().all(|l| l.deleted && !l.example && l.title.is_empty()));
}

#[test]
fn only_maker_or_owner_takes_down() {
    let (state, key) = make(State::default(), anna(), 1, Version::Regular, 1);
    let (state, by_other) = ask(state, Some(ruth()), LinkOp::TakeDown { key: key.clone() });
    assert_eq!(by_other, Err("No such public link.".into()));
    let (state, by_visitor) = ask(state, None, LinkOp::TakeDown { key: key.clone() });
    assert!(by_visitor.is_err());
    let (state, _) = page(state, &key); // still there
    // Each reader's list holds only their own.
    let (state, hers) = ask(state, Some(ruth()), LinkOp::Mine);
    assert!(lines(hers).is_empty());
    let (state, mine) = ask(state, Some(anna()), LinkOp::Mine);
    assert_eq!(lines(mine).iter().map(|l| l.key.clone()).collect::<Vec<_>>(), [key.clone()]);
    let (state, by_maker) = ask(state, Some(anna()), LinkOp::TakeDown { key: key.clone() });
    assert_eq!(by_maker, Ok(Answer::Done));
    assert_eq!(state.pages(), 0);
    // The owner may take down anyone's.
    let (state, key) = make(state, anna(), 1, Version::Regular, 2);
    let (state, by_owner) = ask(state, Some(owner()), LinkOp::TakeDown { key: key.clone() });
    assert_eq!(by_owner, Ok(Answer::Done));
    let (_, gone) = ask(state, None, LinkOp::Page { key });
    assert!(gone.is_err());
}

#[test]
fn pages_are_anonymous() {
    let (state, key) = make(State::default(), anna(), 1, Version::Regular, 1);
    let (state, p) = page(state, &key);
    for t in &p.turns {
        // Only the question and the one answer shown: nothing else kept about the turn comes along.
        assert!(t.lookups.is_empty() && t.read.is_empty() && t.settings == Settings::default());
        assert!(t.timing.is_none() && t.cost_micros.is_none() && t.extended.is_none() && t.short.is_none());
    }
    let shown = format!("{p:?}");
    assert!(!shown.contains("Anna") && !shown.contains("anna@example.com") && !shown.contains("thorough"));
    // Links into the app become their words; ordinary links stay.
    assert_eq!(p.turns[1].answer, "It is God making us holy. See Hodge [3.1] and [a site](https://example.com).");
    // The lists a visitor can get name no one either.
    let (state, _) = ask(state, Some(owner()), LinkOp::SetExample { key, shown: true });
    let (_, examples) = ask(state, None, LinkOp::Examples);
    assert!(!format!("{examples:?}").contains("Anna"));
}

#[test]
fn same_answers_same_link() {
    let (state, key) = make(State::default(), anna(), 1, Version::Regular, 1);
    let (state, again) = make(state, anna(), 1, Version::Regular, 2);
    assert_eq!(again, key);
    assert_eq!(state.pages(), 1);
    // Another question, another version, another reader, or other words: a new link each time.
    let (state, further) = make(state, anna(), 2, Version::Regular, 3);
    let (state, deeper) = make(state, anna(), 1, Version::Extended, 4);
    let (state, short) = make(state, anna(), 1, Version::Short, 5);
    let (state, theirs) = make(state, ruth(), 1, Version::Regular, 6);
    let mut changed = chat();
    changed.turns[1].answer = "Answered again.".into();
    let (state, reworded) = make_at(state, anna(), &changed, 1, Version::Regular, 7, T);
    let reworded = match reworded { Ok(Answer::Link(LinkAnswer::Made(k))) => k, other => panic!("{other:?}") };
    let mut all = vec![key.clone(), further, deeper.clone(), short.clone(), theirs, reworded];
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 6);
    assert_eq!(state.pages(), 6);
    // The version chooses the last answer only; earlier ones are the regular answers, and the
    // versions not shown are not on the page.
    let (state, p) = page(state, &deeper);
    assert_eq!((p.version, p.turns[1].answer.as_str(), p.turns[0].answer.as_str()), (Version::Extended, "The thorough version.", "God declaring a sinner righteous."));
    assert!(!format!("{p:?}").contains("making us holy") && !format!("{p:?}").contains("at length"));
    let (state, p) = page(state, &short);
    assert_eq!((p.version, p.turns[1].answer.as_str()), (Version::Short, "Holiness, briefly."));
    // A version the answer does not have is the regular one, so it is the link already made.
    let (state, plain) = make(state, anna(), 2, Version::Extended, 8);
    let (_, p) = page(state, &plain);
    assert_eq!(p.version, Version::Regular);
    assert_eq!(all.iter().filter(|k| **k == plain).count(), 1);
}

#[test]
fn visitors_see_only_what_the_page_names() {
    let answer = "Paul's road.\n\n```map\ntitle: The journey\nroute: antioch-1 -> lystra\npassage: Acts 14\n```\n\nHis fathers.\n\n```family\nabraham_58\n```\n\nThe kings.\n\n```timeline\ntitle: The kings\nevents: kingdom-divided\n```\n\n```text\nplaces: jerusalem\n```\n";
    let c = Conversation { id: "c3".into(), title: "q".into(), started: T, turns: vec![turn("Where did Paul go?", answer)] };
    let (state, made) = make_at(State::default(), anna(), &c, 0, Version::Regular, 1, T);
    let key = match made { Ok(Answer::Link(LinkAnswer::Made(k))) => k, other => panic!("{other:?}") };
    let see = |state: State, wanted: PictureData| -> (State, Result<String, String>) {
        let (state, result) = ask(state, None, LinkOp::Picture { key: key.clone(), wanted });
        (state, result.map(|a| match a { Answer::Link(LinkAnswer::Picture(text)) => text, other => panic!("{other:?}") }))
    };
    let places = |names: &[&str]| PictureData::Places(names.iter().map(|n| n.to_string()).collect());
    let events = |names: &[&str]| PictureData::Events(names.iter().map(|n| n.to_string()).collect());
    let refused = Err("Not shown on this page.".to_string());

    let (state, got) = see(state, places(&["antioch-1", "Lystra"]));
    assert_eq!(got, Ok("about antioch-1\nabout lystra".into()));
    let (state, got) = see(state, places(&["lystra", "jerusalem"])); // one stranger refuses the lot
    assert_eq!(got, refused);
    let (state, got) = see(state, places(&["egypt"]));
    assert_eq!(got, refused);
    let (state, got) = see(state, places(&["Acts 14"])); // the map's own passage
    assert_eq!(got, Ok("about iconium".into()));
    let (state, got) = see(state, places(&["iconium"])); // which makes its places askable
    assert!(got.is_ok());
    let (state, got) = see(state, places(&["Acts 16"]));
    assert_eq!(got, refused);
    let (state, got) = see(state, places(&["shechem"])); // the timeline's event happened there
    assert_eq!(got, Ok("about shechem".into()));

    let (state, got) = see(state, PictureData::Family("abraham_58".into()));
    assert_eq!(got, Ok("about abraham_58".into()));
    let (state, got) = see(state, PictureData::Family("isaac_616".into())); // one step out
    assert_eq!(got, Ok("about isaac_616".into()));
    let (state, got) = see(state, PictureData::Family("jacob_683".into())); // two
    assert_eq!(got, refused);

    let (state, got) = see(state, events(&["kingdom-divided"]));
    assert_eq!(got, Ok("about kingdom-divided".into()));
    let (state, got) = see(state, events(&["exodus-from-egypt"]));
    assert_eq!(got, refused);
    let (state, got) = see(state, events(&["Acts 14"])); // the map's passage is not a timeline's
    assert_eq!(got, refused);

    // A page that names nothing answers nothing, and a key that is no page is refused.
    let (state, bare) = make(state, anna(), 0, Version::Regular, 2);
    let (state, got) = ask(state, None, LinkOp::Picture { key: bare, wanted: places(&["lystra"]) });
    assert_eq!(got, refused.clone().map(|_| Answer::Done));
    let (_, got) = ask(state, None, LinkOp::Picture { key: "zz".into(), wanted: places(&["lystra"]) });
    assert_eq!(got, Err("No such page.".into()));
}

#[test]
fn the_owner_chooses_the_examples() {
    let (state, k1) = make(State::default(), anna(), 0, Version::Regular, 1);
    let (state, k2) = make(state, anna(), 1, Version::Regular, 2);
    let (state, by_reader) = ask(state, Some(anna()), LinkOp::SetExample { key: k2.clone(), shown: true });
    assert_eq!(by_reader, Err("Only the owner can do that.".into()));
    let (state, none) = ask(state, None, LinkOp::Examples);
    assert!(lines(none).is_empty());
    let mut state = state;
    for k in [&k2, &k1, &k2] { // in the order chosen; choosing again does not move it
        state = ask(state, Some(owner()), LinkOp::SetExample { key: k.clone(), shown: true }).0;
    }
    let (state, shown) = ask(state, None, LinkOp::Examples);
    assert_eq!(lines(shown).iter().map(|l| (l.key.clone(), l.example)).collect::<Vec<_>>(), [(k2.clone(), true), (k1.clone(), true)]);
    let (state, _) = ask(state, Some(owner()), LinkOp::SetExample { key: k2, shown: false });
    let (state, shown) = ask(state, None, LinkOp::Examples);
    assert_eq!(lines(shown).iter().map(|l| l.key.clone()).collect::<Vec<_>>(), [k1]);
    let (_, missing) = ask(state, Some(owner()), LinkOp::SetExample { key: "zz".into(), shown: true });
    assert_eq!(missing, Err("No such public link.".into()));
}

// ---- the owner's list of every link (kept apart: see src/owner.rs)

#[test]
fn only_the_owner_lists_every_link() {
    let everyone = |state: State, reader: Reader| {
        let (state, out) = send(state, In::Everyone(AllLinksRequest { id: 31, now: T + 100, reader }));
        match out.as_slice() {
            [Out::EveryoneReply(AllLinksReply { id: 31, result })] => (state, result.clone()),
            other => panic!("{other:?}"),
        }
    };
    let whole = chat();
    let (state, first) = make_at(State::default(), anna(), &whole, 0, Version::Regular, 1, T);
    let (state, second) = make_at(state, anna(), &whole, 1, Version::Regular, 2, T + 10);
    let (Ok(Answer::Link(LinkAnswer::Made(first))), Ok(Answer::Link(LinkAnswer::Made(second)))) = (first, second) else { panic!() };
    // A visitor opens the first page twice; the owner makes the second a front-page example.
    let (state, _) = page(state, &first);
    let (state, _) = page(state, &first);
    let (state, done) = ask(state, Some(owner()), LinkOp::SetExample { key: second.clone(), shown: true });
    assert_eq!(done, Ok(Answer::Done));
    // Anyone but the owner is refused, the maker too.
    let (state, refused) = everyone(state, anna());
    assert_eq!(refused, Err("Only the owner can do that.".to_string()));
    // The owner: every link, newest first, with how many questions it holds, the last of them, and how often it was opened.
    let (state, all) = everyone(state, owner());
    let all = all.unwrap();
    assert_eq!(all.iter().map(|l| (l.key.as_str(), l.questions, l.views, l.example, l.deleted)).collect::<Vec<_>>(), [(second.as_str(), 2, 0, Some(1), false), (first.as_str(), 1, 2, None, false)]);
    assert_eq!((all[0].title.as_str(), all[0].last.as_str(), all[0].made), (whole.turns[0].question.as_str(), whole.turns[1].question.as_str(), T + 10));
    // Who made each is a reader's number and nothing more: no name is kept here.
    assert!(all.iter().all(|l| l.maker == 1 && l.name.is_none()));
    // Once the conversation is deleted the links are still listed, emptied.
    let (state, _) = send(state, In::Removed(ConversationRemoved { conversation: whole.id.clone() }));
    let (_, all) = everyone(state, owner());
    assert!(all.unwrap().iter().all(|l| l.deleted && l.questions == 0 && l.title.is_empty() && l.example.is_none()));
}
