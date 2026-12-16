//! The whole of `conversations` through its real wiring: answering, saved, short versions and
//! feedback together. (Public links is not written yet; nothing here goes through it.)
//! The test plays everything outside: the browser, readers, the AI agent and the small AI model.

use g_conversations::{RootIn, RootOut, System};
use shared::*;

const T: u64 = 1_800_000_000;

struct NoBooks;
impl Library for NoBooks {}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn bob() -> Reader { Reader { id: 2, owner: false } }

struct World {
    sys: System,
    now: u64,
    last_id: u64,
    seed: u8,
    events: Vec<ChatEvent>,
    commands: Vec<AgentCommand>,
    counted: Vec<(u64, AskKind, Option<u64>)>,
    replies: Vec<Reply>,
    /// What the small model was asked to write, and what it was reported to have cost.
    writing: Vec<WritingRequest>,
    usage: Vec<UsageReport>,
}

impl World {
    fn new() -> Self {
        World { sys: System::new(Box::new(NoBooks)), now: T, last_id: 0, seed: 0, events: vec![], commands: vec![], counted: vec![], replies: vec![], writing: vec![], usage: vec![] }
    }
    fn deliver(&mut self, msg: RootIn) {
        let mut pending = vec![msg];
        while let Some(msg) = pending.pop() {
            for out in self.sys.deliver(msg) {
                match out {
                    RootOut::Allowance(req) => match req.op {
                        AllowanceOp::MayAsk => pending.push(RootIn::AllowanceReply(AllowanceReply { id: req.id, allowed: Ok(None) })),
                        AllowanceOp::Asked { kind, cost_micros } => self.counted.push((req.reader, kind, cost_micros)),
                        // How each answer ended is readers' to keep; the whole of Theo is tested with it in theo.rs.
                        AllowanceOp::Ended { .. } => {}
                    },
                    RootOut::ChatEvents(e) => self.events.push(e),
                    RootOut::AgentCommands(c) => self.commands.push(c),
                    RootOut::Summarizer(req) => {
                        pending.push(RootIn::SummarizerReply(WritingResult { id: req.id, result: Ok(Written { text: "In short: favour, freely given [WCF 7.3].".into(), cost_micros: 900, model: "small".into() }) }));
                        self.writing.push(req);
                    }
                    RootOut::SummaryUsage(u) => self.usage.push(u),
                    RootOut::ChatRequestsReply(r) | RootOut::AskRequestsReply(r) | RootOut::MissedRequestsReply(r) | RootOut::SavedRequestsReply(r)
                    | RootOut::SearchRequestsReply(r) | RootOut::ExportRequestsReply(r) | RootOut::LinkRequestsReply(r) | RootOut::SummaryRequestsReply(r)
                    | RootOut::FeedbackRequestsReply(r) => self.replies.push(r),
                    // The owner's list of every link is asked for by readers; no test here asks for it (theo.rs does).
                    RootOut::AllLinksReply(_) => {}
                }
            }
        }
    }
    fn request(&mut self, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Answer, String> {
        self.last_id += 1;
        let id = self.last_id;
        self.deliver(make(id, self.now));
        let at = self.replies.iter().position(|r| r.id == id).unwrap_or_else(|| panic!("no reply to request {id}"));
        self.replies.remove(at).result
    }
    fn random(&mut self) -> Vec<u8> { self.seed += 1; vec![self.seed; 16] }
    fn open(&mut self, reader: Reader) -> ChatId {
        let random = self.random();
        match self.request(|id, now| RootIn::ChatRequests(ChatRequest { id, now, reader, op: ChatOp::Open { random, settings: Settings::default() } })) {
            Ok(Answer::Asking(AskAnswer::Chat(chat))) => chat,
            other => panic!("{other:?}"),
        }
    }
    fn ask_op(&mut self, reader: Reader, op: AskOp) -> Result<Answer, String> {
        self.request(|id, now| RootIn::AskRequests(AskRequest { id, now, reader, op }))
    }
    fn agent_answers(&mut self, chat: &str, words: &str) {
        for report in [AgentReport::Said(words.into()), AgentReport::Finished { cost_micros: Some(50), model_ms: None, steps: 1, reused: Reused::None, error: None }] {
            self.now += 1;
            self.deliver(RootIn::AgentEvents(AgentEvent { chat: chat.into(), now_ms: self.now * 1000, report }));
        }
    }
    /// Ask a question and have the agent answer it.
    fn answered(&mut self, reader: Reader, chat: &str, question: &str, words: &str) {
        assert_eq!(self.ask_op(reader, AskOp::Ask { chat: chat.into(), question: question.into() }), Ok(Answer::Asking(AskAnswer::Asked)));
        self.agent_answers(chat, words);
    }
    fn saved(&mut self, reader: Reader, op: SavedOp) -> Result<SavedAnswer, String> {
        self.request(|id, now| RootIn::SavedRequests(SavedRequest { id, now, reader, op })).map(|a| match a {
            Answer::Saved(s) => s,
            Answer::Done => SavedAnswer::List(vec![]),
            other => panic!("{other:?}"),
        })
    }
    fn conversations(&mut self, reader: Reader) -> Vec<ConversationLine> {
        match self.saved(reader, SavedOp::List) { Ok(SavedAnswer::List(lines)) => lines, other => panic!("{other:?}") }
    }
    fn conversation(&mut self, reader: Reader, id: &str) -> Result<Conversation, String> {
        self.saved(reader, SavedOp::Open { conversation: id.into() }).map(|a| match a { SavedAnswer::Conversation(c) => c, other => panic!("{other:?}") })
    }
    fn search(&mut self, reader: Reader, words: &str) -> Vec<SearchMatch> {
        let words = words.to_string();
        match self.request(|id, now| RootIn::SearchRequests(SearchRequest { id, now, reader, words, questions_only: false, from: None, to: None })) {
            Ok(Answer::Saved(SavedAnswer::Found(found))) => found,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn an_answer_is_saved_and_can_then_be_listed_opened_searched_and_exported() {
    let mut w = World::new();
    let chat = w.open(ann());
    w.answered(ann(), &chat, "What is grace?", "Grace is unmerited favour.");
    w.answered(ann(), &chat, "And mercy?", "Mercy withholds what is deserved.");

    let lines = w.conversations(ann());
    assert_eq!(lines.iter().map(|l| (l.id.as_str(), l.title.as_str())).collect::<Vec<_>>(), [(chat.as_str(), "What is grace?")]);
    let saved = w.conversation(ann(), &chat).unwrap();
    assert_eq!(saved.turns.iter().map(|t| (t.question.as_str(), t.answer.as_str())).collect::<Vec<_>>(), [("What is grace?", "Grace is unmerited favour."), ("And mercy?", "Mercy withholds what is deserved.")]);
    assert_eq!(w.search(ann(), "unmerited").len(), 1);
    assert!(w.search(bob(), "unmerited").is_empty() && w.conversations(bob()).is_empty(), "Bob sees none of it");
    let conversation = chat.clone();
    let doc = w.request(|id, now| RootIn::ExportRequests(ExportRequest { id, now, reader: ann(), conversation, question: None, whole: true, extended: false, form: DocumentForm::Markdown, site: String::new() }));
    assert!(matches!(doc, Ok(Answer::Saved(SavedAnswer::Document { text, .. })) if text.contains("Mercy withholds what is deserved.")));
    assert_eq!(w.counted, [(1, AskKind::Answer, Some(50)), (1, AskKind::Answer, Some(50))]);
}

#[test]
fn going_deeper_is_kept_as_the_extended_version_of_the_same_question() {
    let mut w = World::new();
    let chat = w.open(ann());
    w.answered(ann(), &chat, "What is grace?", "Grace is unmerited favour.");
    assert_eq!(w.ask_op(ann(), AskOp::Deeper { chat: chat.clone(), question: "What is grace?".into() }), Ok(Answer::Asking(AskAnswer::Asked)));
    assert!(matches!(w.commands.last(), Some(AgentCommand::Ask { question, .. }) if question.starts_with("Go deeper on my question")));
    w.agent_answers(&chat, "At length: common and saving grace.");
    let saved = w.conversation(ann(), &chat).unwrap();
    assert_eq!(saved.turns.len(), 1, "not a question of its own");
    assert_eq!((saved.turns[0].question.as_str(), saved.turns[0].extended.as_deref()), ("What is grace?", Some("At length: common and saving grace.")));
    assert_eq!(saved.turns[0].cost_micros, Some(100), "the costs of both are added");
    assert_eq!(w.search(ann(), "saving").len(), 1, "a word of the extended version is found");
    assert_eq!(w.counted.last(), Some(&(1, AskKind::Deeper, Some(50))));
}

#[test]
fn a_saved_conversation_can_be_continued_and_its_new_answers_join_it() {
    let mut w = World::new();
    let chat = w.open(ann());
    w.answered(ann(), &chat, "What is grace?", "Grace is unmerited favour.");
    let random = w.random();
    assert!(w.saved(bob(), SavedOp::Continue { conversation: chat.clone(), random: random.clone(), settings: Settings::default() }).is_err(), "Bob cannot continue Ann's conversation");
    let Ok(SavedAnswer::Chat(second)) = w.saved(ann(), SavedOp::Continue { conversation: chat.clone(), random, settings: Settings::default() }) else { panic!() };
    assert_ne!(second, chat);
    w.answered(ann(), &second, "And mercy?", "Mercy withholds what is deserved.");
    assert!(matches!(w.commands.last(), Some(AgentCommand::Ask { chat: c, conversation, continues: true, .. }) if *c == second && *conversation == chat));
    assert_eq!(w.conversations(ann()).len(), 1, "still one conversation");
    assert_eq!(w.conversation(ann(), &chat).unwrap().turns.len(), 2);
}

#[test]
fn deleting_waits_for_the_answer_then_removes_the_words_and_has_the_agent_forget() {
    let mut w = World::new();
    let chat = w.open(ann());
    w.answered(ann(), &chat, "What is grace?", "Grace is unmerited favour.");
    assert_eq!(w.ask_op(ann(), AskOp::Ask { chat: chat.clone(), question: "And mercy?".into() }), Ok(Answer::Asking(AskAnswer::Asked)));
    assert!(w.saved(ann(), SavedOp::Delete { conversation: chat.clone() }).is_err(), "not while an answer is being written in it");
    assert_eq!(w.conversations(ann()).len(), 1);
    w.agent_answers(&chat, "Mercy withholds what is deserved.");
    assert!(w.saved(bob(), SavedOp::Delete { conversation: chat.clone() }).is_err(), "and never by someone else");
    assert!(w.saved(ann(), SavedOp::Delete { conversation: chat.clone() }).is_ok());
    assert!(matches!(w.commands.last(), Some(AgentCommand::Forget { conversation }) if *conversation == chat));
    assert!(w.conversations(ann()).is_empty() && w.search(ann(), "grace").is_empty() && w.conversation(ann(), &chat).is_err());
    assert!(w.ask_op(ann(), AskOp::Ask { chat: chat.clone(), question: "Hello?".into() }).is_err(), "its chat was closed, so it cannot be saved again");
}

#[test]
fn a_short_version_is_written_checked_counted_and_kept_with_its_answer() {
    let mut w = World::new();
    let chat = w.open(ann());
    w.answered(ann(), &chat, "What is grace?", "Grace is unmerited favour, as the Confession says [WCF 7.3].");
    let kept_with = Some((chat.clone(), "What is grace?".to_string()));
    let summary = |reader, kept_with| move |id, now| RootIn::SummaryRequests(SummaryRequest { id, now, reader, answer: "Grace is unmerited favour, as the Confession says [WCF 7.3].".into(), audience: String::new(), kept_with });
    let reply = w.request(summary(ann(), kept_with.clone()));
    assert_eq!(reply, Ok(Answer::Summary(SummaryAnswer { text: "In short: favour, freely given [WCF 7.3].".into(), unknown_citations: vec![] })));
    assert_eq!(w.usage.iter().map(|u| (u.reader, u.kind, u.cost_micros)).collect::<Vec<_>>(), [(Some(1), WritingKind::ShortVersion, 900)]);
    assert_eq!(w.conversation(ann(), &chat).unwrap().turns[0].short.as_deref(), Some("In short: favour, freely given [WCF 7.3]."));
    assert_eq!(w.search(ann(), "freely").len(), 1, "a word of the short version is found");

    // Bob may have the same answer shortened, and pays for it, but it is not put into Ann's conversation.
    w.saved(ann(), SavedOp::Open { conversation: chat.clone() }).unwrap();
    let before = w.conversation(ann(), &chat).unwrap();
    assert!(w.request(summary(bob(), kept_with)).is_ok());
    assert_eq!(w.usage.len(), 2);
    assert_eq!(w.conversation(ann(), &chat).unwrap(), before);
}

#[test]
fn a_fresh_answer_leaves_the_old_conversation_and_saves_the_new_one_whole() {
    let mut w = World::new();
    let old = w.open(ann());
    w.answered(ann(), &old, "One?", "First.");
    w.answered(ann(), &old, "Two?", "Second.");
    let random = w.random();
    let Ok(Answer::Asking(AskAnswer::Chat(new))) = w.ask_op(ann(), AskOp::Fresh { chat: old.clone(), turn: 1, question: "Two?".into(), random }) else { panic!() };
    w.agent_answers(&new, "First.");
    w.agent_answers(&new, "Second, anew.");
    let mut ids: Vec<String> = w.conversations(ann()).into_iter().map(|l| l.id).collect();
    ids.sort();
    let mut want = vec![old.clone(), new.clone()];
    want.sort();
    assert_eq!(ids, want);
    assert_eq!(w.conversation(ann(), &new).unwrap().turns.iter().map(|t| t.answer.as_str()).collect::<Vec<_>>(), ["First.", "Second, anew."]);
    assert_eq!(w.conversation(ann(), &old).unwrap().turns[1].answer, "Second.");
    assert_eq!(w.counted.last(), Some(&(1, AskKind::Fresh, Some(100))));
}

#[test]
fn feedback_stands_alone() {
    let mut w = World::new();
    let note = |reader, text: &str| { let text = text.to_string(); move |id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name: "Ann".into(), username: "ann".into(), op: FeedbackOp::Message { kind: FeedbackKind::Suggestion, text, about: None } }) };
    assert!(w.request(note(ann(), "More Bavinck, please.")).is_ok());
    let mine = |reader| move |id, now| RootIn::FeedbackRequests(FeedbackRequest { id, now, reader, name: String::new(), username: String::new(), op: FeedbackOp::Mine });
    assert!(matches!(w.request(mine(ann())), Ok(Answer::Feedback(FeedbackAnswer::Entries(e))) if e.len() == 1));
    assert!(matches!(w.request(mine(bob())), Ok(Answer::Feedback(FeedbackAnswer::Entries(e))) if e.is_empty()));
    assert!(w.commands.is_empty() && w.events.is_empty() && w.counted.is_empty(), "nothing else stirred");
}

impl World {
    fn link(&mut self, reader: Option<Reader>, op: LinkOp) -> Result<LinkAnswer, String> {
        self.request(|id, now| RootIn::LinkRequests(LinkRequest { id, now, reader, op })).map(|a| match a {
            Answer::Link(l) => l,
            Answer::Done => LinkAnswer::Links(vec![]),
            other => panic!("{other:?}"),
        })
    }
    fn page(&mut self, key: &str) -> Result<PageShown, String> {
        self.link(None, LinkOp::Page { key: key.into(), draw: true }).map(|a| match a { LinkAnswer::Page(p) => p, other => panic!("{other:?}") })
    }
    fn publish(&mut self, reader: Reader, conversation: &str, question: &str, earlier: bool) -> Result<LinkAnswer, String> {
        let random = self.random();
        self.link(Some(reader), LinkOp::Make { conversation: conversation.into(), question: question.into(), earlier, extended: false, random })
    }
    fn my_links(&mut self, reader: Reader) -> Vec<LinkLine> {
        match self.link(Some(reader), LinkOp::Mine { conversation: None }) { Ok(LinkAnswer::Links(lines)) => lines, other => panic!("{other:?}") }
    }
}

#[test]
fn a_public_page_is_made_from_the_record_shows_only_what_was_chosen_and_outlives_changes() {
    let mut w = World::new();
    let chat = w.open(ann());
    w.answered(ann(), &chat, "What is grace?", "Grace is unmerited favour. See [Hodge](#node:hodge.3.1).");
    w.answered(ann(), &chat, "And mercy?", "Mercy withholds what is deserved.\n\n```map\nplaces: jericho\n```\n");
    w.answered(ann(), &chat, "A private one?", "Not for the page.");

    // What a link under the second answer would hold.
    assert_eq!(w.link(Some(ann()), LinkOp::Preview { conversation: chat.clone(), question: "And mercy?".into() }), Ok(LinkAnswer::Preview(vec!["What is grace?".into(), "And mercy?".into()])));
    // Bob cannot publish Ann's conversation: saved refuses him, and no page exists.
    assert!(w.publish(bob(), &chat, "And mercy?", true).is_err());
    let Ok(LinkAnswer::Made(key)) = w.publish(ann(), &chat, "And mercy?", true) else { panic!() };
    assert_eq!(key.len(), 8);

    // A visitor with no account opens it, and sees the first two questions only: pages gave
    // showing what it keeps, and showing's words came back through pages.
    let page = w.page(&key).unwrap();
    assert_eq!((page.title.as_str(), page.turns.len(), page.deleted), ("What is grace?", 2, false));
    assert_eq!(page.turns[0].pieces, [AnswerPiece::Words("Grace is unmerited favour. See Hodge.".into())]);
    assert_eq!(page.turns[1].question, "And mercy?");
    assert!(matches!(&page.turns[1].pieces[..], [AnswerPiece::Words(w), AnswerPiece::Picture(ShownPicture { number: 0, kind: PictureKind::Map, .. })] if w.starts_with("Mercy withholds")));
    assert!(!format!("{page:?}").contains("Not for the page"), "the later question is nowhere on it");
    // Its picture can be fetched, and may look up the place it names and no other.
    assert_eq!(w.link(None, LinkOp::Picture { key: key.clone(), number: 0 }), Ok(LinkAnswer::Picture(PagePicture { kind: PictureKind::Map, source: "places: jericho\n".into() })));
    assert_eq!(w.link(None, LinkOp::Picture { key: key.clone(), number: 1 }), Err("No such picture.".into()));
    let look = |names: &[&str]| LinkOp::Look { key: key.clone(), wanted: PictureData::Places { names: names.iter().map(|n| n.to_string()).collect(), passage: String::new() } };
    assert_eq!(w.request(|id, now| RootIn::LinkRequests(LinkRequest { id, now, reader: None, op: look(&["jericho"]) })), Ok(Answer::Browse(BrowseAnswer::Map { places: vec![], missing: vec![] })), "allowed; this test's library is empty");
    assert_eq!(w.request(|id, now| RootIn::LinkRequests(LinkRequest { id, now, reader: None, op: look(&["jerusalem"]) })), Err("Not shown on this page.".into()));

    // Publishing the same thing again gives the same link; that answer alone is another page.
    assert_eq!(w.publish(ann(), &chat, "And mercy?", true), Ok(LinkAnswer::Made(key.clone())));
    let Ok(LinkAnswer::Made(alone)) = w.publish(ann(), &chat, "And mercy?", false) else { panic!() };
    assert_ne!(alone, key);
    assert_eq!(w.page(&alone).unwrap().turns.len(), 1);

    // The conversation moves on; the page does not. Its maker's list shows both links, and that the first was opened twice.
    w.answered(ann(), &chat, "One more?", "Later words.");
    assert_eq!(w.page(&key).unwrap(), page);
    let mine = w.my_links(ann());
    assert_eq!(mine.iter().map(|l| (l.key.as_str(), l.questions, l.last.as_str(), l.views)).collect::<Vec<_>>(), [(alone.as_str(), 1, "And mercy?", 1), (key.as_str(), 2, "And mercy?", 2)]);
    assert!(w.my_links(bob()).is_empty());

    // Deleting the conversation empties the page, which still opens and says so.
    assert!(w.saved(ann(), SavedOp::Delete { conversation: chat.clone() }).is_ok());
    let gone = w.page(&key).unwrap();
    assert!(gone.deleted && gone.turns.is_empty() && gone.when.starts_with("Deleted on "));
    assert!(!format!("{gone:?}").contains("grace"), "none of its words remain");
    assert_eq!(w.link(None, LinkOp::Picture { key: key.clone(), number: 0 }), Err("No such page.".into()));
    assert!(w.my_links(ann()).iter().all(|l| l.deleted.is_some() && l.title.is_empty()));
}
