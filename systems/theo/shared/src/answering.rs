// answering: questions, chats, directing, delivery.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{AskKind, ChatId, ConversationId, Lookup, Outcome, PassageRead, Reader, ReaderId, Reused, Settings, Timing};

/// What the agent is asked when a reader asks to go deeper on a question: the original's words,
/// the question cut to 500 characters. A chat counts it as a question of its own, as the
/// original does, so the page's numbering of its questions and a fresh answer's replay agree.
pub fn go_deeper(question: &str) -> String {
    let q: String = question.trim().chars().take(500).collect();
    alloc::format!("Go deeper on my question: \"{q}\". Give it a thorough look across the library (use the research-question skill), building on what you have already read, and write the full answer.")
}

// ---------------------------------------------------------------- from outside

/// A request to open a chat, or (the owner) to see which chats are open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: ChatOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatOp {
    /// `random` becomes the chat's name.
    Open { random: Vec<u8>, settings: Settings },
    /// The owner only.
    OpenChats,
    /// The owner only: the chats an answer is being written in, and the other open chats.
    RightNow,
}

/// A request about a question in a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: AskOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskOp {
    Ask { chat: ChatId, question: String },
    /// A more thorough answer to this question, already answered in this chat.
    Deeper { chat: ChatId, question: String },
    /// Answer question number `turn` (from 0) again. `question` must match it, so that a stale
    /// page cannot refresh the wrong one. `random` names the chat that replaces this one.
    Fresh { chat: ChatId, turn: u32, question: String, random: Vec<u8> },
    Stop { chat: ChatId },
    /// The owner only: who is being answered now.
    BeingAnswered,
    /// The owner only: how many answers may be written at once, with the limit's words.
    AnswersAtOnce,
    /// The owner only.
    SetAnswersAtOnce(i64),
}

/// A browser's request for the pieces of an answer it did not receive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissedRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub chat: ChatId,
    /// The number of the last piece the browser has; 0 for none.
    pub after: u32,
}

/// What a successful reply about a chat carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskAnswer {
    /// The chat that was opened, or the new chat that replaces one for a fresh answer.
    Chat(ChatId),
    /// The question was accepted; the answer follows as chat events.
    Asked,
    Stopping,
    Pieces(Vec<ChatEvent>),
    OpenChats(Vec<OpenChat>),
    BeingAnswered(Vec<AnswerInProgress>),
    RightNow(RightNow),
}
crate::stored!(enum AskAnswer { Chat(a), Asked, Stopping, Pieces(a), OpenChats(a), BeingAnswered(a), RightNow(a) });

/// The chats as they stand at one moment: those an answer is being written in (the longest
/// under way first), and the others that are open (the most recently used first).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RightNow {
    pub answering: Vec<AnswerInProgress>,
    pub open: Vec<OpenChat>,
}
crate::stored!(struct RightNow { answering, open });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenChat {
    pub reader: ReaderId,
    pub idle_seconds: u64,
    pub questions: u32,
    pub asleep: bool,
}
crate::stored!(struct OpenChat { reader, idle_seconds, questions, asleep });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerInProgress {
    pub reader: ReaderId,
    pub question: String,
    pub seconds: u64,
}
crate::stored!(struct AnswerInProgress { reader, question, seconds });

// ---------------------------------------------------------------- to the browser

/// One numbered piece of an answer in progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatEvent {
    pub chat: ChatId,
    pub reader: ReaderId,
    /// Which answer of the chat this piece belongs to. Each new answer has the number after the
    /// last one's, so a browser can tell its pieces from those of the answer before.
    pub answer: u32,
    /// From 1, within one answer.
    pub number: u32,
    pub what: PieceKind,
}
crate::stored!(struct ChatEvent { chat, reader, answer, number, what });

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PieceKind {
    /// Some words of the answer.
    Words(String),
    /// The words so far were a progress note before a lookup; start the answer's text again.
    StartAgain,
    Lookup(Lookup),
    /// The beginning of what a lookup found, for the details view.
    Found(String),
    /// A note that is not part of the answer, such as "Restoring the conversation (1 of 3)".
    Note(String),
    /// The closing piece. Every answer has exactly one.
    Closed(Closing),
}
crate::stored!(enum PieceKind { Words(a), StartAgain, Lookup(a), Found(a), Note(a), Closed(a) });

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closing {
    pub conversation: ConversationId,
    pub outcome: Outcome,
    /// The whole answer with its sources linked.
    pub answer: String,
    pub read: Vec<PassageRead>,
    pub settings: Settings,
    pub timing: Timing,
    pub cost_micros: Option<u64>,
    pub reused: Reused,
}
crate::stored!(struct Closing { conversation, outcome, answer, read, settings, timing, cost_micros, reused });

// ---------------------------------------------------------------- questions <-> readers

/// "May this reader ask another question?", or "this reader asked one, and it cost this much".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowanceRequest {
    pub id: u64,
    pub now: u64,
    pub reader: ReaderId,
    pub op: AllowanceOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllowanceOp {
    MayAsk,
    Asked { kind: AskKind, cost_micros: Option<u64> },
    /// One answer has ended: what it was for, how it ended and where its time went. Sent for
    /// every answer, the restoring ones of a fresh answer too. It counts no question and carries
    /// no money; `Asked` does that, once for the whole.
    Ended { kind: AskKind, outcome: Outcome, timing: Timing, reused: Reused },
}

/// Yes with how many are left (none: no limit), or the sentence the reader is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowanceReply {
    pub id: u64,
    pub allowed: Result<Option<u32>, String>,
}

// ---------------------------------------------------------------- questions <-> chats

/// What questions asks of chats once a question is allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: PutOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PutOp {
    /// Put this question to the agent in this chat. `step`, for a restoring question: which one
    /// this is, and of how many.
    Ask { chat: ChatId, question: String, kind: AskKind, step: Option<(u32, u32)> },
    Stop { chat: ChatId },
    /// Close this chat and open a new one in its place, for a fresh answer to question `turn`.
    StartOver { chat: ChatId, turn: u32, question: String, random: Vec<u8> },
    /// Would this be refused? The same refusals in the same order, and nothing done. Asked
    /// first, so that a chat that is not the reader's is refused before anything else is said.
    Check(alloc::boxed::Box<PutOp>),
}
crate::stored!(enum PutOp {
    Ask { chat, question, kind, step }, Stop { chat }, StartOver { chat, turn, question, random }, Check(a),
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutReply {
    pub id: u64,
    pub result: Result<Put, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Put {
    Asked,
    Stopping,
    /// The new chat, and the questions asked before the one to answer fresh, in order.
    StartedOver { chat: ChatId, earlier: Vec<String> },
    /// It would not be refused.
    Free,
}
crate::stored!(enum Put { Asked, Stopping, StartedOver { chat, earlier }, Free });

/// The news that the answer in one chat has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerEnded {
    pub chat: ChatId,
    pub reader: ReaderId,
    pub at: u64,
    pub kind: AskKind,
    pub outcome: Outcome,
    pub cost_micros: Option<u64>,
    /// Where the answer's time went.
    pub timing: Timing,
    /// How much of it came from answers kept before.
    pub reused: Reused,
}

// ---------------------------------------------------------------- chats -> directing

/// What chats wants the agent to do, with everything needed to say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentOrder {
    Ask {
        now: u64,
        chat: ChatId,
        conversation: ConversationId,
        continues: bool,
        reader: Reader,
        settings: Settings,
        question: String,
        kind: AskKind,
        /// For a restoring question: which one this is, and of how many.
        step: Option<(u32, u32)>,
    },
    Stop { chat: ChatId },
    Sleep { chat: ChatId },
    Forget { conversation: ConversationId },
}

// ---------------------------------------------------------------- directing -> delivery

/// One piece of an answer on its way to a browser, not yet numbered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub chat: ChatId,
    pub reader: ReaderId,
    pub at: u64,
    /// The first piece of a new answer: numbering starts again at 1.
    pub first: bool,
    pub what: PieceKind,
}

// ---------------------------------------------------------------- saved <-> chats

/// What saved asks of answering about one conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveChatRequest {
    pub id: u64,
    pub now: u64,
    pub reader: Reader,
    pub op: LiveChatOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveChatOp {
    /// Open a chat on this conversation so it can be continued.
    Continue { conversation: ConversationId, random: Vec<u8>, settings: Settings },
    /// Close every chat on this conversation and have the agent forget it.
    LetGo { conversation: ConversationId },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveChatReply {
    pub id: u64,
    pub result: Result<LiveChat, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveChat {
    Opened(ChatId),
    LetGo,
}

/// What directing asks of briefing: what to tell the agent for a chat, or what a lookup the
/// agent asked for may be answered with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefingRequest {
    pub id: u64,
    pub now: u64,
    pub chat: ChatId,
    /// Whose chat it is: a reader who is not the owner is told more and given less.
    pub reader: Reader,
    pub op: BriefingOp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BriefingOp {
    /// What the agent is to be told for a chat with these answer settings.
    Brief { settings: Settings },
    /// A lookup the agent asked for, in the wording of its lookup tool (`read wcf.11.1`).
    /// `lookup` is the asking's own number.
    Lookup { lookup: u64, command: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefingReply {
    pub id: u64,
    pub chat: ChatId,
    pub answer: Briefed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Briefed {
    /// What the agent is told for the chat, beyond its standing instructions.
    Told(String),
    /// What the agent is given for its lookup; and, when the lookup was a note for the
    /// developers that was accepted, the entry to be written down.
    Found { lookup: u64, text: String, note: Option<String> },
}
