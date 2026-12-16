//! The one place where Theo runs. Messages are delivered to Theo one at a time, in the order they
//! arrive, by one thread. After each, the store keeps what changed, and only then does anything
//! Theo sent go out: a reply to the browser that asked, or work for the outside.

use crate::outside::Outside;
use shared::{Answer, PeopleAnswer};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use system::{RootIn, RootOut, System};
use theo_store::Store;

/// A reply from Theo to a request from outside.
pub enum Replied {
    People(Result<PeopleAnswer, String>),
    Other(Result<Answer, String>),
}

/// How long a browser's request waits for Theo's reply. Signing in waits for the hasher, and a
/// short version or a study aid waits for a small model. An answer to a question does not wait
/// here: it comes as pieces the browser asks for.
const PATIENCE: Duration = Duration::from_secs(120);

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Random bytes from the operating system. Theo's parts make none of their own.
pub fn random(n: usize) -> Vec<u8> {
    use std::io::Read;
    let mut bytes = vec![0u8; n];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).expect("the system's random bytes");
    bytes
}

/// The handle the web side holds: put a request to Theo and wait for its reply.
pub struct Theo {
    to_theo: Sender<RootIn>,
    waiting: Arc<Mutex<HashMap<u64, Sender<Replied>>>>,
    next_id: AtomicU64,
}

impl Theo {
    /// Start the thread that runs Theo. `open` is run on that thread: it makes the system, with
    /// what the store kept already given back, and the store. (The system stays on the one thread
    /// for its whole life; the library it reads is not made to be shared between threads.)
    pub fn start(open: impl FnOnce() -> Result<(System, Store), String> + Send + 'static, make_outside: impl FnOnce(Sender<RootIn>) -> Outside) -> Result<Arc<Theo>, String> {
        let (to_theo, from_everyone) = mpsc::channel::<RootIn>();
        let waiting: Arc<Mutex<HashMap<u64, Sender<Replied>>>> = Arc::default();
        let outside = make_outside(to_theo.clone());
        let answer_to = waiting.clone();
        let (opened, was_opened) = mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new().name("theo".into()).spawn(move || {
            let (mut sys, mut store) = match open() {
                Ok(both) => both,
                Err(why) => return drop(opened.send(Err(why))),
            };
            let _ = opened.send(Ok(()));
            for msg in from_everyone {
                let outs = sys.deliver(msg);
                sys.trace.clear();
                if let Err(e) = store.keep(&mut sys) {
                    // Memory is now ahead of the file. Stop; a start brings back the last message kept whole.
                    eprintln!("theo: {e}. Stopping.");
                    std::process::exit(1);
                }
                for out in outs {
                    route(out, &answer_to, &outside);
                }
            }
        }).expect("a thread for Theo");
        was_opened.recv().map_err(|_| "Theo's thread ended before it began.".to_string())??;
        // Request numbers never repeat across starts: some parts remember one while they wait.
        Ok(Arc::new(Theo { to_theo, waiting, next_id: AtomicU64::new(now_ms() * 1000) }))
    }

    /// Put a request to Theo and wait for the reply. `make` is given the request's number and the
    /// time in seconds.
    pub fn ask(&self, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Replied, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.waiting.lock().unwrap().insert(id, tx);
        self.to_theo.send(make(id, now_ms() / 1000)).map_err(|_| "Theo has stopped.".to_string())?;
        let got = rx.recv_timeout(PATIENCE);
        self.waiting.lock().unwrap().remove(&id);
        got.map_err(|_| "Theo did not reply in time.".to_string())
    }
    /// A request to `readers`.
    pub fn people(&self, make: impl FnOnce(u64, u64) -> RootIn) -> Result<PeopleAnswer, String> {
        match self.ask(make)? {
            Replied::People(result) => result,
            Replied::Other(_) => Err("Theo gave the wrong kind of reply.".into()),
        }
    }
    /// A request to any other box.
    pub fn other(&self, make: impl FnOnce(u64, u64) -> RootIn) -> Result<Answer, String> {
        match self.ask(make)? {
            Replied::Other(result) => result,
            Replied::People(_) => Err("Theo gave the wrong kind of reply.".into()),
        }
    }
}

fn route(out: RootOut, waiting: &Mutex<HashMap<u64, Sender<Replied>>>, outside: &Outside) {
    let reply = |id: u64, replied: Replied| {
        // Nobody waiting means the browser gave up; the reply is dropped.
        if let Some(tx) = waiting.lock().unwrap().remove(&id) {
            let _ = tx.send(replied);
        }
    };
    match out {
        RootOut::AccountRequestsReply(r) | RootOut::SessionRequestsReply(r) | RootOut::JoiningRequestsReply(r) | RootOut::PreferenceRequestsReply(r)
        | RootOut::SettingsRequestsReply(r) | RootOut::UsageRequestsReply(r) | RootOut::LogRequestsReply(r) | RootOut::CostRequestsReply(r) | RootOut::OverviewRequestsReply(r) => reply(r.id, Replied::People(r.result)),
        RootOut::ChatRequestsReply(r) | RootOut::AskRequestsReply(r) | RootOut::MissedRequestsReply(r) | RootOut::SavedRequestsReply(r) | RootOut::SearchRequestsReply(r)
        | RootOut::ExportRequestsReply(r) | RootOut::LinkRequestsReply(r) | RootOut::SummaryRequestsReply(r) | RootOut::FeedbackRequestsReply(r)
        | RootOut::ChapterSummaryRequestsReply(r) | RootOut::ExplanationRequestsReply(r) | RootOut::IntroductionRequestsReply(r) | RootOut::FinderRequestsReply(r)
        | RootOut::WorksRequestsReply(r) | RootOut::BibleRequestsReply(r) | RootOut::NamesRequestsReply(r) | RootOut::LibrarySearchRequestsReply(r) => reply(r.id, Replied::Other(r.result)),
        RootOut::Hasher(request) => outside.hash(request),
        RootOut::Summarizer(request) => outside.write(request, false),
        // A study aid: its words are sent on as they are written.
        RootOut::Writer(request) => outside.write_aloud(request),
        RootOut::AgentCommands(command) => outside.agent(command),
        // The pieces of an answer are kept inside Theo for readers who missed some; the browser
        // asks for them from there, so the host passes none on itself.
        RootOut::ChatEvents(_) => {}
    }
}
