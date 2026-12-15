#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{Answer, ConversationId, ReaderId, Reply, ShortVersion, SummaryAnswer, UsageReport, WritingKind, WritingRequest};

/// What the small model is told. The words are the original's.
pub const INSTRUCTIONS: &str = "You shorten answers from a theology study tool. You are given one answer. Rewrite it
as a single paragraph of at most about 80 words.

Rules:
- Use only what the answer says. Add no claims, sources, examples or opinions of your own.
- Keep the most important points: the definition or main claim, and where the main authors or
  confessions differ, if the answer says they do.
- Keep citations exactly as written, in square brackets, e.g. [WSC Q. 33] or [Hodge, ST 3:118].
  Don't invent or reformat any. Keep at most three.
- Keep short quotations word for word, or leave them out.
- Output only the paragraph: no heading, no preamble, no Sources list.";

/// The fixed line added for some readers, so a short version stays at their level ("" for most).
pub fn audience_line(audience: &str) -> &'static str {
    match audience {
        "child" => "Write for a child: short sentences and everyday words.",
        "young" => "Write for a young person: clear, direct, and with any technical term explained.",
        "exploring" => "Write for someone who isn't a Christian: no church jargon, nothing taken for granted.",
        _ => "",
    }
}

/// The whole instructions for a reader of this audience.
pub fn instructions_for(audience: &str) -> String {
    match audience_line(audience) {
        "" => INSTRUCTIONS.to_string(),
        line => format!("{INSTRUCTIONS}\n- {line}"),
    }
}

/// Every citation in a text: square brackets around 2 to 120 characters, none of them a bracket.
fn citations(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            let inside = chars[i + 1..].iter().take(121).take_while(|c| **c != '[' && **c != ']').count();
            let end = i + 1 + inside;
            if (2..=120).contains(&inside) && chars.get(end) == Some(&']') {
                found.push(chars[i..=end].iter().collect());
                i = end;
            }
        }
        i += 1;
    }
    found
}

/// A citation with its spacing evened out, so a line break inside one does not make it unknown.
fn evened(citation: &str) -> String {
    citation.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Citations in the short version that the original does not contain, in the order they appear.
pub fn unknown_citations(short: &str, original: &str) -> Vec<String> {
    let have: BTreeSet<String> = citations(original).iter().map(|c| evened(c)).collect();
    citations(short).into_iter().filter(|c| !have.contains(&evened(c))).collect()
}

/// A request that is with the model.
struct Waiting {
    request: u64,
    now: u64,
    reader: ReaderId,
    answer: String,
    kept_with: Option<(ConversationId, String)>,
}
shared::stored!(struct Waiting { request, now, reader, answer, kept_with });

#[derive(Default)]
pub struct State {
    last_request: u64,
    waiting: BTreeMap<u64, Waiting>,
}
shared::stored!(struct State { last_request, waiting });

impl State {
    /// How many answers are with the model now.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

pub fn step(mut state: State, msg: In) -> (State, Vec<Out>) {
    let out = match msg {
        In::Requests(req) => {
            if req.answer.trim().is_empty() {
                vec![Out::RequestsReply(Reply { id: req.id, result: Err("Nothing to summarize".to_string()) })]
            } else {
                state.last_request += 1;
                let ask = WritingRequest {
                    id: state.last_request,
                    now: req.now,
                    reader: Some(req.reader.id),
                    kind: WritingKind::ShortVersion,
                    instructions: instructions_for(&req.audience),
                    passages: req.answer.clone(),
                };
                state.waiting.insert(state.last_request, Waiting { request: req.id, now: req.now, reader: req.reader.id, answer: req.answer, kept_with: req.kept_with });
                vec![Out::Summarizer(ask)]
            }
        }
        In::SummarizerReply(done) => match (state.waiting.remove(&done.id), done.result) {
            (None, _) => vec![],
            (Some(w), Err(why)) => vec![Out::RequestsReply(Reply { id: w.request, result: Err(why) })],
            (Some(w), Ok(written)) => {
                let text = written.text.trim().to_string();
                let unknown = unknown_citations(&text, &w.answer);
                let mut out = vec![
                    Out::RequestsReply(Reply { id: w.request, result: Ok(Answer::Summary(SummaryAnswer { text: text.clone(), unknown_citations: unknown.clone() })) }),
                    Out::Usage(UsageReport { at: w.now, reader: Some(w.reader), kind: WritingKind::ShortVersion, cost_micros: written.cost_micros }),
                ];
                if let Some((conversation, question)) = w.kept_with {
                    let question = question.trim().to_string();
                    if !text.is_empty() && !question.is_empty() && !conversation.is_empty() {
                        out.push(Out::Kept(ShortVersion { reader: w.reader, conversation, question, text, unknown_citations: unknown }));
                    }
                }
                out
            }
        },
    };
    (state, out)
}
