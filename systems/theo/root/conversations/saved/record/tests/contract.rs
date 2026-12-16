use c_conversations__saved__record::{step, Caller, In, Out, State};
use shared::{Answer, AskKind, Conversation, ConversationRemoved, FinishedAnswer, LiveChat, LiveChatOp, LiveChatReply, LiveChatRequest, Lookup, Outcome, PassageRead, Reader, Reply, Reused, SavedAnswer, SavedOp, SavedRequest, Settings, ShortVersion, Timing, TurnsReply, TurnsRequest, TurnsWanted};

const ANN: u64 = 1;
const BOB: u64 = 2;
const NO_SUCH: &str = "No such conversation";

fn reader(id: u64) -> Reader {
    Reader { id, owner: false }
}

fn finished(reader: u64, conversation: &str, at: u64, kind: AskKind, question: &str, answer: &str) -> FinishedAnswer {
    FinishedAnswer { reader, conversation: conversation.into(), asked_at: at, kind, question: question.into(), answer: answer.into(), lookups: vec![Lookup { label: format!("Searching for {question}"), detail: "find".into() }], read: vec![PassageRead { place: "calvin.rom.8".into(), citation: "Calvin on Romans 8".into() }], settings: Settings::default(), timing: Timing::default(), cost_micros: Some(100), reused: Reused::None, outcome: Outcome::Finished }
}

fn kept(state: State, f: FinishedAnswer) -> State {
    let (state, out) = step(state, In::Finished(f));
    assert!(out.is_empty());
    state
}

/// Ann has "a1" (two questions) and "a2"; Bob has "b1".
fn library() -> State {
    let state = kept(State::default(), finished(ANN, "a1", 10, AskKind::Answer, "What is adoption?", "Adoption is grace."));
    let state = kept(state, finished(ANN, "a1", 20, AskKind::Answer, "And assurance?", "Assurance follows."));
    let state = kept(state, finished(BOB, "b1", 30, AskKind::Answer, "Who wrote Hebrews?", "Nobody knows."));
    kept(state, finished(ANN, "a2", 40, AskKind::Answer, "Briefly: what is justification?", "A verdict."))
}

fn send(state: State, who: Reader, op: SavedOp) -> (State, Vec<Out>) {
    step(state, In::Requests(SavedRequest { id: 7, now: 500, reader: who, op }))
}

/// A request that is answered at once.
fn ask(state: State, who: Reader, op: SavedOp) -> (State, Result<SavedAnswer, String>) {
    let (state, out) = send(state, who, op);
    match out.as_slice() {
        [Out::RequestsReply(Reply { id: 7, result })] => (state, result.clone().map(|a| match a { Answer::Saved(s) => s, other => panic!("unexpected {other:?}") })),
        other => panic!("expected exactly one reply, got {other:?}"),
    }
}

/// A request that first asks answering.
fn ask_needing_answering(state: State, who: Reader, op: SavedOp) -> (State, LiveChatRequest) {
    let (state, out) = send(state, who, op);
    match out.as_slice() {
        [Out::LiveChats(r)] => (state, r.clone()),
        other => panic!("expected one request to answering, got {other:?}"),
    }
}

fn answering_says(state: State, to: &LiveChatRequest, result: Result<LiveChat, &str>) -> (State, Vec<Out>) {
    step(state, In::LiveChatsReply(LiveChatReply { id: to.id, result: result.map_err(String::from) }))
}

fn turns(state: State, who: u64, wanted: TurnsWanted) -> (State, Result<Vec<Conversation>, String>) {
    let (state, out) = step(state, In::Turns(Caller(3), TurnsRequest { id: 9, reader: reader(who), wanted }));
    match out.as_slice() {
        [Out::TurnsReply(Caller(3), TurnsReply { id: 9, result })] => (state, result.clone()),
        other => panic!("expected one turns reply to the same caller, got {other:?}"),
    }
}

fn open(state: State, who: u64, conversation: &str) -> (State, Conversation) {
    match ask(state, reader(who), SavedOp::Open { conversation: conversation.into() }) {
        (state, Ok(SavedAnswer::Conversation(c))) => (state, c),
        (_, other) => panic!("could not open: {other:?}"),
    }
}

fn one(conversation: &str) -> TurnsWanted {
    TurnsWanted::One { conversation: conversation.into(), up_to: None }
}

#[test]
fn conversations_are_private() {
    let state = library();
    // Listing: one's own only, newest first, titled from the first question.
    let (state, list) = ask(state, reader(ANN), SavedOp::List);
    let Ok(SavedAnswer::List(lines)) = list else { panic!("{list:?}") };
    assert_eq!(lines.iter().map(|l| (l.id.as_str(), l.title.as_str(), l.started)).collect::<Vec<_>>(), [("a2", "What is justification?", 40), ("a1", "What is adoption?", 10)]);
    // Opening: one's own; someone else's looks exactly like one that does not exist. Being the owner changes nothing.
    let (state, own) = open(state, ANN, "a1");
    assert_eq!(own.turns.len(), 2);
    let (state, theirs) = ask(state, reader(ANN), SavedOp::Open { conversation: "b1".into() });
    let (state, missing) = ask(state, reader(ANN), SavedOp::Open { conversation: "zz".into() });
    assert_eq!(theirs, Err(NO_SUCH.to_string()));
    assert_eq!(theirs, missing);
    let (state, as_owner) = ask(state, Reader { id: ANN, owner: true }, SavedOp::Open { conversation: "b1".into() });
    assert_eq!(as_owner, Err(NO_SUCH.to_string()));
    // Continuing and deleting someone else's: refused at once, answering is never asked, nothing is removed.
    let (state, r) = ask(state, reader(ANN), SavedOp::Continue { conversation: "b1".into(), random: vec![1; 16], settings: Settings::default() });
    assert!(r.is_err());
    let (state, r) = ask(state, reader(ANN), SavedOp::Delete { conversation: "b1".into() });
    assert_eq!(r, Err(NO_SUCH.to_string()));
    assert!(state.holds_words("Nobody knows."));
    // Continuing one's own: answering is asked on the reader's behalf, and its chat is the reply.
    let (state, to) = ask_needing_answering(state, reader(ANN), SavedOp::Continue { conversation: "a1".into(), random: vec![1; 16], settings: Settings::default() });
    assert_eq!((to.now, &to.reader, &to.op), (500, &reader(ANN), &LiveChatOp::Continue { conversation: "a1".into(), random: vec![1; 16], settings: Settings::default() }));
    let (state, out) = answering_says(state, &to, Ok(LiveChat::Opened("chat9".into())));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Reply { id: 7, result: Ok(Answer::Saved(SavedAnswer::Chat(c))) })] if c == "chat9"));
    // ... or answering's refusal, word for word.
    let (state, to) = ask_needing_answering(state, reader(ANN), SavedOp::Continue { conversation: "a1".into(), random: vec![1; 16], settings: Settings::default() });
    let (state, out) = answering_says(state, &to, Err("Busy elsewhere."));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Reply { id: 7, result: Err(why) })] if why == "Busy elsewhere."));
    // The words, for search, export and public links: only the named reader's.
    let (state, all) = turns(state, ANN, TurnsWanted::All);
    assert_eq!(all.unwrap().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a2", "a1"]);
    let (state, theirs) = turns(state, ANN, one("b1"));
    let (state, missing) = turns(state, ANN, one("zz"));
    assert_eq!(theirs, Err(NO_SUCH.to_string()));
    assert_eq!(theirs, missing);
    let (state, whole) = turns(state, ANN, one("a1"));
    assert_eq!(whole.unwrap()[0].turns.len(), 2);
    let (state, cut) = turns(state, ANN, TurnsWanted::One { conversation: "a1".into(), up_to: Some(0) });
    let cut = cut.unwrap();
    assert_eq!(cut[0].turns.iter().map(|t| t.question.as_str()).collect::<Vec<_>>(), ["What is adoption?"]);
    // A finished answer that claims another reader's conversation is not added to it.
    let state = kept(state, finished(ANN, "b1", 50, AskKind::Answer, "Intruding?", "Intruder words."));
    assert!(!state.holds_words("Intruder words."));
    assert_eq!(open(state, BOB, "b1").1.turns.len(), 1);
}

#[test]
fn delete_removes_everything() {
    let state = kept(library(), finished(ANN, "a1", 25, AskKind::Deeper, "What is adoption?", "Much more on adoption."));
    let (state, _) = step(state, In::ShortVersions(ShortVersion { reader: ANN, conversation: "a1".into(), question: "And assurance?".into(), text: "Briefly sure.".into(), unknown_citations: vec![] }));
    for words in ["What is adoption?", "Assurance follows.", "Much more on adoption.", "Briefly sure."] {
        assert!(state.holds_words(words), "{words}");
    }
    let (state, to) = ask_needing_answering(state, reader(ANN), SavedOp::Delete { conversation: "a1".into() });
    assert_eq!((&to.reader, &to.op), (&reader(ANN), &LiveChatOp::LetGo { conversation: "a1".into() }));
    let (state, out) = answering_says(state, &to, Ok(LiveChat::LetGo));
    match out.as_slice() {
        [Out::Removed(ConversationRemoved { conversation, at }), Out::RequestsReply(Reply { id: 7, result: Ok(Answer::Done) })] => assert_eq!((conversation.as_str(), *at), ("a1", 500), "which conversation, and when the reader asked"),
        other => panic!("expected the announcement and the reply, got {other:?}"),
    }
    for words in ["What is adoption?", "Adoption is grace.", "And assurance?", "Assurance follows.", "Much more on adoption.", "Briefly sure."] {
        assert!(!state.holds_words(words), "{words}");
    }
    let (state, gone) = ask(state, reader(ANN), SavedOp::Open { conversation: "a1".into() });
    assert_eq!(gone, Err(NO_SUCH.to_string()));
    let (state, gone) = turns(state, ANN, one("a1"));
    assert_eq!(gone, Err(NO_SUCH.to_string()));
    let (state, list) = ask(state, reader(ANN), SavedOp::List);
    assert!(matches!(list, Ok(SavedAnswer::List(l)) if l.len() == 1 && l[0].id == "a2"));
    // The others are untouched.
    assert!(state.holds_words("A verdict.") && state.holds_words("Nobody knows."));
}

#[test]
fn no_delete_while_answering() {
    // Asking to delete removes nothing by itself: the conversation is whole while answering has not replied.
    let (state, to) = ask_needing_answering(library(), reader(ANN), SavedOp::Delete { conversation: "a1".into() });
    let (state, still) = open(state, ANN, "a1");
    assert_eq!(still.turns.len(), 2);
    // Answering refuses: its sentence is the reply, nothing is removed, nothing is announced.
    let refusal = "Theo is answering in this conversation right now. Let it finish, or press Stop, then delete it.";
    let (state, out) = answering_says(state, &to, Err(refusal));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Reply { id: 7, result: Err(why) })] if why == refusal), "{out:?}");
    assert_eq!(open(state, ANN, "a1").1, still);
    // A reply that is not "let go" deletes nothing either.
    let (state, to) = ask_needing_answering(library(), reader(ANN), SavedOp::Delete { conversation: "a1".into() });
    let (state, out) = answering_says(state, &to, Ok(LiveChat::Opened("c".into())));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(Reply { id: 7, result: Err(_) })]), "{out:?}");
    // Nor does a reply nobody is waiting for, or the same reply a second time.
    let (state, out) = step(state, In::LiveChatsReply(LiveChatReply { id: 99, result: Ok(LiveChat::LetGo) }));
    assert!(out.is_empty());
    let (state, out) = answering_says(state, &to, Ok(LiveChat::LetGo));
    assert!(out.is_empty());
    assert_eq!(open(state, ANN, "a1").1, still);
}

#[test]
fn deeper_is_folded_in() {
    let mut deeper = finished(ANN, "a1", 25, AskKind::Deeper, "And assurance?", "Assurance, at length.");
    deeper.lookups.push(Lookup { label: "Reading Owen".into(), detail: "read".into() });
    deeper.read.push(PassageRead { place: "owen.1".into(), citation: "Owen".into() });
    deeper.cost_micros = Some(900);
    let (state, c) = open(kept(library(), deeper), ANN, "a1");
    assert_eq!(c.turns.len(), 2, "not a question of its own");
    assert_eq!(c.turns[0].extended, None);
    let last = &c.turns[1];
    assert_eq!((last.question.as_str(), last.answer.as_str(), last.extended.as_deref()), ("And assurance?", "Assurance follows.", Some("Assurance, at length.")));
    // Its lookups and passages are added without repeating those already there; its cost is added.
    assert_eq!(last.lookups.iter().map(|l| l.label.as_str()).collect::<Vec<_>>(), ["Searching for And assurance?", "Reading Owen"]);
    assert_eq!(last.read.iter().map(|p| p.place.as_str()).collect::<Vec<_>>(), ["calvin.rom.8", "owen.1"]);
    assert_eq!(last.cost_micros, Some(1000));
    // A go-deeper that wrote nothing changes nothing.
    let (state, after) = open(kept(state, finished(ANN, "a1", 26, AskKind::Deeper, "And assurance?", "  ")), ANN, "a1");
    assert_eq!(after, c);
    // A restoring answer is kept like an ordinary one.
    let (_, after) = open(kept(state, finished(ANN, "a1", 27, AskKind::Restore, "Again?", "Again.")), ANN, "a1");
    assert_eq!(after.turns.len(), 3);
}

#[test]
fn short_versions_need_the_owner() {
    let short = |reader, conversation: &str, question: &str, text: &str| In::ShortVersions(ShortVersion { reader, conversation: conversation.into(), question: question.into(), text: text.into(), unknown_citations: vec![] });
    // Written for Bob about Ann's conversation, or about none at all: dropped silently.
    let (state, out) = step(library(), short(BOB, "a1", "And assurance?", "Stolen short."));
    assert!(out.is_empty());
    let (state, out) = step(state, short(ANN, "zz", "And assurance?", "Stolen short."));
    assert!(out.is_empty());
    assert!(!state.holds_words("Stolen short."));
    // Written for Ann about her own: kept with the question it shortens, and no other.
    let (state, out) = step(state, short(ANN, "a1", "And assurance?", "Sure."));
    assert!(out.is_empty());
    let (state, out) = step(state, short(ANN, "a1", "A question never asked", "Lost."));
    assert!(out.is_empty());
    let (_, c) = open(state, ANN, "a1");
    assert_eq!(c.turns.iter().map(|t| t.short.as_deref()).collect::<Vec<_>>(), [None, Some("Sure.")]);
}

#[test]
fn titles_are_cut_at_a_word() {
    let title = |q: &str| open(kept(State::default(), finished(ANN, "t", 1, AskKind::Answer, q, "x")), ANN, "t").1.title;
    assert_eq!(title("  what does\nRom 8:28 mean?"), "What does Rom 8:28 mean?");
    assert_eq!(title("In one short paragraph: who was Athanasius?"), "Who was Athanasius?");
    assert_eq!(title("What is adoption? Please compare Calvin and Owen on it in detail."), "What is adoption?");
    assert_eq!(title("Compare the doctrine of adoption in Calvin and in the Westminster Standards"), "Compare the doctrine of adoption in Calvin…");
    assert_eq!(title(&"é".repeat(80)), "É".to_string() + &"é".repeat(49) + "…");
}

#[test]
fn wished_books_are_the_owners_and_carry_only_the_notes() {
    let answer = "Adoption is grace.\n\n**Sources**\n- Calvin\n\n**Beyond your library:** John Murray, Redemption Accomplished and Applied (1955), on adoption.\nIt is the standard treatment.\n\n---\nTrailing words.";
    let state = kept(library(), finished(BOB, "b1", 60, AskKind::Answer, "More?", answer));
    let state = kept(state, finished(ANN, "a2", 70, AskKind::Answer, "Short?", "## Beyond your library\nToo short."));
    let (state, refused) = ask(state, reader(ANN), SavedOp::WishedBooks);
    assert_eq!(refused, Err("Only the owner can do that.".to_string()));
    let (_, books) = ask(state, Reader { id: ANN, owner: true }, SavedOp::WishedBooks);
    assert_eq!(books, Ok(SavedAnswer::WishedBooks(vec!["**Beyond your library:** John Murray, Redemption Accomplished and Applied (1955), on adoption.\nIt is the standard treatment.".to_string()])));
}

#[test]
fn an_opened_conversation_is_shown_as_the_original_shows_it() {
    // Listed with the most recently answered first: a1 had the last answer, though a2 began later.
    let state = kept(library(), finished(ANN, "a1", 50, AskKind::Answer, "Third?", "Yes."));
    let (state, list) = ask(state, reader(ANN), SavedOp::List);
    let Ok(SavedAnswer::List(lines)) = list else { panic!("{list:?}") };
    assert_eq!(lines.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["a1", "a2"]);
    // A question with no answer says why, in the original's words; one with an answer says nothing.
    let mut stopped = finished(ANN, "a1", 60, AskKind::Answer, "Stopped?", "");
    stopped.outcome = Outcome::Stopped;
    let mut failed = finished(ANN, "a1", 70, AskKind::Answer, "Failed?", " ");
    failed.outcome = Outcome::Failed("The agent broke.".into());
    let mut partly = finished(ANN, "a1", 80, AskKind::Answer, "Partly?", "Some words.");
    (partly.outcome, partly.reused) = (Outcome::Failed("The agent broke.".into()), Reused::Some);
    let state = kept(kept(kept(state, stopped), failed), partly);
    let (state, c) = open(state, ANN, "a1");
    let shown: Vec<Outcome> = c.turns.iter().map(|t| t.outcome.clone()).collect();
    assert_eq!(shown, [Outcome::Finished, Outcome::Finished, Outcome::Finished, Outcome::Failed("The answer was stopped.".into()), Outcome::Failed("No answer was written to this question.".into()), Outcome::Finished]);
    // How much was reused is kept with each answer; a short version's unknown citations with it.
    assert_eq!((c.turns[0].reused, c.turns[5].reused), (Some(Reused::None), Some(Reused::Some)));
    let short = ShortVersion { reader: ANN, conversation: "a1".into(), question: "Third?".into(), text: "Yes (Rom. 99:1).".into(), unknown_citations: vec!["Rom. 99:1".into()] };
    let (state, _) = step(state, In::ShortVersions(short));
    let (_, c) = open(state, ANN, "a1");
    assert_eq!((c.turns[2].short.as_deref(), c.turns[2].short_unknown.clone()), (Some("Yes (Rom. 99:1)."), vec!["Rom. 99:1".to_string()]));
}
