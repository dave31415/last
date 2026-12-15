#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{
    ActivePerson, AllLinksRequest, Answer, AskAnswer, AttentionReport, ChatOp, ChatRequest, EventKind, FeedbackAnswer, FeedbackOp, FeedbackRequest, HappeningNow, LogOp, LogRequest,
    NowAnswering, NowOpen, OverviewOp, OwnerLink, PeopleAnswer, PeopleReply, Reader, RightNow, SeenList, UsageOp, UsageRequest, DAY,
};

/// How far back the counts of new things go, in days, however long ago the owner last looked.
pub const DAYS: u64 = 7;
/// How far back feedback is looked for, in days.
pub const FEEDBACK_DAYS: u32 = 3650;
/// How many of the latest sign-up and sign-in events are looked through.
pub const MOST_EVENTS: u32 = 200;
/// "Recently active" means seen within this many hours.
pub const RECENT_HOURS: u64 = 24;
const OWNER_ONLY: &str = "Only the owner can do that.";
const WRONG: &str = "A part of Theo gave the overview the wrong kind of answer.";

/// One request being answered: what it is, and what the parts asked have said so far.
#[derive(Default)]
struct Job {
    request: u64,
    now: u64,
    /// None only in a job that was never begun.
    op: Option<OverviewOp>,
    /// How many answers are still to come.
    left: u32,
    /// Everyone's number and name, and how many people are waiting to be approved.
    names: Vec<(u64, String)>,
    waiting: u32,
    /// When each answer that went wrong ended.
    problems: Vec<u64>,
    /// When each sign-up or sign-in event happened, and whether it was a sign-up.
    events: Vec<(u64, bool)>,
    feedback: u32,
    chats: Option<RightNow>,
    recent: Vec<ActivePerson>,
    links: Vec<OwnerLink>,
}
shared::stored!(struct Job { request, now, op, left, names, waiting, problems, events, feedback, chats, recent, links });

#[derive(Default)]
pub struct State {
    /// When the owner last looked at each list.
    seen: BTreeMap<SeenList, u64>,
    last_asked: u64,
    jobs: BTreeMap<u64, Job>,
    /// The number given to each question put to another part -> the job it is for.
    asked: BTreeMap<u64, u64>,
}
shared::stored!(struct State { seen, last_asked, jobs, asked });

impl State {
    /// How many requests are part-way through being answered. None are, between two outside messages.
    pub fn in_hand(&self) -> usize {
        self.jobs.len()
    }
}

/// What one of the parts asked has said.
enum Said {
    People(PeopleAnswer),
    Feedback(u32),
    Chats(RightNow),
    Links(Vec<OwnerLink>),
}

fn next(state: &mut State, job: u64) -> u64 {
    state.last_asked += 1;
    state.asked.insert(state.last_asked, job);
    state.last_asked
}

/// Begin a job: ask every part whose facts the page needs. Every question says who is asking,
/// so that the part that owns the facts can refuse too.
fn begin(state: &mut State, request: u64, now: u64, reader: Reader, op: OverviewOp) -> Vec<Out> {
    state.last_asked += 1;
    let job = state.last_asked;
    let mut out = Vec::new();
    let usage = |state: &mut State, op: UsageOp| Out::People(UsageRequest { id: next(state, job), now, op });
    out.push(usage(state, UsageOp::People));
    match op {
        OverviewOp::Attention | OverviewOp::MarkSeen(_) => {
            out.push(usage(state, UsageOp::Answers { reader: reader.clone(), days: DAYS as u32 }));
            out.push(Out::Log(LogRequest { id: next(state, job), now, op: LogOp::Events { days: DAYS, most: MOST_EVENTS } }));
            let op = FeedbackOp::All { days: Some(FEEDBACK_DAYS), open_only: true };
            out.push(Out::Feedback(FeedbackRequest { id: next(state, job), now, reader, name: String::new(), username: String::new(), op }));
        }
        OverviewOp::HappeningNow => {
            out.push(usage(state, UsageOp::RecentlyActive { hours: RECENT_HOURS }));
            out.push(Out::OpenChats(ChatRequest { id: next(state, job), now, reader, op: ChatOp::RightNow }));
        }
        OverviewOp::PublicLinks => out.push(Out::PublicLinks(AllLinksRequest { id: next(state, job), now, reader })),
    }
    state.jobs.insert(job, Job { request, now, op: Some(op), left: out.len() as u32, ..Job::default() });
    out
}

fn name(job: &Job, reader: u64) -> String {
    job.names.iter().find(|(id, _)| *id == reader).map_or("Unknown".to_string(), |(_, name)| name.clone())
}

/// Everything asked for has come: put it together.
fn finish(state: &State, job: Job) -> Result<PeopleAnswer, String> {
    Ok(match job.op {
        None => return Err(WRONG.to_string()),
        Some(OverviewOp::Attention | OverviewOp::MarkSeen(_)) => {
            let week_ago = job.now.saturating_sub(DAYS * DAY);
            let seen = |list: SeenList| state.seen.get(&list).copied();
            // Newer than the last look, and never more than a week old.
            let since = |list: SeenList| seen(list).unwrap_or(0).max(week_ago);
            let events = |signups: bool, list: SeenList| job.events.iter().filter(|(at, signup)| *signup == signups && *at > since(list)).count() as u32;
            PeopleAnswer::Attention(AttentionReport {
                waiting: job.waiting,
                feedback: job.feedback,
                answers: job.problems.iter().filter(|at| **at > since(SeenList::Answers)).count() as u32,
                signins: events(false, SeenList::SignIns),
                signups: events(true, SeenList::SignUps),
                seen_answers: seen(SeenList::Answers),
                seen_signins: seen(SeenList::SignIns),
                seen_signups: seen(SeenList::SignUps),
            })
        }
        Some(OverviewOp::HappeningNow) => {
            let chats = job.chats.clone().unwrap_or_default();
            PeopleAnswer::HappeningNow(HappeningNow {
                answering: chats.answering.into_iter().map(|a| NowAnswering { name: name(&job, a.reader), question: a.question, seconds: a.seconds }).collect(),
                open: chats.open.into_iter().map(|o| NowOpen { name: name(&job, o.reader), idle_seconds: o.idle_seconds, questions: o.questions, asleep: o.asleep }).collect(),
                recent: job.recent,
            })
        }
        Some(OverviewOp::PublicLinks) => {
            let named = |mut link: OwnerLink| {
                link.name = job.names.iter().find(|(id, _)| *id == link.maker).map(|(_, name)| name.clone());
                link
            };
            PeopleAnswer::PublicLinks(job.links.clone().into_iter().map(named).collect())
        }
    })
}

/// One of the parts asked has answered, or refused.
fn heard(mut state: State, asked: u64, said: Result<Said, String>) -> (State, Vec<Out>) {
    let Some(id) = state.asked.remove(&asked) else { return (state, vec![]) };
    let Some(job) = state.jobs.get_mut(&id) else { return (state, vec![]) };
    let kept = match said {
        Err(refused) => Err(refused),
        Ok(Said::People(PeopleAnswer::People(all))) => {
            job.waiting = all.iter().filter(|p| p.waiting).count() as u32;
            job.names = all.into_iter().map(|p| (p.account.id, p.account.name)).collect();
            Ok(())
        }
        Ok(Said::People(PeopleAnswer::AnswerReport(report))) => Ok(job.problems = report.problems.iter().map(|p| p.at).collect()),
        Ok(Said::People(PeopleAnswer::Events(events))) => Ok(job.events = events.iter().map(|e| (e.at, e.kind == EventKind::SignUp)).collect()),
        Ok(Said::People(PeopleAnswer::Active(recent))) => Ok(job.recent = recent),
        Ok(Said::People(_)) => Err(WRONG.to_string()),
        Ok(Said::Feedback(open)) => Ok(job.feedback = open),
        Ok(Said::Chats(chats)) => Ok(job.chats = Some(chats)),
        Ok(Said::Links(links)) => Ok(job.links = links),
    };
    job.left = job.left.saturating_sub(1);
    let (request, left) = (job.request, job.left);
    let result = match kept {
        // A refusal ends the job at once, in the refusing part's words. Its other answers are let go.
        Err(refused) => Err(refused),
        Ok(()) if left > 0 => return (state, vec![]),
        Ok(()) => match state.jobs.remove(&id) {
            Some(job) => finish(&state, job),
            None => Err(WRONG.to_string()),
        },
    };
    state.jobs.remove(&id);
    state.asked.retain(|_, job| *job != id);
    (state, vec![Out::RequestsReply(PeopleReply { id: request, result })])
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    match msg {
        In::Requests(req) => {
            if !req.reader.owner {
                return (state, vec![Out::RequestsReply(PeopleReply { id: req.id, result: Err(OWNER_ONLY.to_string()) })]);
            }
            if let OverviewOp::MarkSeen(list) = req.op {
                state.seen.insert(list, req.now);
            }
            let out = begin(&mut state, req.id, req.now, req.reader, req.op);
            (state, out)
        }
        In::PeopleReply(r) | In::LogReply(r) => heard(state, r.id, r.result.map(Said::People)),
        In::FeedbackReply(r) => {
            let said = r.result.and_then(|answer| match answer {
                Answer::Feedback(FeedbackAnswer::Entries(open)) => Ok(Said::Feedback(open.len() as u32)),
                _ => Err(WRONG.to_string()),
            });
            heard(state, r.id, said)
        }
        In::OpenChatsReply(r) => {
            let said = r.result.and_then(|answer| match answer {
                Answer::Asking(AskAnswer::RightNow(chats)) => Ok(Said::Chats(chats)),
                _ => Err(WRONG.to_string()),
            });
            heard(state, r.id, said)
        }
        In::PublicLinksReply(r) => heard(state, r.id, r.result.map(Said::Links)),
    }
}
