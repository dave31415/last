//! What Theo asks the outside for: hash a password, have a small model write something, put the
//! AI agent to work. Each is done on a thread of its own, and its result goes back to Theo as an
//! ordinary message, in line with every other.
//!
//! The AI models are reached through the Claude program installed on this machine, with whatever
//! sign-in it has. No key is held here.

use crate::core::{now_ms, random};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use serde_json::Value;
use shared::*;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use system::RootIn;

mod aloud;

/// The model that answers questions, the one for short pieces, and the one for study notes.
pub struct Models {
    pub agent: String,
    pub small: String,
    pub notes: String,
}

pub struct Outside {
    to_theo: Sender<RootIn>,
    models: Models,
    /// Where the agent's lookups come in, to be put to Theo.
    lookups: Arc<crate::lookups::Lookups>,
    /// A folder of the host's own: the agent runs in it, and what it needs to take a conversation
    /// up again is kept in it.
    work: PathBuf,
    /// The Claude session that holds each conversation so far.
    sessions: Arc<Mutex<HashMap<ConversationId, String>>>,
    /// The agent at work in each chat, so that it can be stopped.
    running: Arc<Mutex<HashMap<ChatId, Arc<Mutex<Child>>>>>,
}

/// The Claude program, started with nothing of this session's surroundings.
fn claude() -> Command {
    let mut c = Command::new(std::env::var("THEO_CLAUDE").unwrap_or_else(|_| "claude".into()));
    for (name, _) in std::env::vars() {
        if name.starts_with("CLAUDE") || name == "AI_AGENT" {
            c.env_remove(name);
        }
    }
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    c
}

fn uuid() -> String {
    let mut b = random(16);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

impl Outside {
    pub fn new(to_theo: Sender<RootIn>, models: Models, work: PathBuf) -> Outside {
        std::fs::create_dir_all(&work).expect("the host's own folder");
        let lookups = crate::lookups::Lookups::start(to_theo.clone());
        let sessions = std::fs::read_to_string(work.join("sessions.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Outside { to_theo, models, lookups, work, sessions: Arc::new(Mutex::new(sessions)), running: Arc::default() }
    }

    /// Hash a password, or check one against a hash. Slow on purpose, so never on Theo's thread.
    pub fn hash(&self, request: HasherRequest) {
        let to_theo = self.to_theo.clone();
        std::thread::spawn(move || {
            let result = match request.op {
                HashOp::Hash { password } => {
                    let salt = SaltString::encode_b64(&random(16)).expect("a salt");
                    HashResult::Hash(Argon2::default().hash_password(password.as_bytes(), &salt).expect("a hash").to_string())
                }
                HashOp::Verify { hash, password } => {
                    HashResult::Matches(PasswordHash::new(&hash).is_ok_and(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok()))
                }
            };
            let _ = to_theo.send(RootIn::HasherReply(HasherAnswer { id: request.id, result }));
        });
    }

    /// Have a small model write one piece. `study`: it came on the port for study aids, whose
    /// reply goes back on that port.
    pub fn write(&self, request: WritingRequest, study: bool) {
        let to_theo = self.to_theo.clone();
        let model = match request.kind {
            WritingKind::ShortVersion | WritingKind::FindPassage => self.models.small.clone(),
            WritingKind::ChapterSummary | WritingKind::Explanation | WritingKind::Introduction => self.models.notes.clone(),
        };
        let work = self.work.clone();
        std::thread::spawn(move || {
            let result = written(&model, &request.instructions, &request.passages, &work);
            let reply = WritingResult { id: request.id, result };
            let _ = to_theo.send(if study { RootIn::WriterReply(reply) } else { RootIn::SummarizerReply(reply) });
        });
    }

    pub fn agent(&self, command: AgentCommand) {
        match command {
            // Who the reader is and what they are given is in `told` and in what Theo answers to
            // each lookup; nothing here depends on the reader.
            AgentCommand::Ask { chat, conversation, continues, question, fresh, told, .. } => {
                let resume = if continues && !fresh { self.sessions.lock().unwrap().get(&conversation).cloned() } else { None };
                let session = resume.clone().unwrap_or_else(uuid);
                self.sessions.lock().unwrap().insert(conversation, session.clone());
                self.keep_sessions();
                let mut c = claude();
                let skill = crate::st::SKILL.get().is_some_and(|s| s.is_some());
                let servers = serde_json::json!({ "mcpServers": { "library": {
                    "command": std::env::current_exe().expect("this program's own path"),
                    "args": ["st-server", "--port", self.lookups.port.to_string(), "--key", self.lookups.key_for(&chat)],
                } } });
                c.current_dir(&self.work)
                    .args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
                    .args(["--model", &self.models.agent, "--system-prompt", &crate::st::instructions(&told)])
                    .args(["--tools", if skill { "Skill" } else { "" }, "--strict-mcp-config", "--mcp-config", &servers.to_string()])
                    .args(["--allowedTools", if skill { "mcp__library__st,Skill(research-question)" } else { "mcp__library__st" }, "--permission-mode", "dontAsk"]);
                // With the skill, only this folder's own settings and skills are read, as the
                // original does. (The skills that come with the Claude program itself cannot be
                // taken away; the agent has no tool to do anything with them.)
                if skill { c.args(["--setting-sources", "project"]); }
                if resume.is_some() { c.args(["--resume", &session]); } else { c.args(["--session-id", &session]); }
                self.answer(chat, c, question);
            }
            AgentCommand::Stop { chat } => {
                if let Some(child) = self.running.lock().unwrap().get(&chat) {
                    let _ = child.lock().unwrap().kill();
                }
            }
            // Nothing stays running between questions, so there is nothing to put to sleep.
            AgentCommand::Sleep { .. } => {}
            AgentCommand::Forget { conversation } => {
                self.sessions.lock().unwrap().remove(&conversation);
                self.keep_sessions();
            }
            AgentCommand::Found { chat, lookup, text } => self.lookups.found(chat, lookup, text),
            AgentCommand::NoteForDevelopers { entry } => {
                // Beside the agent's folder, not in it: the original keeps its log the same way.
                let log = self.work.with_file_name("improvements").join("log.md");
                let written = std::fs::create_dir_all(log.parent().expect("the log's folder"))
                    .and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(&log))
                    .and_then(|mut f| f.write_all(entry.as_bytes()));
                if let Err(e) = written {
                    eprintln!("theo: could not write a note for the developers to {}: {e}", log.display());
                }
            }
        }
    }

    fn keep_sessions(&self) {
        let text = serde_json::to_string(&*self.sessions.lock().unwrap()).unwrap_or_default();
        if let Err(e) = std::fs::write(self.work.join("sessions.json"), text) {
            eprintln!("theo: could not keep which session holds each conversation: {e}");
        }
    }

    /// Run the agent on one question, and report to Theo what it does as it does it.
    fn answer(&self, chat: ChatId, mut command: Command, question: String) {
        let (to_theo, running) = (self.to_theo.clone(), self.running.clone());
        std::thread::spawn(move || {
            let report = |report: AgentReport| {
                let _ = to_theo.send(RootIn::AgentEvents(AgentEvent { chat: chat.clone(), now_ms: now_ms(), report }));
            };
            let failed = |why: String| AgentReport::Finished { cost_micros: None, model_ms: None, steps: 0, reused: Reused::None, error: Some(why) };
            let mut child = match command.spawn() {
                Ok(child) => child,
                Err(e) => return report(failed(format!("The AI agent could not be started: {e}"))),
            };
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(question.as_bytes());
            }
            let (stdout, mut stderr) = (child.stdout.take().expect("the agent's output"), child.stderr.take().expect("the agent's errors"));
            let child = Arc::new(Mutex::new(child));
            running.lock().unwrap().insert(chat.clone(), child.clone());

            let (mut lookups, mut next_lookup, mut finished): (HashMap<String, u64>, u64, bool) = (HashMap::new(), 0, false);
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                match v["type"].as_str() {
                    Some("stream_event") if v["event"]["delta"]["type"] == "text_delta" => {
                        report(AgentReport::Words(v["event"]["delta"]["text"].as_str().unwrap_or("").to_string()));
                    }
                    Some("assistant") => {
                        for block in v["message"]["content"].as_array().into_iter().flatten() {
                            match block["type"].as_str() {
                                Some("text") => report(AgentReport::Said(block["text"].as_str().unwrap_or("").to_string())),
                                Some("tool_use") => {
                                    next_lookup += 1;
                                    lookups.insert(block["id"].as_str().unwrap_or("").to_string(), next_lookup);
                                    // The one other tool the agent may have is the original's skill.
                                    let command = match block["name"].as_str() {
                                        Some("Skill") => format!("skill {}", block["input"]["skill"].as_str().unwrap_or("")),
                                        _ => format!("st {}", block["input"]["command"].as_str().unwrap_or("")),
                                    };
                                    report(AgentReport::LookupBegun { lookup: next_lookup, command });
                                }
                                _ => {}
                            }
                        }
                    }
                    Some("user") => {
                        for block in v["message"]["content"].as_array().into_iter().flatten() {
                            if block["type"] != "tool_result" { continue; }
                            let Some(lookup) = lookups.get(block["tool_use_id"].as_str().unwrap_or("")) else { continue };
                            let output = match &block["content"] {
                                Value::String(s) => s.clone(),
                                Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
                                _ => String::new(),
                            };
                            report(AgentReport::LookupDone { lookup: *lookup, output });
                        }
                    }
                    Some("result") => {
                        finished = true;
                        let reused = if v["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0) > 0 { Reused::Some } else { Reused::None };
                        report(AgentReport::Finished {
                            cost_micros: v["total_cost_usd"].as_f64().map(|usd| (usd * 1_000_000.0).round() as u64),
                            model_ms: v["duration_api_ms"].as_u64(),
                            steps: v["num_turns"].as_u64().unwrap_or(0) as u32,
                            reused,
                            error: v["is_error"].as_bool().unwrap_or(false).then(|| v["result"].as_str().unwrap_or("The AI agent failed.").to_string()),
                        });
                    }
                    _ => {}
                }
            }
            running.lock().unwrap().remove(&chat);
            let status = child.lock().unwrap().wait();
            if !finished {
                // It ended without saying so: it was stopped, or it broke.
                let mut said = String::new();
                let _ = stderr.read_to_string(&mut said);
                let stopped = status.as_ref().is_ok_and(|s| s.code().is_none());
                let why = said.lines().last().unwrap_or("The AI agent ended without an answer.").to_string();
                report(if stopped { AgentReport::Finished { cost_micros: None, model_ms: None, steps: 0, reused: Reused::None, error: None } } else { failed(why) });
            }
        });
    }
}

/// One piece of writing from a small model: the instructions as its standing orders, the passages
/// as what it is given.
fn written(model: &str, instructions: &str, passages: &str, work: &PathBuf) -> Result<Written, String> {
    let mut c = claude();
    c.current_dir(work).args(["-p", "--output-format", "json", "--model", model, "--system-prompt", instructions]).args(["--tools", "", "--strict-mcp-config", "--no-session-persistence"]);
    let mut child = c.spawn().map_err(|e| format!("The model could not be started: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(passages.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| format!("The model did not finish: {e}"))?;
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| format!("The model gave no answer. {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")))?;
    // One object, or a list of events whose last is the result.
    let v = match v { Value::Array(mut all) => all.pop().unwrap_or(Value::Null), one => one };
    let text = v["result"].as_str().unwrap_or("").to_string();
    if v["is_error"].as_bool().unwrap_or(false) || text.trim().is_empty() {
        return Err(if text.trim().is_empty() { "The model wrote nothing.".into() } else { text });
    }
    Ok(Written { text, cost_micros: (v["total_cost_usd"].as_f64().unwrap_or(0.0) * 1_000_000.0).round() as u64, model: model.to_string() })
}
