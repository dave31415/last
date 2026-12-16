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
    fn listed_on(&self, _: &[Reference]) -> Vec<OnPassage> {
        vec![OnPassage { place: "calvin-rom.8".into(), work: "calvin-rom".into(), sermon: false, author: "John Calvin".into(), title: "Commentary on Romans".into(), span: "Romans 8".into(), citation: "Calvin, Commentary on Romans 8".into(), words: 4, marks: Marks::default() }]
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
                        // The model writes its first words on the way, then the whole piece.
                        if let Some(model) = self.model {
                            pending.push(RootIn::WriterReply(written(req.id, model)));
                            if let Ok(text) = model { pending.push(RootIn::WriterWords(WritingWords { id: req.id, text: text[..text.len() / 2].into() })); }
                        }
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
impl World {
    /// Follow a writing from its beginning: what it has so far.
    fn follow(&mut self, summary: bool, reader: Reader, writing: u64) -> Result<SoFar, String> {
        self.deliver(if summary {
            RootIn::SummaryRequests(ChapterSummaryRequest { id: 900, now: T, reader, op: ChapterSummaryOp::Follow { writing, after: 0 } })
        } else {
            RootIn::ExplanationRequests(ExplanationRequest { id: 900, now: T, reader, op: ExplanationOp::Follow { writing, after: 0 } })
        });
        match self.reply(900) { Some(Ok(Answer::Study(StudyAnswer::SoFar(s)))) => Ok(s), Some(Err(why)) => Err(why), other => panic!("{other:?}") }
    }
}
fn writing(reply: Option<Result<Answer, String>>) -> u64 {
    match reply { Some(Ok(Answer::Study(StudyAnswer::Writing(n)))) => n, other => panic!("{other:?}") }
}
fn aid(reply: Option<Result<Answer, String>>) -> StudyAid {
    match reply { Some(Ok(Answer::Study(StudyAnswer::Aid(aid)))) => aid, other => panic!("{other:?}") }
}

#[test]
fn a_chapter_summary_is_written_once_paid_for_once_and_then_kept_for_everyone() {
    let mut w = World::new();
    w.summary(1, ann());
    // Ann is told at once which writing to follow, and following it has the whole summary.
    let n = writing(w.reply(1));
    let so_far = w.follow(true, ann(), n).unwrap();
    assert_eq!((so_far.more.as_str(), so_far.ended, so_far.error), ("Written by the model.", true, None));
    assert_eq!(so_far.sources.iter().map(|s| (s.place.as_str(), s.author.as_str(), s.name.as_str(), s.work.as_str(), s.on.as_str())).collect::<Vec<_>>(), [("calvin-rom.8", "John Calvin", "Calvin", "Commentary on Romans", "Romans 8")]);
    assert_eq!(w.seen.asked_of_model.len(), 1);
    assert_eq!(w.seen.asked_of_model[0].kind, WritingKind::ChapterSummary);
    assert!(w.seen.asked_of_model[0].passages.contains("The Spirit bears witness."), "the commentary went to the model");
    assert_eq!(w.seen.usage, [UsageReport { at: T, reader: Some(1), kind: WritingKind::ChapterSummary, cost_micros: 700 }]);
    // Bob gets the same summary at once; the model is not asked and nothing more is spent.
    w.summary(2, bob());
    let kept = aid(w.reply(2));
    assert_eq!((kept.text.as_str(), kept.sources, kept.model.as_str()), ("Written by the model.", so_far.sources, "small"));
    assert_eq!((w.seen.asked_of_model.len(), w.seen.usage.len()), (1, 1));
}

#[test]
fn two_readers_asking_at_once_share_one_writing_and_watch_it_grow() {
    let mut w = World::new();
    w.model = None;
    w.summary(1, ann());
    w.summary(2, bob());
    assert_eq!(w.seen.asked_of_model.len(), 1, "the model is asked once");
    let (hers, his) = (writing(w.reply(1)), writing(w.reply(2)));
    assert_eq!(hers, his, "both follow the one writing");
    // The model's words come in at the outer border under the writer's number, pass through
    // writing, and reach the summaries under their own number: each reader sees them as they come.
    let id = w.seen.asked_of_model[0].id;
    w.deliver(RootIn::WriterWords(WritingWords { id, text: "One ".into() }));
    assert_eq!(w.follow(true, ann(), hers), Ok(SoFar { more: "One ".into(), ended: false, error: None, sources: vec![] }));
    w.deliver(RootIn::WriterWords(WritingWords { id, text: "summary".into() }));
    assert_eq!(w.follow(true, bob(), his).unwrap().more, "One summary");
    w.deliver(RootIn::WriterReply(written(id, Ok("One summary."))));
    let end = w.follow(true, bob(), his).unwrap();
    assert_eq!((end.more.as_str(), end.ended, end.sources.len()), ("One summary.", true, 1));
    assert_eq!(w.seen.usage.len(), 1);
}

#[test]
fn each_study_aid_gets_its_own_answer_back_when_several_are_being_written() {
    // Four parts share one writer. Their requests are in flight together and answered out of
    // order; each reply, and the words on the way, must find the part, and the reader, that asked.
    let mut w = World::new();
    w.model = None;
    w.summary(1, ann());
    w.deliver(RootIn::ExplanationRequests(ExplanationRequest { id: 2, now: T, reader: bob(), op: ExplanationOp::Explain { verses: "Rom 8:28".into(), question: String::new(), settings: Settings::default() } }));
    w.deliver(RootIn::FinderRequests(FindPassageRequest { id: 3, now: T, reader: ann(), op: FindPassageOp::Find { description: "all things work together".into() } }));
    let (summary, explanation) = (writing(w.reply(1)), writing(w.reply(2)));
    let kinds: Vec<WritingKind> = w.seen.asked_of_model.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [WritingKind::ChapterSummary, WritingKind::Explanation, WritingKind::FindPassage]);
    let ids: Vec<u64> = w.seen.asked_of_model.iter().map(|r| r.id).collect();
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2], "the writer sees three different requests: {ids:?}");

    // Words for the explanation do not show in the summary, nor the other way; words for the
    // passage finder go nowhere.
    w.deliver(RootIn::WriterWords(WritingWords { id: ids[1], text: "The expl".into() }));
    w.deliver(RootIn::WriterWords(WritingWords { id: ids[2], text: "Rom".into() }));
    assert_eq!(w.follow(true, ann(), summary).unwrap().more, "");
    assert_eq!(w.follow(false, bob(), explanation).unwrap().more, "The expl");

    w.deliver(RootIn::WriterReply(written(ids[2], Ok("Romans 8:28"))));
    w.deliver(RootIn::WriterReply(written(ids[0], Ok("The summary."))));
    w.deliver(RootIn::WriterReply(written(ids[1], Ok("The explanation."))));
    assert_eq!(w.follow(true, ann(), summary).unwrap().more, "The summary.");
    assert_eq!(w.follow(false, bob(), explanation).unwrap().more, "The explanation.");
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
    let n = writing(w.reply(1));
    let so_far = w.follow(true, ann(), n).unwrap();
    assert_eq!((so_far.ended, so_far.error.as_deref()), (true, Some("The model is not answering.")));
    assert!(w.seen.usage.is_empty());
    w.model = Some(Ok("Second try."));
    w.summary(2, ann());
    let n = writing(w.reply(2));
    assert_eq!(w.follow(true, ann(), n).unwrap().more, "Second try.");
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
