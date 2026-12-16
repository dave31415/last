//! The whole of `saved` (record, search, export) through its real wiring, driven from its border.
//! The test plays everything outside it: answering (which hands over finished answers and agrees
//! or refuses to let go of a conversation), short versions, and public links.

use g_conversations__saved::{RootIn, RootOut, System};
use shared::*;

const T: u64 = 1_800_000_000;

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn bob() -> Reader { Reader { id: 2, owner: false } }

fn finished(reader: u64, conversation: &str, kind: AskKind, question: &str, answer: &str, at: u64) -> RootIn {
    RootIn::Finished(FinishedAnswer {
        reader, conversation: conversation.into(), asked_at: at, kind, question: question.into(), answer: answer.into(),
        lookups: vec![Lookup { label: "Reading Calvin".into(), detail: "inst.3.11".into() }],
        read: vec![PassageRead { place: "inst.3.11.2".into(), citation: "Calvin, Institutes 3.11.2".into() }],
        settings: Settings(vec![("Bible".into(), "KJV".into())]), timing: Timing::default(), cost_micros: Some(120_000),
        reused: Reused::None, outcome: Outcome::Finished,
    })
}

/// Saved with two readers' conversations in it. Ann's has a go-deeper answer folded in.
fn library() -> System {
    let mut sys = System::new();
    for msg in [
        finished(1, "c1", AskKind::Answer, "What is justification?", "Justification is by faith alone.", T),
        finished(1, "c1", AskKind::Deeper, "What is justification?", "At length: imputation of righteousness.", T + 60),
        finished(1, "c1", AskKind::Answer, "And sanctification?", "A lifelong work of the Spirit.", T + 120),
        finished(2, "c2", AskKind::Answer, "Who wrote Hebrews?", "The author is unknown; Apollos is one guess.", T + 200),
    ] {
        assert!(sys.deliver(msg).is_empty(), "keeping an answer says nothing to anyone");
    }
    sys
}

fn one(out: Vec<RootOut>) -> RootOut {
    assert_eq!(out.len(), 1, "{out:?}");
    out.into_iter().next().unwrap()
}

fn search(sys: &mut System, reader: Reader, words: &str) -> Vec<SearchMatch> {
    let req = SearchRequest { id: 7, now: T + 900, reader, words: words.into(), questions_only: false, from: None, to: None };
    match one(sys.deliver(RootIn::SearchRequests(req))) {
        RootOut::SearchRequestsReply(Reply { id: 7, result: Ok(Answer::Saved(SavedAnswer::Found(found))) }) => found,
        other => panic!("{other:?}"),
    }
}

fn export(sys: &mut System, reader: Reader, conversation: &str, extended: bool) -> Result<String, String> {
    let req = ExportRequest { id: 8, now: T + 900, reader, conversation: conversation.into(), question: None, whole: true, extended, form: DocumentForm::Markdown, site: String::new() };
    match one(sys.deliver(RootIn::ExportRequests(req))) {
        RootOut::ExportRequestsReply(Reply { id: 8, result: Ok(Answer::Saved(SavedAnswer::Document { text, .. })) }) => Ok(text),
        RootOut::ExportRequestsReply(Reply { id: 8, result: Err(why) }) => Err(why),
        other => panic!("{other:?}"),
    }
}

fn saved(sys: &mut System, reader: Reader, op: SavedOp) -> Vec<RootOut> {
    sys.deliver(RootIn::Requests(SavedRequest { id: 9, now: T + 900, reader, op }))
}

#[test]
fn a_reader_lists_and_opens_only_their_own() {
    let mut sys = library();
    let RootOut::RequestsReply(Reply { result: Ok(Answer::Saved(SavedAnswer::List(lines))), .. }) = one(saved(&mut sys, ann(), SavedOp::List)) else { panic!() };
    assert_eq!(lines.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["c1"]);
    let RootOut::RequestsReply(Reply { result: Ok(Answer::Saved(SavedAnswer::Conversation(c))), .. }) = one(saved(&mut sys, ann(), SavedOp::Open { conversation: "c1".into() })) else { panic!() };
    assert_eq!(c.turns.len(), 2, "go deeper is not a question of its own");
    assert_eq!(c.turns[0].extended.as_deref(), Some("At length: imputation of righteousness."));
    let RootOut::RequestsReply(Reply { result, .. }) = one(saved(&mut sys, bob(), SavedOp::Open { conversation: "c1".into() })) else { panic!() };
    assert!(result.is_err(), "Bob cannot open Ann's conversation");
}

#[test]
fn search_goes_through_the_record_and_finds_only_the_searchers_words() {
    let mut sys = library();
    let found = search(&mut sys, ann(), "imputation");
    assert_eq!(found.len(), 1, "a word in the go-deeper answer is found: {found:?}");
    assert_eq!((found[0].conversation.as_str(), found[0].turn), ("c1", 0));
    assert!(search(&mut sys, bob(), "imputation").is_empty(), "Bob finds nothing in Ann's conversation");
    assert_eq!(search(&mut sys, bob(), "Apollos").len(), 1);
    assert!(search(&mut sys, ann(), "Apollos").is_empty());
}

#[test]
fn a_short_version_is_kept_with_its_answer_and_then_found() {
    let mut sys = library();
    let short = |reader| RootIn::ShortVersions(ShortVersion { reader, conversation: "c1".into(), question: "And sanctification?".into(), text: "Holiness grows slowly, like a cedar.".into(), unknown_citations: vec![] });
    assert!(sys.deliver(short(2)).is_empty());
    assert!(search(&mut sys, ann(), "cedar").is_empty(), "a short version written for Bob is not kept in Ann's conversation");
    assert!(sys.deliver(short(1)).is_empty());
    let found = search(&mut sys, ann(), "cedar");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].turn, 1);
}

#[test]
fn export_lays_out_what_the_record_holds_and_only_for_its_reader() {
    let mut sys = library();
    let doc = export(&mut sys, ann(), "c1", false).unwrap();
    assert!(doc.contains("What is justification?") && doc.contains("Justification is by faith alone.") && doc.contains("A lifelong work of the Spirit."), "{doc}");
    assert!(!doc.contains("imputation"), "the regular answer was asked for");
    // Go deeper's version is that of the answer asked for; with none named, the last answer's, as
    // the original's export chooses.
    assert!(!export(&mut sys, ann(), "c1", true).unwrap().contains("imputation"));
    let req = ExportRequest { id: 9, now: T + 900, reader: ann(), conversation: "c1".into(), question: Some("What is justification?".into()), whole: true, extended: true, form: DocumentForm::Markdown, site: String::new() };
    let Some(Ok(Answer::Saved(SavedAnswer::Document { text, .. }))) = sys.deliver(RootIn::ExportRequests(req)).into_iter().find_map(|o| match o { RootOut::ExportRequestsReply(r) => Some(r.result), _ => None }) else { panic!() };
    assert!(text.contains("imputation") && text.contains("A lifelong work of the Spirit."), "{text}");
    assert!(export(&mut sys, bob(), "c1", false).is_err(), "Bob cannot export Ann's conversation");
}

#[test]
fn deleting_waits_for_answering_and_then_leaves_no_words_anywhere() {
    let mut sys = library();
    // Answering refuses: nothing is removed.
    let RootOut::LiveChats(ask) = one(saved(&mut sys, ann(), SavedOp::Delete { conversation: "c1".into() })) else { panic!() };
    assert_eq!(ask.op, LiveChatOp::LetGo { conversation: "c1".into() });
    let out = sys.deliver(RootIn::LiveChatsReply(LiveChatReply { id: ask.id, result: Err("Theo is answering in this conversation right now.".into()) }));
    assert!(matches!(one(out), RootOut::RequestsReply(Reply { id: 9, result: Err(_) })));
    assert_eq!(search(&mut sys, ann(), "justification").len(), 1);

    // Answering lets go: the conversation goes, and the deletion is announced.
    let RootOut::LiveChats(ask) = one(saved(&mut sys, ann(), SavedOp::Delete { conversation: "c1".into() })) else { panic!() };
    let out = sys.deliver(RootIn::LiveChatsReply(LiveChatReply { id: ask.id, result: Ok(LiveChat::LetGo) }));
    assert!(out.iter().any(|o| matches!(o, RootOut::Removed(r) if r.conversation == "c1")), "{out:?}");
    assert!(out.iter().any(|o| matches!(o, RootOut::RequestsReply(Reply { id: 9, result: Ok(_) }))), "{out:?}");
    assert!(search(&mut sys, ann(), "justification").is_empty());
    assert!(export(&mut sys, ann(), "c1", false).is_err());
    let turns = sys.deliver(RootIn::Turns(TurnsRequest { id: 3, reader: ann(), wanted: TurnsWanted::One { conversation: "c1".into(), up_to: None } }));
    assert!(matches!(one(turns), RootOut::TurnsReply(TurnsReply { id: 3, result: Err(_) })), "public links can no longer get its words");
    assert_eq!(search(&mut sys, bob(), "Apollos").len(), 1, "Bob's conversation is untouched");
}

#[test]
fn someone_else_cannot_delete_or_continue_and_answering_is_never_asked() {
    let mut sys = library();
    for op in [SavedOp::Delete { conversation: "c1".into() }, SavedOp::Continue { conversation: "c1".into(), random: vec![5; 16], settings: Settings::default() }] {
        assert!(matches!(one(saved(&mut sys, bob(), op)), RootOut::RequestsReply(Reply { result: Err(_), .. })));
    }
}

#[test]
fn continuing_opens_a_chat_through_answering() {
    let mut sys = library();
    let RootOut::LiveChats(ask) = one(saved(&mut sys, ann(), SavedOp::Continue { conversation: "c1".into(), random: vec![5; 16], settings: Settings::default() })) else { panic!() };
    assert!(matches!(&ask.op, LiveChatOp::Continue { conversation, .. } if conversation == "c1"));
    assert_eq!(ask.reader, ann());
    let out = sys.deliver(RootIn::LiveChatsReply(LiveChatReply { id: ask.id, result: Ok(LiveChat::Opened("chat9".into())) }));
    assert!(matches!(one(out), RootOut::RequestsReply(Reply { id: 9, result: Ok(Answer::Saved(SavedAnswer::Chat(chat))) }) if chat == "chat9"));
}

#[test]
fn public_links_is_given_words_only_for_the_reader_they_belong_to() {
    let mut sys = library();
    let ask = |reader| RootIn::Turns(TurnsRequest { id: 4, reader, wanted: TurnsWanted::One { conversation: "c1".into(), up_to: Some(0) } });
    let RootOut::TurnsReply(TurnsReply { id: 4, result: Ok(found) }) = one(sys.deliver(ask(ann()))) else { panic!() };
    assert_eq!((found.len(), found[0].turns.len()), (1, 1), "up to the first question only");
    assert!(matches!(one(sys.deliver(ask(bob()))), RootOut::TurnsReply(TurnsReply { result: Err(_), .. })));
}
