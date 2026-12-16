#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{check_limit, LimitSpec, AllowanceOp, AllowanceRequest, Answer, AnswerInProgress, AskAnswer, AskKind, AskOp, ChatId, Outcome, Put, PutOp, PutRequest, Reader, Reply};

/// How many answers may be written at once unless the owner says otherwise.
pub const ANSWERS_AT_ONCE: u32 = 5;
/// The owner's limit on answers at once, in the original's words for the settings page. It is
/// kept here, by the part that enforces it, so the value the owner sets is the value enforced.
pub const LIMIT: LimitSpec = LimitSpec { key: "max_active", default: ANSWERS_AT_ONCE as i64, min: 1, max: 50, label: "Answers at once", help: "Answers written at the same moment; more get \"Theo is busy\". Each takes up to about 0.5 GB of memory: about 4 on a 4 GB server, 8 on 8 GB." };
const BUSY: &str = "Theo is busy answering other questions. Please try again in a minute.";

/// An outside request on its way through readers and chats.
struct Job {
    request: u64,
    now: u64,
    reader: Reader,
    op: PutOp,
}
shared::stored!(struct Job { request, now, reader, op });

/// What a request to readers or chats was for.
enum Waiting {
    /// Chats is saying whether it would refuse the question, before anything else is asked.
    Check(Job),
    /// Readers is deciding whether the reader may ask.
    Allowance(Job),
    /// Chats is putting the question, stopping an answer or starting a chat over.
    Put(Job),
    /// Chats is putting the next question of a fresh answer's sequence to this chat.
    Step(ChatId),
}
shared::stored!(enum Waiting { Check(a), Allowance(a), Put(a), Step(a) });

/// An answer being written, or the whole sequence of a fresh answer. It holds one slot.
struct Run {
    reader: Reader,
    /// The question being answered now.
    question: String,
    since: u64,
    /// What readers will be told the reader asked.
    kind: AskKind,
    cost: Option<u64>,
    /// For a fresh answer: the questions still to put, the chosen one last.
    rest: VecDeque<String>,
    /// For a fresh answer: how many earlier questions are asked again first.
    restoring: u32,
}
shared::stored!(struct Run { reader, question, since, kind, cost, rest, restoring });

#[derive(Default)]
pub struct State {
    /// None: the default.
    at_once: Option<u32>,
    last_request: u64,
    waiting: BTreeMap<u64, Waiting>,
    /// Chat -> the answer being written in it.
    running: BTreeMap<ChatId, Run>,
}
shared::stored!(struct State { at_once, last_request, waiting, running });

impl State {
    /// How many answers are being written or are on their way to being started.
    pub fn in_progress(&self) -> u32 {
        let claimed = self.waiting.values().filter(|w| matches!(w, Waiting::Allowance(_)) || matches!(w, Waiting::Put(j) if !matches!(j.op, PutOp::Stop { .. }))).count();
        (claimed + self.running.len()) as u32
    }
}

fn send(state: &mut State, waiting: Waiting) -> u64 {
    state.last_request += 1;
    state.waiting.insert(state.last_request, waiting);
    state.last_request
}

fn put(state: &mut State, job: Job) -> Out {
    let (now, reader, op) = (job.now, job.reader.clone(), job.op.clone());
    Out::Chats(PutRequest { id: send(state, Waiting::Put(job)), now, reader, op })
}

/// Put the next question of a fresh answer's sequence to its chat.
fn next_step(state: &mut State, chat: ChatId, now: u64) -> Vec<Out> {
    let Some(run) = state.running.get_mut(&chat) else { return vec![] };
    let Some(question) = run.rest.pop_front() else { return vec![] };
    let kind = if run.rest.is_empty() { AskKind::Fresh } else { AskKind::Restore };
    let step = (kind == AskKind::Restore).then(|| (run.restoring + 1 - run.rest.len() as u32, run.restoring));
    (run.question, run.since) = (question.clone(), now);
    let reader = run.reader.clone();
    let id = send(state, Waiting::Step(chat.clone()));
    vec![Out::Chats(PutRequest { id, now, reader, op: PutOp::Ask { chat, question, kind, step } })]
}

/// The answer or sequence in this chat is over: free its slot and tell readers what it cost.
fn finish(state: &mut State, chat: &ChatId, now: u64) -> Vec<Out> {
    let Some(run) = state.running.remove(chat) else { return vec![] };
    state.last_request += 1; // readers' reply to this is not waited for
    vec![Out::Allowance(AllowanceRequest { id: state.last_request, now, reader: run.reader.id, op: AllowanceOp::Asked { kind: run.kind, cost_micros: run.cost } })]
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let reply = |id: u64, result: Result<AskAnswer, String>| vec![Out::RequestsReply(Reply { id, result: result.map(Answer::Asking) })];
    let out = match msg {
        In::Requests(req) => {
            let owner = req.reader.owner;
            let op = match req.op {
                AskOp::BeingAnswered | AskOp::AnswersAtOnce | AskOp::SetAnswersAtOnce(_) if !owner => return (state, reply(req.id, Err("Only the owner can do that.".to_string()))),
                AskOp::BeingAnswered => {
                    let mut all: Vec<AnswerInProgress> = state.running.values().map(|r| AnswerInProgress { reader: r.reader.id, question: r.question.clone(), seconds: req.now.saturating_sub(r.since) }).collect();
                    all.sort_by(|a, b| b.seconds.cmp(&a.seconds));
                    return (state, reply(req.id, Ok(AskAnswer::BeingAnswered(all))));
                }
                AskOp::AnswersAtOnce => {
                    let value = LIMIT.at(i64::from(state.at_once.unwrap_or(ANSWERS_AT_ONCE)));
                    return (state, vec![Out::RequestsReply(Reply { id: req.id, result: Ok(Answer::Limit(value)) })]);
                }
                AskOp::SetAnswersAtOnce(n) => {
                    if let Err(why) = check_limit(&LIMIT, n) {
                        return (state, reply(req.id, Err(why)));
                    }
                    state.at_once = Some(n as u32); // 1 to 50, checked above
                    return (state, vec![Out::RequestsReply(Reply { id: req.id, result: Ok(Answer::Done) })]);
                }
                AskOp::Stop { chat } => {
                    let stop = put(&mut state, Job { request: req.id, now: req.now, reader: req.reader, op: PutOp::Stop { chat } });
                    return (state, vec![stop]);
                }
                AskOp::Ask { chat, question } => PutOp::Ask { chat, question, kind: AskKind::Answer, step: None },
                AskOp::Deeper { chat, question } => PutOp::Ask { chat, question, kind: AskKind::Deeper, step: None },
                AskOp::Fresh { chat, turn, question, random } => PutOp::StartOver { chat, turn, question, random },
            };
            // Chats is asked first whether it would refuse (not the reader's chat, no words, busy,
            // answered elsewhere, changed): the original says those before the limits below.
            let (now, reader) = (req.now, req.reader.clone());
            let check = PutOp::Check(alloc::boxed::Box::new(op.clone()));
            let id = send(&mut state, Waiting::Check(Job { request: req.id, now, reader: req.reader, op }));
            vec![Out::Chats(PutRequest { id, now, reader, op: check })]
        }
        In::AllowanceReply(said) => match (state.waiting.remove(&said.id), said.allowed) {
            (Some(Waiting::Allowance(job)), Ok(_)) => vec![put(&mut state, job)],
            (Some(Waiting::Allowance(job)), Err(why)) => reply(job.request, Err(why)),
            (Some(other), _) => {
                state.waiting.insert(said.id, other); // not readers' to answer
                vec![]
            }
            (None, _) => vec![],
        },
        In::ChatsReply(done) => match (state.waiting.remove(&done.id), done.result) {
            (Some(Waiting::Check(job)), Err(why)) => reply(job.request, Err(why)),
            (Some(Waiting::Check(job)), Ok(_)) => {
                // A chat with an answer or a fresh answer's sequence under way takes nothing new, even
                // in the moments between two restoring questions when chats sees it as idle.
                let busy = matches!(&job.op, PutOp::Ask { chat, .. } | PutOp::StartOver { chat, .. } if state.running.contains_key(chat));
                if busy {
                    reply(job.request, Err("Still answering the last question".to_string()))
                } else if state.in_progress() >= state.at_once.unwrap_or(ANSWERS_AT_ONCE) {
                    reply(job.request, Err(BUSY.to_string()))
                } else {
                    // The slot is claimed from here, so two questions arriving together cannot both pass.
                    let (now, reader) = (job.now, job.reader.id);
                    let id = send(&mut state, Waiting::Allowance(job));
                    vec![Out::Allowance(AllowanceRequest { id, now, reader, op: AllowanceOp::MayAsk })]
                }
            }
            (Some(Waiting::Put(job)), Err(why)) => reply(job.request, Err(why)),
            (Some(Waiting::Put(job)), Ok(put)) => {
                let run = |question: String, kind, rest: VecDeque<String>| Run { reader: job.reader.clone(), question, since: job.now, kind, cost: None, restoring: (rest.len() as u32).saturating_sub(1), rest };
                match (job.op.clone(), put) {
                    (PutOp::Stop { .. }, _) => reply(job.request, Ok(AskAnswer::Stopping)),
                    (PutOp::Ask { chat, question, kind, .. }, _) => {
                        state.running.insert(chat, run(question, kind, VecDeque::new()));
                        reply(job.request, Ok(AskAnswer::Asked))
                    }
                    (PutOp::StartOver { question, .. }, Put::StartedOver { chat, earlier }) => {
                        let mut rest: VecDeque<String> = earlier.into();
                        rest.push_back(question);
                        state.running.insert(chat.clone(), run(String::new(), AskKind::Fresh, rest));
                        let mut out = reply(job.request, Ok(AskAnswer::Chat(chat.clone())));
                        out.extend(next_step(&mut state, chat, job.now));
                        out
                    }
                    (PutOp::StartOver { .. } | PutOp::Check(_), _) => reply(job.request, Err("That answer can't be refreshed.".to_string())),
                }
            }
            // Chats would not take the next question of a fresh answer: the sequence ends here.
            (Some(Waiting::Step(chat)), Err(_)) => {
                let since = state.running.get(&chat).map_or(0, |r| r.since);
                finish(&mut state, &chat, since)
            }
            (Some(Waiting::Step(_)), Ok(_)) => vec![],
            (Some(other), _) => {
                state.waiting.insert(done.id, other); // not chats' to answer
                vec![]
            }
            (None, _) => vec![],
        },
        In::Ended(ended) => match state.running.get_mut(&ended.chat) {
            None => vec![], // not an answer started here
            Some(run) => {
                if let Some(cost) = ended.cost_micros {
                    run.cost = Some(run.cost.unwrap_or(0).saturating_add(cost));
                }
                // A restoring answer that was stopped or failed: the fresh answer is not begun.
                let broken = matches!(ended.outcome, Outcome::Stopped | Outcome::Failed(_));
                let over = run.rest.is_empty() || broken;
                // Readers keeps how every answer ended, the restoring ones too. Its reply is not waited for.
                state.last_request += 1;
                let how = AllowanceOp::Ended { kind: ended.kind, outcome: ended.outcome, timing: ended.timing, reused: ended.reused };
                let mut out = vec![Out::Allowance(AllowanceRequest { id: state.last_request, now: ended.at, reader: ended.reader, op: how })];
                out.extend(if over { finish(&mut state, &ended.chat, ended.at) } else { next_step(&mut state, ended.chat, ended.at) });
                out
            }
        },
    };
    (state, out)
}
