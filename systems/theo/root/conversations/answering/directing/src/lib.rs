#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub mod text;
pub use ports::{In, Out};

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{AgentCommand, AgentOrder, AgentReport, AnswerEnded, AskKind, Briefed, BriefingOp, BriefingRequest, ChatId, Closing, ConversationId, FinishedAnswer, Library, Lookup, Outcome, PassageRead, Piece, PieceKind, Reader, Reused, Settings, Timing};

/// What the agent is told when a reader asks to go deeper on a question.
fn deeper(question: &str) -> String {
    let q: String = question.trim().chars().take(500).collect();
    format!("Go deeper on my question: \"{q}\". Give it a thorough look across the library (use the research-question skill), building on what you have already read, and write the full answer.")
}

/// One answer while the agent is writing it.
struct Draft {
    reader: Reader,
    conversation: ConversationId,
    question: String,
    kind: AskKind,
    settings: Settings,
    asked: u64,
    first_report_ms: Option<u64>,
    /// The agent's own finished words since its last lookup. Words before a lookup are a progress note.
    said: Vec<String>,
    lookups: Vec<Lookup>,
    commands: Vec<String>,
    outputs: Vec<(String, String)>,
    /// Lookups begun and not yet done: its command and when it began.
    open: BTreeMap<u64, (String, u64)>,
    spans: Vec<(u64, u64)>,
    stopped: bool,
    /// A piece of this answer has gone to the reader, so the next is not the first.
    begun: bool,
    /// The question as the agent will be asked it, and whether it continues a conversation,
    /// until briefing has said what the agent is to be told.
    to_ask: Option<(String, bool)>,
}
shared::stored!(struct Draft {
    reader, conversation, question, kind, settings, asked, first_report_ms, said, lookups, commands, outputs,
    open, spans, stopped, begun, to_ask,
});

impl Draft {
    /// A restoring question is asked again only to rebuild the chat; the reader is shown a note, not the answer.
    fn quiet(&self) -> bool {
        self.kind == AskKind::Restore
    }
    fn piece(&mut self, chat: &ChatId, at: u64, what: PieceKind) -> Out {
        let first = !core::mem::replace(&mut self.begun, true);
        Out::Pieces(Piece { chat: chat.clone(), reader: self.reader.id, at, first, what })
    }
}

/// How the agent said an answer ended.
struct Ending {
    now_ms: u64,
    cost_micros: Option<u64>,
    model_ms: Option<u64>,
    steps: u32,
    reused: Reused,
    error: Option<String>,
}

#[derive(Default)]
pub struct State {
    drafts: BTreeMap<ChatId, Draft>,
    /// Chats whose restoring question has just ended well: the next answer there carries on the
    /// same run of pieces for the reader.
    carrying_on: BTreeSet<ChatId>,
}
shared::stored!(struct State { drafts, carrying_on });

impl State {
    /// How many answers are being written.
    pub fn in_progress(&self) -> usize {
        self.drafts.len()
    }
}

/// End an answer: its closing piece, the whole answer to be kept, and the news that it ended.
fn close(state: &mut State, chat: ChatId, mut draft: Draft, end: Ending, library: &dyn Library) -> Vec<Out> {
    let words = draft.said.join("\n\n").trim().to_string();
    let outcome = match end.error {
        Some(error) => Outcome::Failed(error),
        None if draft.stopped => Outcome::Stopped,
        None if words.is_empty() => Outcome::Empty,
        None => Outcome::Finished,
    };
    let read_places = text::passages_read(&draft.commands, &draft.outputs);
    let mut lines: Vec<(String, String)> = Vec::new();
    for place in text::cited(&draft.commands).iter().chain(&read_places) {
        if !lines.iter().any(|(p, _)| p == place) {
            if let Some(line) = library.source_line(place) { lines.push((place.clone(), line)); }
        }
    }
    let answer = text::link_sources(&words, &lines);
    let read: Vec<PassageRead> = read_places.iter().filter_map(|p| lines.iter().find(|(place, _)| place == p)).map(|(place, line)| PassageRead { place: place.clone(), citation: line.clone() }).collect();
    let asked_ms = draft.asked * 1000;
    let timing = Timing {
        total_ms: end.now_ms.saturating_sub(asked_ms),
        start_ms: draft.first_report_ms.unwrap_or(end.now_ms).saturating_sub(asked_ms),
        model_ms: end.model_ms,
        lookups_ms: text::covered(&draft.spans),
        steps: end.steps,
        lookups: draft.lookups.len() as u32,
    };
    // An answer made wholly from answers kept before cost nothing, whatever the agent priced it at.
    let cost_micros = if end.reused == Reused::All { Some(0) } else { end.cost_micros };
    let at = end.now_ms / 1000;
    let closing = |outcome: Outcome| PieceKind::Closed(Closing { conversation: draft.conversation.clone(), outcome, answer: answer.clone(), read: read.clone(), settings: draft.settings.clone(), timing: timing.clone(), cost_micros, reused: end.reused });
    let (reader, kind, took) = (draft.reader.id, draft.kind, timing.clone());
    // A restoring question that ended well says nothing: the reader's answer is still to come.
    let last = match (draft.quiet(), &outcome) {
        (false, _) => Some(closing(outcome.clone())),
        (true, Outcome::Stopped) => Some(closing(Outcome::Failed("Stopped before the answer was refreshed.".to_string()))),
        (true, Outcome::Failed(why)) => Some(closing(Outcome::Failed(format!("while restoring the conversation: {why}")))),
        (true, _) => None,
    };
    let mut out = Vec::new();
    match last {
        Some(what) => out.push(draft.piece(&chat, at, what)),
        None => { state.carrying_on.insert(chat.clone()); }
    }
    out.push(Out::Finished(FinishedAnswer { reader: draft.reader.id, conversation: draft.conversation, asked_at: draft.asked, kind: draft.kind, question: draft.question, answer, lookups: draft.lookups, read, settings: draft.settings, timing, cost_micros, reused: end.reused, outcome: outcome.clone() }));
    out.push(Out::Ended(AnswerEnded { chat, reader, at, kind, outcome, cost_micros, timing: took, reused: end.reused }));
    out
}

pub fn step(mut state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let out = match msg {
        In::Orders(AgentOrder::Ask { now, chat, conversation, continues, reader, settings, question, kind, step }) => {
            let mut out = Vec::new();
            // Chats never orders a question in a chat that is answering. If it ever did, the answer
            // under way still ends exactly once, so nothing waits on it for ever.
            if let Some(old) = state.drafts.remove(&chat) {
                let end = Ending { now_ms: now * 1000, cost_micros: None, model_ms: None, steps: 0, reused: Reused::None, error: Some("Another question began before this answer ended.".to_string()) };
                out.extend(close(&mut state, chat.clone(), old, end, library));
            }
            let begun = state.carrying_on.remove(&chat);
            let mut draft = Draft { reader: reader.clone(), conversation: conversation.clone(), question: question.clone(), kind, settings: settings.clone(), asked: now, first_report_ms: None, said: vec![], lookups: vec![], commands: vec![], outputs: vec![], open: BTreeMap::new(), spans: vec![], stopped: false, begun, to_ask: None };
            if let (AskKind::Restore, Some((n, of))) = (kind, step) {
                out.push(draft.piece(&chat, now, PieceKind::Note(format!("Restoring the conversation ({n} of {of})"))));
            }
            draft.to_ask = Some((if kind == AskKind::Deeper { deeper(&question) } else { question }, continues));
            out.push(Out::Briefing(BriefingRequest { id: 0, now, chat: chat.clone(), reader, op: BriefingOp::Brief { settings } }));
            state.drafts.insert(chat, draft);
            out
        }
        In::Orders(AgentOrder::Stop { chat }) => {
            if let Some(draft) = state.drafts.get_mut(&chat) { draft.stopped = true; }
            vec![Out::AgentCommands(AgentCommand::Stop { chat })]
        }
        In::Orders(AgentOrder::Sleep { chat }) => vec![Out::AgentCommands(AgentCommand::Sleep { chat })],
        In::Orders(AgentOrder::Forget { conversation }) => vec![Out::AgentCommands(AgentCommand::Forget { conversation })],
        In::BriefingReply(reply) => match reply.answer {
            Briefed::Told(told) => match state.drafts.get_mut(&reply.chat).and_then(|draft| draft.to_ask.take().map(|asking| (asking, &*draft))) {
                Some(((question, continues), draft)) => vec![Out::AgentCommands(AgentCommand::Ask { chat: reply.chat, conversation: draft.conversation.clone(), continues, reader: draft.reader.clone(), settings: draft.settings.clone(), question, fresh: draft.kind == AskKind::Fresh, told })],
                None => vec![],
            },
            Briefed::Found { lookup, text, note } => {
                let written = note.map(|entry| Out::AgentCommands(AgentCommand::NoteForDevelopers { entry }));
                written.into_iter().chain([Out::AgentCommands(AgentCommand::Found { chat: reply.chat, lookup, text })]).collect()
            }
        },
        // A lookup the agent asks for: briefing decides what this chat's reader may be given.
        In::AgentEvents(shared::AgentEvent { chat, now_ms, report: AgentReport::Asks { lookup, command } }) => match state.drafts.get(&chat) {
            Some(draft) => vec![Out::Briefing(BriefingRequest { id: lookup, now: now_ms / 1000, chat, reader: draft.reader.clone(), op: BriefingOp::Lookup { lookup, command } })],
            None => vec![Out::AgentCommands(AgentCommand::Found { chat, lookup, text: "Error: No answer is being written in this chat, so nothing was looked up.\n".to_string() })],
        },
        In::AgentEvents(event) => {
            let (chat, now_ms, at) = (event.chat, event.now_ms, event.now_ms / 1000);
            let Some(draft) = state.drafts.get_mut(&chat) else { return (state, vec![]) };
            draft.first_report_ms.get_or_insert(now_ms);
            let quiet = draft.quiet();
            match event.report {
                AgentReport::Asks { .. } => vec![], // answered above
                AgentReport::Words(words) if quiet || words.is_empty() => vec![],
                AgentReport::Words(words) => vec![draft.piece(&chat, at, PieceKind::Words(words))],
                AgentReport::Said(said) => {
                    if !said.trim().is_empty() { draft.said.push(said.trim().to_string()); }
                    vec![]
                }
                AgentReport::LookupBegun { lookup, command } => {
                    draft.said.clear(); // words before a lookup were a progress note
                    let found = Lookup { label: text::label(&command, &|place| library.citation(place)), detail: command.clone() };
                    draft.open.insert(lookup, (command.clone(), now_ms));
                    draft.commands.push(command);
                    draft.lookups.push(found.clone());
                    if quiet { vec![] } else { vec![draft.piece(&chat, at, PieceKind::StartAgain), draft.piece(&chat, at, PieceKind::Lookup(found))] }
                }
                AgentReport::LookupDone { lookup, output } => {
                    let Some((command, began)) = draft.open.remove(&lookup) else { return (state, vec![]) };
                    draft.spans.push((began, now_ms));
                    let shown: String = output.chars().take(600).collect();
                    draft.outputs.push((command, output));
                    if quiet { vec![] } else { vec![draft.piece(&chat, at, PieceKind::Found(shown))] }
                }
                AgentReport::Finished { cost_micros, model_ms, steps, reused, error } => match state.drafts.remove(&chat) {
                    Some(draft) => close(&mut state, chat, draft, Ending { now_ms, cost_micros, model_ms, steps, reused, error }, library),
                    None => vec![],
                },
            }
        }
    };
    (state, out)
}
