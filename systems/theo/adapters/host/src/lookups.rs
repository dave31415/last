//! The agent's lookups, carried into Theo and back.
//!
//! The Claude program starts the tool server (`theo st-server`, see `st.rs`) as a process of its
//! own for each question. That process knows nothing of the library: it passes each lookup here,
//! over a connection to this machine only. Here the lookup becomes a message to Theo like any
//! other (the agent asks), a part inside decides what it may be given, and Theo's answer (found)
//! is handed back to the waiting tool server. Nothing is decided here.

use crate::core::{now_ms, random};
use serde_json::{Value, json};
use shared::{AgentEvent, AgentReport, ChatId};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use system::RootIn;

/// How long a lookup waits for Theo. Theo answers one message at a time, so a lookup waits its
/// turn behind whatever else is being done.
const PATIENCE: Duration = Duration::from_secs(90);

pub struct Lookups {
    /// Where the tool servers reach this one, on this machine.
    pub port: u16,
    /// The key each chat's tool server was started with: a lookup is taken only with a key.
    keys: Mutex<HashMap<String, ChatId>>,
    waiting: Mutex<HashMap<(ChatId, u64), Sender<String>>>,
    next: AtomicU64,
}

impl Lookups {
    pub fn start(to_theo: Sender<RootIn>) -> Arc<Lookups> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port on this machine for the agent's lookups");
        let port = listener.local_addr().expect("the port's number").port();
        let lookups = Arc::new(Lookups { port, keys: Mutex::default(), waiting: Mutex::default(), next: AtomicU64::new(1) });
        let all = lookups.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (all, to_theo) = (all.clone(), to_theo.clone());
                std::thread::spawn(move || all.serve(stream, to_theo));
            }
        });
        lookups
    }

    /// A new key for a chat's tool server. The chat's earlier key stops working.
    pub fn key_for(&self, chat: &ChatId) -> String {
        let key: String = random(16).iter().map(|b| format!("{b:02x}")).collect();
        let mut keys = self.keys.lock().unwrap();
        keys.retain(|_, c| c != chat);
        keys.insert(key.clone(), chat.clone());
        key
    }

    /// Theo's answer to a lookup, for the tool server that is waiting for it.
    pub fn found(&self, chat: ChatId, lookup: u64, text: String) {
        if let Some(waiting) = self.waiting.lock().unwrap().remove(&(chat, lookup)) {
            let _ = waiting.send(text);
        }
    }

    /// One tool server's lookups: a line in, a line out, until it hangs up.
    fn serve(&self, stream: TcpStream, to_theo: Sender<RootIn>) {
        let Ok(mut back) = stream.try_clone() else { return };
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            let asked: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
            let chat = self.keys.lock().unwrap().get(asked["key"].as_str().unwrap_or("")).cloned();
            let text = match chat {
                None => "Error: This lookup did not come from an open chat.\n".to_string(),
                Some(chat) => {
                    let lookup = self.next.fetch_add(1, Ordering::Relaxed);
                    let (tx, rx) = mpsc::channel();
                    self.waiting.lock().unwrap().insert((chat.clone(), lookup), tx);
                    let report = AgentReport::Asks { lookup, command: asked["command"].as_str().unwrap_or("").to_string() };
                    let sent = to_theo.send(RootIn::AgentEvents(AgentEvent { chat: chat.clone(), now_ms: now_ms(), report }));
                    let text = match sent {
                        Ok(()) => rx.recv_timeout(PATIENCE).unwrap_or_else(|_| "Error: The library did not answer in time. Try once more.\n".to_string()),
                        Err(_) => "Error: Theo has stopped.\n".to_string(),
                    };
                    self.waiting.lock().unwrap().remove(&(chat, lookup));
                    text
                }
            };
            if writeln!(back, "{}", json!({ "text": text })).and_then(|_| back.flush()).is_err() {
                return;
            }
        }
    }
}

/// From the tool server's side: put one lookup to the host and wait for what it found.
pub fn ask(port: u16, key: &str, command: &str) -> Result<String, String> {
    let lost = |e: std::io::Error| format!("the host could not be reached: {e}");
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(lost)?;
    writeln!(stream, "{}", json!({ "key": key, "command": command })).and_then(|_| stream.flush()).map_err(lost)?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(lost)?;
    let answer: Value = serde_json::from_str(&line).map_err(|_| "the host hung up without an answer".to_string())?;
    Ok(answer["text"].as_str().unwrap_or("").to_string())
}
