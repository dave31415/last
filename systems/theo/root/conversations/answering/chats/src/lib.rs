#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{Caller, In, Out};

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use shared::{
    AgentOrder, Answer, AnswerInProgress, AskAnswer, AskKind, ChatId, ChatOp, LiveChat, LiveChatOp, LiveChatReply, OpenChat, Put, PutOp,
    PutReply, Reader, Reply, RightNow, Settings, name_from,
};

/// An idle chat's agent is put to sleep after this long, and the chat is closed after `IDLE`.
pub const SUSPEND: u64 = 10 * 60;
pub const IDLE: u64 = 12 * 60 * 60;

const NO_CHAT: &str = "No such chat session (it may have expired). Start a new chat.";
const STILL: &str = "Still answering the last question";
const ELSEWHERE: &str = "This conversation is being answered on another device. Continue it there, or start a new chat.";
const CONTINUED: &str = "Answers in a continued conversation can't be refreshed yet.";
const CHANGED: &str = "This chat has changed on the server, so that answer can't be refreshed. Ask the question again in a new chat.";
const BUSY: &str = "Theo is answering in this conversation right now. Let it finish, or press Stop, then delete it.";
const OWNER: &str = "Only the owner can do that.";
const NO_NAME: &str = "The chat could not be opened. Please try again.";
const EMPTY: &str = "Empty message";

struct Chat {
    reader: Reader,
    conversation: String,
    /// Opened on a saved conversation.
    continued: bool,
    /// An answer has ended in it, so the agent has a conversation to go on from.
    answered: bool,
    settings: Settings,
    questions: Vec<String>,
    answering: bool,
    /// The agent is running for this chat (it starts with the first question).
    awake: bool,
    last_used: u64,
}
shared::stored!(struct Chat {
    reader, conversation, continued, answered, settings, questions, answering, awake, last_used,
});

#[derive(Default)]
pub struct State {
    chats: BTreeMap<ChatId, Chat>,
}
shared::stored!(struct State { chats });

impl State {
    /// How many chats are open, for the contract tests.
    pub fn open(&self) -> usize {
        self.chats.len()
    }

    /// Put long-idle chats to sleep and close those idle for half a day. Never one that is answering.
    fn tidy(&mut self, now: u64, out: &mut Vec<Out>) {
        self.chats.retain(|id, c| {
            let idle = now.saturating_sub(c.last_used);
            if c.answering || idle <= SUSPEND {
                return true;
            }
            sleep(id, c, out);
            idle <= IDLE
        });
    }

    /// The open chats no answer is being written in, the most recently used first.
    fn idle(&self, now: u64) -> Vec<OpenChat> {
        let mut open: Vec<OpenChat> = (self.chats.values().filter(|c| !c.answering))
            .map(|c| OpenChat { reader: c.reader.id, idle_seconds: now.saturating_sub(c.last_used), questions: c.questions.len() as u32, asleep: !c.awake })
            .collect();
        open.sort_by_key(|o| o.idle_seconds);
        open
    }

    fn mine(&mut self, chat: &str, reader: &Reader) -> Result<&mut Chat, String> {
        self.chats.get_mut(chat).filter(|c| c.reader.id == reader.id).ok_or_else(|| NO_CHAT.into())
    }

    /// A conversation is answered in one chat at a time: refuse if another chat on it is answering,
    /// otherwise put the others to sleep.
    fn one_at_a_time(&mut self, conversation: &str, but: &str, out: &mut Vec<Out>) -> Result<(), String> {
        self.elsewhere(conversation, but)?;
        let others = |(id, c): &(&ChatId, &mut Chat)| id.as_str() != but && c.conversation == conversation;
        self.chats.iter_mut().filter(others).for_each(|(id, c)| sleep(id, c, out));
        Ok(())
    }

    /// Refused if another chat on this conversation is answering.
    fn elsewhere(&self, conversation: &str, but: &str) -> Result<(), String> {
        let answering = self.chats.iter().any(|(id, c)| id.as_str() != but && c.conversation == conversation && c.answering);
        if answering { Err(ELSEWHERE.into()) } else { Ok(()) }
    }

    /// Whether a put would be refused, and why: the original's refusals, in the original's order.
    /// Nothing is changed.
    fn refusal(&self, reader: &Reader, op: &PutOp) -> Result<(), String> {
        let mine = |chat: &str| self.chats.get(chat).filter(|c| c.reader.id == reader.id).ok_or_else(|| String::from(NO_CHAT));
        match op {
            PutOp::Ask { chat, question, kind, .. } => {
                let c = mine(chat)?;
                if *kind == AskKind::Answer && question.trim().is_empty() {
                    return Err(EMPTY.into());
                }
                if c.answering {
                    return Err(STILL.into());
                }
                self.elsewhere(&c.conversation, chat)
            }
            PutOp::Stop { chat } => mine(chat).map(|_| ()),
            PutOp::StartOver { chat, turn, question, .. } => {
                let c = mine(chat)?;
                if c.continued {
                    return Err(CONTINUED.into());
                }
                if c.answering {
                    return Err(STILL.into());
                }
                if c.questions.get(*turn as usize) != Some(question) {
                    return Err(CHANGED.into());
                }
                Ok(())
            }
            PutOp::Check(op) => self.refusal(reader, op),
        }
    }

    fn open_chat(&mut self, random: &[u8], reader: Reader, conversation: Option<String>, settings: Settings, now: u64) -> Result<ChatId, String> {
        let name = name_from(random).filter(|n| !self.chats.contains_key(n)).ok_or(NO_NAME)?;
        let continued = conversation.is_some();
        let conversation = conversation.unwrap_or_else(|| name.clone());
        // Kept in the Settings page's own words, as they are shown under each answer and told to
        // the agent; the page's ids, or words already described, are chosen among the same.
        let settings = shared::reader_wording::chosen(&settings).describe();
        let chat = Chat { reader, conversation, continued, answered: false, settings, questions: Vec::new(), answering: false, awake: false, last_used: now };
        self.chats.insert(name.clone(), chat);
        Ok(name)
    }

    fn request(&mut self, now: u64, reader: Reader, op: ChatOp) -> Result<AskAnswer, String> {
        match op {
            ChatOp::Open { random, settings } => self.open_chat(&random, reader, None, settings, now).map(AskAnswer::Chat),
            ChatOp::OpenChats | ChatOp::RightNow if !reader.owner => Err(OWNER.into()),
            ChatOp::OpenChats => Ok(AskAnswer::OpenChats(self.idle(now))),
            // A chat's time was last set when its question was put, so that is how long its answer has been under way.
            ChatOp::RightNow => {
                let mut answering: Vec<AnswerInProgress> = (self.chats.values().filter(|c| c.answering))
                    .map(|c| AnswerInProgress { reader: c.reader.id, question: c.questions.last().cloned().unwrap_or_default(), seconds: now.saturating_sub(c.last_used) })
                    .collect();
                answering.sort_by(|a, b| b.seconds.cmp(&a.seconds));
                Ok(AskAnswer::RightNow(RightNow { answering, open: self.idle(now) }))
            }
        }
    }

    fn put(&mut self, now: u64, reader: Reader, op: PutOp, out: &mut Vec<Out>) -> Result<Put, String> {
        self.refusal(&reader, &op)?;
        match op {
            PutOp::Check(_) => Ok(Put::Free),
            PutOp::Ask { chat, question, kind, step } => {
                let conversation = self.mine(&chat, &reader)?.conversation.clone();
                self.one_at_a_time(&conversation, &chat, out)?;
                let c = self.mine(&chat, &reader)?;
                (c.answering, c.awake, c.last_used) = (true, true, now);
                // Go deeper counts as a question of the chat, in the words the agent is asked, as the
                // original counts it: the page numbers a fresh answer's question so, and a fresh
                // answer replays it.
                c.questions.push(if kind == AskKind::Deeper { shared::go_deeper(&question) } else { question.clone() });
                let (continues, settings) = (c.continued || c.answered, c.settings.clone());
                out.push(Out::Orders(AgentOrder::Ask { now, chat, conversation, continues, reader, settings, question, kind, step }));
                Ok(Put::Asked)
            }
            PutOp::Stop { chat } => {
                out.push(Out::Orders(AgentOrder::Stop { chat }));
                Ok(Put::Stopping)
            }
            PutOp::StartOver { chat, turn, random, .. } => {
                let c = self.mine(&chat, &reader)?;
                let (settings, earlier) = (c.settings.clone(), c.questions[..turn as usize].to_vec());
                let new = self.open_chat(&random, reader, None, settings, now)?;
                if let Some(mut old) = self.chats.remove(&chat) {
                    sleep(&chat, &mut old, out);
                }
                Ok(Put::StartedOver { chat: new, earlier })
            }
        }
    }

    fn saved(&mut self, now: u64, reader: Reader, op: LiveChatOp, out: &mut Vec<Out>) -> Result<LiveChat, String> {
        match op {
            LiveChatOp::Continue { conversation, random, settings } => {
                let mut orders = Vec::new();
                self.one_at_a_time(&conversation, "", &mut orders)?;
                let chat = self.open_chat(&random, reader, Some(conversation), settings, now)?;
                out.append(&mut orders);
                Ok(LiveChat::Opened(chat))
            }
            LiveChatOp::LetGo { conversation } => {
                if self.chats.values().any(|c| c.conversation == conversation && c.answering) {
                    return Err(BUSY.into());
                }
                self.chats.retain(|id, c| {
                    if c.conversation == conversation {
                        sleep(id, c, out);
                    }
                    c.conversation != conversation
                });
                out.push(Out::Orders(AgentOrder::Forget { conversation }));
                Ok(LiveChat::LetGo)
            }
        }
    }
}

/// Order the agent of an idle chat to sleep, once.
fn sleep(id: &str, c: &mut Chat, out: &mut Vec<Out>) {
    if c.awake && !c.answering {
        c.awake = false;
        out.push(Out::Orders(AgentOrder::Sleep { chat: id.into() }));
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let mut out = Vec::new();
    match msg {
        In::Requests(who, r) => {
            state.tidy(r.now, &mut out);
            let result = state.request(r.now, r.reader, r.op).map(Answer::Asking);
            out.push(Out::RequestsReply(who, Reply { id: r.id, result }));
        }
        In::Questions(r) => {
            state.tidy(r.now, &mut out);
            let result = state.put(r.now, r.reader, r.op, &mut out);
            out.push(Out::QuestionsReply(PutReply { id: r.id, result }));
        }
        In::SavedChats(r) => {
            state.tidy(r.now, &mut out);
            let result = state.saved(r.now, r.reader, r.op, &mut out);
            out.push(Out::SavedChatsReply(LiveChatReply { id: r.id, result }));
        }
        In::AnswerEnded(e) => {
            if let Some(c) = state.chats.get_mut(&e.chat) {
                (c.answering, c.answered, c.last_used) = (false, true, e.at);
            }
            state.tidy(e.at, &mut out);
            out.push(Out::Ended(e));
        }
    }
    (state, out)
}
