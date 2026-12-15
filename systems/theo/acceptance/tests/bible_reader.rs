//! The whole of `bible_reader` through its real wiring: the four study aids and `writing`.
//! The test plays the browser, the small AI model and readers (which receives the usage).

use g_bible_reader::{RootIn, RootOut, System};
use shared::*;

const T: u64 = 1_800_000_000;

/// A library that knows Romans 8 and one commentary on it.
struct Shelf;
impl Library for Shelf {
    fn understand(&self, typed: &str) -> Option<Reference> {
        let t = typed.to_lowercase();
        if t.starts_with("rom") && t.contains('8') {
            let verse = if t.contains(":28") { 28 } else { 0 };
            Some(Reference { book: "Romans".into(), from: (8, verse), to: (8, verse), written: if verse == 0 { "Romans 8".into() } else { "Romans 8:28".into() } })
        } else {
            None
        }
    }
    fn verses(&self, _: &Reference, _: &str) -> Vec<Verse> {
        vec![Verse { reference: "Romans 8:28".into(), chapter: 8, verse: 28, text: "And we know that all things work together for good".into() }]
    }
    fn written_on(&self, _: &Reference) -> Vec<WrittenOn> {
        vec![WrittenOn { place: "calvin-rom.8".into(), work: "Commentary on Romans".into(), author: "Calvin".into(), citation: "Calvin, Commentary on Romans 8".into(), on: "Romans 8".into(), text: "The Spirit bears witness.".into(), kind: WrittenKind::Commentary, marks: Marks::default() }]
    }
}

fn ann() -> Reader { Reader { id: 1, owner: false } }
fn bob() -> Reader { Reader { id: 2, owner: false } }

#[derive(Default)]
struct Seen {
    asked_of_model: Vec<WritingRequest>,
    usage: Vec<UsageReport>,
    replies: Vec<Reply>,
}

struct World {
    sys: System,
    seen: Seen,
    /// What the model writes back; None leaves the request unanswered until `model_writes`.
    model: Option<Result<&'static str, &'static str>>,
}

impl World {
    fn new() -> Self {
        World { sys: System::new(Box::new(Shelf)), seen: Seen::default(), model: Some(Ok("Written by the model.")) }
    }
    fn deliver(&mut self, msg: RootIn) {
        let mut pending = vec![msg];
        while let Some(msg) = pending.pop() {
            for out in self.sys.deliver(msg) {
                match out {
                    RootOut::Writer(req) => {
                        if let Some(model) = self.model { pending.push(RootIn::WriterReply(written(req.id, model))); }
                        self.seen.asked_of_model.push(req);
                    }
                    RootOut::Usage(u) => self.seen.usage.push(u),
                    RootOut::SummaryRequestsReply(r) | RootOut::ExplanationRequestsReply(r) | RootOut::IntroductionRequestsReply(r) | RootOut::FinderRequestsReply(r) => self.seen.replies.push(r),
                }
            }
        }
    }
    fn reply(&mut self, id: u64) -> Option<Result<Answer, String>> {
        let at = self.seen.replies.iter().position(|r| r.id == id)?;
        Some(self.seen.replies.remove(at).result)
    }
    fn summary(&mut self, id: u64, reader: Reader) {
        self.deliver(RootIn::SummaryRequests(ChapterSummaryRequest { id, now: T, reader, op: ChapterSummaryOp::Get { book: "Romans".into(), chapter: 8 } }));
    }
}

fn written(id: u64, model: Result<&str, &str>) -> WritingResult {
    WritingResult { id, result: model.map(|text| Written { text: text.into(), cost_micros: 700, model: "small".into() }).map_err(String::from) }
}
fn aid(reply: Option<Result<Answer, String>>) -> StudyAid {
    match reply { Some(Ok(Answer::Study(StudyAnswer::Aid(aid)))) => aid, other => panic!("{other:?}") }
}

#[test]
fn a_chapter_summary_is_written_once_paid_for_once_and_then_kept_for_everyone() {
    let mut w = World::new();
    w.summary(1, ann());
    let first = aid(w.reply(1));
    assert_eq!((first.text.as_str(), first.sources.as_slice(), first.model.as_str()), ("Written by the model.", &["Calvin, Commentary on Romans 8".to_string()][..], "small"));
    assert_eq!(w.seen.asked_of_model.len(), 1);
    assert_eq!(w.seen.asked_of_model[0].kind, WritingKind::ChapterSummary);
    assert!(w.seen.asked_of_model[0].passages.contains("The Spirit bears witness."), "the commentary went to the model");
    assert_eq!(w.seen.usage, [UsageReport { at: T, reader: Some(1), kind: WritingKind::ChapterSummary, cost_micros: 700 }]);
    // Bob gets the same summary; the model is not asked and nothing more is spent.
    w.summary(2, bob());
    assert_eq!(aid(w.reply(2)), first);
    assert_eq!((w.seen.asked_of_model.len(), w.seen.usage.len()), (1, 1));
}

#[test]
fn two_readers_asking_at_once_share_one_writing() {
    let mut w = World::new();
    w.model = None;
    w.summary(1, ann());
    w.summary(2, bob());
    assert_eq!(w.seen.asked_of_model.len(), 1, "the model is asked once");
    assert!(w.reply(1).is_none() && w.reply(2).is_none(), "both wait");
    let id = w.seen.asked_of_model[0].id;
    w.deliver(RootIn::WriterReply(written(id, Ok("One summary."))));
    assert_eq!(aid(w.reply(1)).text, "One summary.");
    assert_eq!(aid(w.reply(2)).text, "One summary.");
    assert_eq!(w.seen.usage.len(), 1);
}

#[test]
fn each_study_aid_gets_its_own_answer_back_when_several_are_being_written() {
    // Four parts share one writer. Their requests are in flight together and answered out of
    // order; each reply must find its way back to the part, and the reader, that asked.
    let mut w = World::new();
    w.model = None;
    w.summary(1, ann());
    w.deliver(RootIn::ExplanationRequests(ExplanationRequest { id: 2, now: T, reader: bob(), op: ExplanationOp::Explain { verses: "Rom 8:28".into(), question: String::new(), settings: Settings::default() } }));
    w.deliver(RootIn::FinderRequests(FindPassageRequest { id: 3, now: T, reader: ann(), op: FindPassageOp::Find { description: "all things work together".into() } }));
    let kinds: Vec<WritingKind> = w.seen.asked_of_model.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [WritingKind::ChapterSummary, WritingKind::Explanation, WritingKind::FindPassage]);
    let ids: Vec<u64> = w.seen.asked_of_model.iter().map(|r| r.id).collect();
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2], "the writer sees three different requests: {ids:?}");

    w.deliver(RootIn::WriterReply(written(ids[2], Ok("Romans 8:28"))));
    w.deliver(RootIn::WriterReply(written(ids[0], Ok("The summary."))));
    w.deliver(RootIn::WriterReply(written(ids[1], Ok("The explanation."))));
    assert_eq!(aid(w.reply(1)).text, "The summary.");
    assert_eq!(aid(w.reply(2)).text, "The explanation.");
    assert_eq!(w.reply(3), Some(Ok(Answer::Study(StudyAnswer::Passage("Romans 8:28".into())))));
    let mut spent: Vec<(Option<u64>, WritingKind)> = w.seen.usage.iter().map(|u| (u.reader, u.kind)).collect();
    spent.sort_by_key(|(reader, kind)| (*reader, *kind as u8));
    assert_eq!(spent.len(), 3, "each is counted once, against the reader it was for: {spent:?}");
    assert_eq!(spent.iter().filter(|(r, _)| *r == Some(1)).count(), 2);
    assert!(spent.contains(&(Some(2), WritingKind::Explanation)));
}

#[test]
fn a_failed_writing_is_told_to_the_reader_and_nothing_is_kept_or_charged() {
    let mut w = World::new();
    w.model = Some(Err("The model is not answering."));
    w.summary(1, ann());
    assert_eq!(w.reply(1), Some(Err("The model is not answering.".into())));
    assert!(w.seen.usage.is_empty());
    w.model = Some(Ok("Second try."));
    w.summary(2, ann());
    assert_eq!(aid(w.reply(2)).text, "Second try.");
    assert_eq!(w.seen.asked_of_model.len(), 2, "nothing was kept from the failure, so it was written again");
}

#[test]
fn a_suggestion_that_is_not_a_real_passage_never_reaches_the_reader() {
    let mut w = World::new();
    w.model = Some(Ok("Hezekiah 3:16"));
    w.deliver(RootIn::FinderRequests(FindPassageRequest { id: 1, now: T, reader: ann(), op: FindPassageOp::Find { description: "cleanliness is next to godliness".into() } }));
    let reply = w.reply(1).unwrap();
    assert!(matches!(&reply, Err(why) if why.contains("Couldn't find") && !why.contains("Hezekiah")), "{reply:?}");
    assert_eq!(w.seen.usage.len(), 1, "the model was still used, and that is counted");
}
