//! A chat and the saved conversations as a browser meets them, set against the original's routes
//! (`routes/chat.py`, `routes/export.py`): the real program, the real library and a real state
//! file, with a stand-in for the Claude program so that no AI model is called. The stand-in answers
//! a question with one sentence, slowly when the question asks for it, and writes down how it was
//! started and what it was asked, so the test can see what the agent was told. Skipped when the
//! library's data is not on this machine (see the README, "The real library").

mod times;

use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// Stands in for the Claude program. As the agent it writes down its arguments and the question,
/// waits three seconds if the question says "slowly" (ten if "very slowly"), and says one sentence.
const STAND_IN: &str = r#"#!/bin/sh
asked=$(cat)
log="$(dirname "$0")/calls.log"
printf '%s\n%s\n---\n' "$*" "$asked" >> "$log"
case "$asked" in *"very slowly"*) sleep 10 ;; *slowly*) sleep 3 ;; esac
echo '{"type":"assistant","message":{"content":[{"type":"text","text":"Grace is unmerited favour."}]}}'
echo '{"type":"result","is_error":false,"total_cost_usd":0.02,"duration_api_ms":5,"num_turns":1,"usage":{}}'
"#;

fn data() -> Option<PathBuf> {
    let dir = std::env::var_os("THEO_DATA").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../data"));
    if dir.join("theology.db").exists() { Some(dir) } else { eprintln!("SKIPPED: no library data at {}", dir.display()); None }
}

struct Host {
    child: Child,
    port: u16,
    cookie: String,
}

impl Host {
    fn start(data: &Path, state: &Path) -> Host {
        let stand_in = state.join("claude-stand-in");
        std::fs::create_dir_all(state).unwrap();
        std::fs::write(&stand_in, STAND_IN).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&stand_in, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let child = Command::new(env!("CARGO_BIN_EXE_theo")).env("TYPESAFE_API_KEY", "").env("TYPESAFE_API_KEY_FILE", "/nonexistent/no-jev-key-in-tests")
            .args(["serve", "--data"]).arg(data).arg("--state").arg(state).args(["--listen", &format!("127.0.0.1:{port}")])
            .env("THEO_CLAUDE", &stand_in).stdout(Stdio::null()).spawn().unwrap();
        let host = Host { child, port, cookie: String::new() };
        for _ in 0..200 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() { return host; }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the host did not start");
    }
    /// One request: the status, the head and the body as it came.
    fn raw(&mut self, method: &str, path: &str, body: Option<Value>) -> (u16, String, String) {
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nCookie: {}\r\nContent-Length: {}\r\n\r\n{body}", self.cookie, body.len()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let (head, text) = reply.split_once("\r\n\r\n").unwrap();
        if let Some(set) = head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")) {
            self.cookie = set.split(';').next().unwrap().to_string();
        }
        (head[9..12].parse().unwrap(), head.to_string(), text.to_string())
    }
    fn call(&mut self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let (status, _, text) = self.raw(method, path, body);
        let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        times::check(path, &reply);
        (status, reply)
    }
    fn get(&mut self, path: &str) -> (u16, Value) { self.call("GET", path, None) }
    fn post(&mut self, path: &str, body: Value) -> (u16, Value) { self.call("POST", path, Some(body)) }
    /// A request whose answer is a stream: every event to its end.
    fn stream(&self, method: &str, path: &str, body: Value) -> Vec<Value> {
        read_stream(self.port, &self.cookie, method, path, body)
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_stream(port: u16, cookie: &str, method: &str, path: &str, body: Value) -> Vec<Value> {
    let body = body.to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nCookie: {cookie}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut from = std::io::BufReader::new(stream);
    let (mut head, mut line, mut lines) = (String::new(), String::new(), Vec::new());
    while from.read_line(&mut line).unwrap() > 2 {
        head.push_str(&line);
        line.clear();
    }
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("application/x-ndjson"), "{head}");
    loop {
        line.clear();
        from.read_line(&mut line).unwrap();
        let length = usize::from_str_radix(line.trim(), 16).unwrap();
        let mut chunk = vec![0; length + 2];
        from.read_exact(&mut chunk).unwrap();
        if length == 0 {
            break;
        }
        lines.extend_from_slice(&chunk[..length]);
    }
    String::from_utf8(lines).unwrap().lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// An answer asked in the background: its events, once it has ended.
/// It returns once the stand-in has written the question down: the agent has been started.
fn in_the_background(host: &Host, path: String, body: Value, log: &Path) -> std::thread::JoinHandle<Vec<Value>> {
    let (port, cookie, question) = (host.port, host.cookie.clone(), body["text"].as_str().unwrap().to_string());
    let handle = std::thread::spawn(move || read_stream(port, &cookie, "POST", &path, body));
    for _ in 0..200 {
        if std::fs::read_to_string(log).unwrap_or_default().contains(&question) { break; }
        std::thread::sleep(Duration::from_millis(100));
    }
    handle
}

fn keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    k.sort();
    k
}

const NO_CHAT: &str = "No such chat session (it may have expired). Start a new chat.";
const STILL: &str = "Still answering the last question";

#[test]
fn a_chat_answers_refuses_and_is_kept_as_the_originals_routes_do() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-host-chats-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let mut host = Host::start(&data, &state);
    let calls = || std::fs::read_to_string(state.join("calls.log")).unwrap_or_default();
    for (method, path) in [("POST", "/api/sessions/x/messages"), ("GET", "/api/sessions/x/events"), ("POST", "/api/sessions/x/interrupt"), ("GET", "/api/conversations/search?q=a"), ("GET", "/api/export/x")] {
        assert_eq!(host.call(method, path, Some(json!({}))).0, 401, "{path}");
    }
    assert_eq!(host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" })).0, 200);

    // ---- a question, and what its answer ends with
    let chat = host.post("/api/sessions", json!({ "prefs": { "audience": "student", "tradition": "", "lens": "reformed", "bible": "kjv", "shelves": ["fathers"] } })).1["id"].as_str().unwrap().to_string();
    let events = host.stream("POST", &format!("/api/sessions/{chat}/messages"), json!({ "text": "What is grace?" }));
    let done = events.last().unwrap().clone();
    // The original's closing event has exactly these.
    assert_eq!(keys(&done), ["answer", "cached", "conversation", "cost_usd", "error", "read", "saved", "settings", "timing", "type"]);
    assert_eq!(keys(&done["timing"]), ["model", "start", "tool_calls", "tools", "total", "turns"]);
    // The settings under the answer, in the Settings page's own words, as the original's `describe`.
    let described = json!([["About you", "A student of theology, or a serious reader"], ["Church background", "Not set"], ["Answers centre on", "Reformed theology"], ["Bible", "King James Version"], ["More attention to", "the Church Fathers"]]);
    assert_eq!((&done["settings"], &done["cached"], &done["error"]), (&described, &json!("none"), &Value::Null));
    // ...and the agent was told who the reader is in the original's words.
    assert!(calls().contains("The reader studies theology.") && calls().contains("the Church Fathers. When they bear on the question"), "{}", calls());
    let conversation = done["conversation"].as_str().unwrap().to_string();

    // ---- refusals, in the original's order: a chat that is not there comes first
    assert_eq!(host.post("/api/sessions/nosuchchat/messages", json!({ "text": "  " })), (404, json!({ "detail": NO_CHAT })));
    assert_eq!(host.post(&format!("/api/sessions/{chat}/messages"), json!({ "text": "  " })), (400, json!({ "detail": "Empty message" })));
    assert_eq!(host.post("/api/sessions/nosuchchat/deeper", json!({ "question": "Why?" })), (404, json!({ "detail": NO_CHAT })));
    assert_eq!(host.post("/api/sessions/nosuchchat/refresh", json!({ "turn": 0, "question": "Why?" })), (404, json!({ "detail": NO_CHAT })));
    assert_eq!(host.post("/api/sessions/nosuchchat/interrupt", json!({})), (404, json!({ "detail": NO_CHAT })));
    assert_eq!(host.get("/api/sessions/nosuchchat/events"), (404, json!({ "detail": NO_CHAT })));
    assert_eq!(host.post(&format!("/api/sessions/{chat}/refresh"), json!({ "turn": 0, "question": "Something else?" })).0, 409);
    assert_eq!(host.post(&format!("/api/sessions/{chat}/refresh"), json!({ "turn": 5, "question": "What is grace?" })), (409, json!({ "detail": "This chat has changed on the server, so that answer can't be refreshed. Ask the question again in a new chat." })));

    // ---- while an answer is written: the same chat takes nothing new; a dropped browser picks it up; Stop
    let slow = in_the_background(&host, format!("/api/sessions/{chat}/messages"), json!({ "text": "And mercy, slowly?" }), &state.join("calls.log"));
    assert_eq!(host.post(&format!("/api/sessions/{chat}/messages"), json!({ "text": "Another?" })), (409, json!({ "detail": STILL })));
    assert_eq!(host.post(&format!("/api/sessions/{chat}/deeper"), json!({ "question": "What is grace?" })), (409, json!({ "detail": STILL })));
    assert_eq!(host.post(&format!("/api/sessions/{chat}/refresh"), json!({ "turn": 0, "question": "What is grace?" })), (409, json!({ "detail": STILL })));
    // Another chat on the same conversation is refused while this one answers.
    let other = host.post("/api/sessions", json!({ "resume": conversation })).0;
    assert_eq!(other, 409);
    assert_eq!(host.post(&format!("/api/sessions/{chat}/interrupt"), json!({})), (200, json!({ "ok": true })));
    let stopped = slow.join().unwrap();
    let last = stopped.last().unwrap();
    assert_eq!((&last["type"], &last["error"]), (&json!("done"), &Value::Null), "a stopped answer is not an error: {stopped:?}");
    // The events again, from the start and from the middle (`after` past the end: nothing more).
    let again = host.stream("GET", &format!("/api/sessions/{chat}/events?after=0"), json!(null));
    assert_eq!(again, stopped);
    let tail = host.stream("GET", &format!("/api/sessions/{chat}/events?after={}", stopped.len() - 1), json!(null));
    assert_eq!(tail, [last.clone()]);
    assert_eq!(host.stream("GET", &format!("/api/sessions/{chat}/events?after=999"), json!(null)), Vec::<Value>::new());

    // ---- go deeper: the agent is asked in the original's words, and it counts as a question
    let deeper = host.stream("POST", &format!("/api/sessions/{chat}/deeper"), json!({ "question": "What is grace?" }));
    assert_eq!(deeper.last().unwrap()["type"], "done");
    assert!(calls().contains("Go deeper on my question: \"What is grace?\". Give it a thorough look across the library (use the research-question skill), building on what you have already read, and write the full answer."));
    let events = host.stream("POST", &format!("/api/sessions/{chat}/messages"), json!({ "text": "And peace?" }));
    assert_eq!(events.last().unwrap()["type"], "done");

    // ---- a fresh answer: the page numbers go deeper as a question, so "And peace?" is number 3
    let fresh = host.stream("POST", &format!("/api/sessions/{chat}/refresh"), json!({ "turn": 3, "question": "And peace?" }));
    assert_eq!(fresh[0]["type"], "session");
    let new_chat = fresh[0]["id"].as_str().unwrap().to_string();
    let steps: Vec<(&str, &str)> = fresh.iter().filter(|e| e["type"] == "activity").map(|e| (e["label"].as_str().unwrap(), e["detail"].as_str().unwrap())).collect();
    let deeper_words = "Go deeper on my question: \"What is grace?\". Give it a thorough look across the library (use the research-question skill), building on what you have already read, and write the full answer.";
    assert_eq!(steps, [("Restoring the conversation (1 of 3)", "What is grace?"), ("Restoring the conversation (2 of 3)", "And mercy, slowly?"), ("Restoring the conversation (3 of 3)", deeper_words)]);
    assert!(fresh.iter().all(|e| e["type"] != "activity" || e["tool"] == ""));
    assert_eq!((fresh.last().unwrap()["type"].as_str(), fresh.iter().filter(|e| e["type"] == "done").count()), (Some("done"), 1));
    // The old chat is gone; the new one has the same settings.
    assert_eq!(host.post(&format!("/api/sessions/{chat}/messages"), json!({ "text": "Still there?" })).0, 404);
    assert_eq!(fresh.last().unwrap()["settings"], described);

    // ---- the saved conversations: the most recently answered first, each with the name to continue it by
    let (_, list) = host.get("/api/conversations");
    let list = list.as_array().unwrap().clone();
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|c| keys(c) == ["date", "name", "session", "title"] && c["session"] == c["name"]));
    let refreshed = list[0]["name"].as_str().unwrap().to_string();
    assert_eq!(list[1]["name"], json!(conversation));
    let (status, saved) = host.get(&format!("/api/conversations/{conversation}"));
    assert_eq!((status, keys(&saved)), (200, vec!["markdown".to_string(), "name".into(), "session".into(), "turns".into()]));
    let turns = saved["turns"].as_array().unwrap();
    assert_eq!(turns.iter().map(|t| t["question"].as_str().unwrap()).collect::<Vec<_>>(), ["What is grace?", "And mercy, slowly?", "And peace?"]);
    // Each question as the original's `saved.turns` gives it.
    assert!(turns.iter().all(|t| keys(t) == ["answer", "cached", "cost", "error", "extended", "question", "read", "settings", "steps", "terse", "timing"]));
    assert_eq!((&turns[0]["answer"], &turns[0]["extended"], &turns[0]["cached"], &turns[0]["settings"], &turns[0]["error"]), (&json!("Grace is unmerited favour."), &Value::Null, &json!("none"), &described, &Value::Null));
    // The stopped one wrote nothing: it says so, in the original's words. Go deeper is folded into
    // the question before it, as the original's `saved.turns` folds it.
    assert_eq!((&turns[1]["answer"], &turns[1]["error"], &turns[1]["extended"]), (&json!(""), &json!("The answer was stopped."), &json!("Grace is unmerited favour.")));
    assert_eq!(host.get("/api/conversations/nosuch"), (404, json!({ "detail": "No such conversation" })));

    // ---- continuing a saved conversation: the agent takes it up where it was
    let before = calls().matches("--resume").count();
    let resumed = host.post("/api/sessions", json!({ "resume": refreshed })).1["id"].as_str().unwrap().to_string();
    assert_ne!(resumed, new_chat);
    let events = host.stream("POST", &format!("/api/sessions/{resumed}/messages"), json!({ "text": "One more?" }));
    assert_eq!((events.last().unwrap()["conversation"].as_str(), calls().matches("--resume").count()), (Some(refreshed.as_str()), before + 1));
    // A continued conversation's answers can't be refreshed yet, as the original says.
    assert_eq!(host.post(&format!("/api/sessions/{resumed}/refresh"), json!({ "turn": 0, "question": "One more?" })), (409, json!({ "detail": "Answers in a continued conversation can't be refreshed yet." })));
    assert_eq!(host.post("/api/sessions", json!({ "resume": "nosuch" })), (404, json!({ "detail": "That conversation can't be continued (its transcript is missing)." })));

    // ---- searching them: the words to mark are those that matched
    let (_, found) = host.get("/api/conversations/search?q=GRAC");
    let hit = &found.as_array().unwrap()[0];
    assert_eq!(keys(hit), ["date", "marks", "name", "question", "snippet", "title", "turn"]);
    assert_eq!(hit["marks"], json!(["grace"]), "{hit}");
    assert!(hit["snippet"].as_str().unwrap().contains("\u{2}Grace\u{3}"));
    assert_eq!(host.get("/api/conversations/search?q=").1, json!([]));

    // ---- export: a file to save, under the original's name; the print page's document; refusals
    let (status, head, text) = host.raw("GET", &format!("/api/export/{conversation}?format=md&question=What+is+grace%3F"), None);
    assert_eq!(status, 200);
    assert!(head.contains("Content-Type: text/markdown; charset=utf-8"), "{head}");
    let today = theo_day();
    assert!(head.contains(&format!("Content-Disposition: attachment; filename=\"Theo - What is grace - {today}.md\"; filename*=UTF-8''Theo%20-%20What%20is%20grace%20-%20{today}.md")), "{head}");
    assert!(text.starts_with("# What is grace?\n\n*From Theo ") && text.contains("Answers centre on: Reformed theology. Bible: King James Version.*"), "{text}");
    let (status, print) = host.get(&format!("/api/export/{conversation}?format=print&whole=true&extended=true&question=What+is+grace%3F"));
    assert_eq!((status, keys(&print)), (200, vec!["filename".to_string(), "markdown".into()]));
    assert_eq!(print["filename"], json!(format!("Theo - What is grace - {today}")));
    assert_eq!(host.get(&format!("/api/export/{conversation}?question=Never+asked")), (404, json!({ "detail": "This answer can't be found in the conversation." })));
    assert_eq!(host.get("/api/export/nosuch"), (404, json!({ "detail": "No such conversation." })));
    // With the site's address set by the owner, the byline names it, as the original's.
    assert_eq!(host.call("PUT", "/api/admin/settings", Some(json!({ "site_url": "https://theo.example/" }))).0, 200);
    let (_, _, text) = host.raw("GET", &format!("/api/export/{conversation}?format=md&question=What+is+grace%3F"), None);
    assert!(text.starts_with("# What is grace?\n\n*From Theo (theo.example), "), "{text}");

    // ---- the limits come after a chat that is not there, as in the original. Five answers at once
    // is the original's default; the owner's setting is tested below.
    let busy: Vec<_> = (0..5).map(|_| {
        let chat = host.post("/api/sessions", json!({})).1["id"].as_str().unwrap().to_string();
        let (port, cookie) = (host.port, host.cookie.clone());
        std::thread::spawn(move || read_stream(port, &cookie, "POST", &format!("/api/sessions/{chat}/messages"), json!({ "text": "Once more, very slowly?" })))
    }).collect();
    // Until the five agents have been started (each writes down its question first).
    for _ in 0..200 {
        if calls().matches("Once more, very slowly?").count() == 5 { break; }
        std::thread::sleep(Duration::from_millis(100));
    }
    let sixth = host.post("/api/sessions", json!({})).1["id"].as_str().unwrap().to_string();
    assert_eq!(host.post(&format!("/api/sessions/{sixth}/messages"), json!({ "text": "Why?" })), (503, json!({ "detail": "Theo is busy answering other questions. Please try again in a minute." })));
    assert_eq!(host.post(&format!("/api/sessions/{sixth}/messages"), json!({ "text": " " })), (400, json!({ "detail": "Empty message" })));
    assert_eq!(host.post("/api/sessions/nosuchchat/messages", json!({ "text": "Why?" })).0, 404);
    for answer in busy {
        assert_eq!(answer.join().unwrap().last().unwrap()["type"], "done");
    }

    // ---- the owner's "Answers at once" is the limit enforced: set to one, a second answer while
    // one is being written is refused; set back to two, it is taken.
    let (status, set) = host.call("PUT", "/api/admin/settings", Some(json!({ "limits": { "max_active": 1 } })));
    assert_eq!((status, set["limits"].as_array().unwrap().iter().find(|l| l["key"] == "max_active").unwrap()["value"].clone()), (200, json!(1)), "{set}");
    let first = host.post("/api/sessions", json!({})).1["id"].as_str().unwrap().to_string();
    let (port, cookie) = (host.port, host.cookie.clone());
    let slow = std::thread::spawn(move || read_stream(port, &cookie, "POST", &format!("/api/sessions/{first}/messages"), json!({ "text": "Alone, very slowly?" })));
    for _ in 0..200 {
        if calls().contains("Alone, very slowly?") { break; }
        std::thread::sleep(Duration::from_millis(100));
    }
    let second = host.post("/api/sessions", json!({})).1["id"].as_str().unwrap().to_string();
    assert_eq!(host.post(&format!("/api/sessions/{second}/messages"), json!({ "text": "Why?" })), (503, json!({ "detail": "Theo is busy answering other questions. Please try again in a minute." })));
    assert_eq!(host.call("PUT", "/api/admin/settings", Some(json!({ "limits": { "max_active": 2 } }))).0, 200);
    let taken = read_stream(host.port, &host.cookie, "POST", &format!("/api/sessions/{second}/messages"), json!({ "text": "Why?" }));
    assert_eq!(taken.last().unwrap()["type"], "done", "{taken:?}");
    assert_eq!(slow.join().unwrap().last().unwrap()["type"], "done");

    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}

/// Today's date as the export names it (UTC, as the host stamps its messages).
fn theo_day() -> String {
    let out = Command::new("date").args(["-u", "+%Y-%m-%d"]).output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}
