//! The Bible reader's study aids, the typical time of an answer and the limit on failed tries at
//! getting in, as a browser meets them: the
//! real program, the real library and a real state file, with a stand-in for the Claude program so
//! that no AI model is called. The stand-in writes a study aid a few words at a time, with a pause
//! between, so the test can see the words arrive before the piece is finished. Skipped when the
//! library's data is not on this machine (see the README, "The real library").

mod times;

use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Stands in for the Claude program. As the writer of a study aid it writes three pieces a third
/// of a second apart, then the whole; as the agent it says one sentence and finishes.
const STAND_IN: &str = r#"#!/bin/sh
cat > /dev/null
case " $* " in
  *" --no-session-persistence "*)
    for words in "Paul writes " "of life " "in the Spirit."; do
      printf '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"%s"}}}\n' "$words"
      sleep 0.3
    done
    echo '{"type":"assistant","message":{"content":[{"type":"text","text":"Paul writes of life in the Spirit."}]}}'
    echo '{"type":"result","is_error":false,"result":"Paul writes of life in the Spirit.","total_cost_usd":0.004}' ;;
  *)
    echo '{"type":"assistant","message":{"content":[{"type":"text","text":"Grace is unmerited favour."}]}}'
    echo '{"type":"result","is_error":false,"total_cost_usd":0.02,"duration_api_ms":5,"num_turns":1,"usage":{}}' ;;
esac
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
    /// One request; the status and the JSON that came back. A cookie the host sets is kept.
    fn call(&mut self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nCookie: {}\r\nContent-Length: {}\r\n\r\n{body}", self.cookie, body.len()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let (head, text) = reply.split_once("\r\n\r\n").unwrap();
        if let Some(set) = head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")) {
            self.cookie = set.split(';').next().unwrap().to_string();
        }
        let reply: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        times::check(path, &reply);
        (head[9..12].parse().unwrap(), reply)
    }
    fn get(&mut self, path: &str) -> (u16, Value) { self.call("GET", path, None) }
    fn post(&mut self, path: &str, body: Value) -> (u16, Value) { self.call("POST", path, Some(body)) }
    /// Post, and read the stream that comes back to its end: every event in order, each with how
    /// long after the request it arrived.
    fn stream(&mut self, path: &str, body: Value) -> Vec<(Duration, Value)> {
        let body = body.to_string();
        let began = Instant::now();
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(stream, "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nCookie: {}\r\nContent-Length: {}\r\n\r\n{body}", self.cookie, body.len()).unwrap();
        // The stream comes in chunks: a length in hexadecimal, that many bytes, and so on; a chunk
        // of no bytes is the end.
        let mut from = std::io::BufReader::new(stream);
        let (mut head, mut line, mut events) = (String::new(), String::new(), Vec::new());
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
            let at = began.elapsed();
            for l in String::from_utf8(chunk[..length].to_vec()).unwrap().lines().filter(|l| !l.trim().is_empty()) {
                events.push((at, serde_json::from_str(l).unwrap()));
            }
        }
        events
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The text of a stream's events put together, and its last event.
fn whole(events: &[(Duration, Value)]) -> (String, Value) {
    let text = events.iter().filter(|(_, e)| e["type"] == "text").map(|(_, e)| e["text"].as_str().unwrap()).collect();
    (text, events.last().unwrap().1.clone())
}

#[test]
fn a_study_aid_is_shown_as_it_is_written_and_then_kept() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-host-aids-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let mut host = Host::start(&data, &state);
    assert_eq!(host.post("/api/summary", json!({ "ref": "Romans 8" })).0, 401);
    assert_eq!(host.get("/api/typical-times").0, 401);
    assert_eq!(host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" })).0, 200);

    // ---- a chapter's summary
    assert_eq!(host.get("/api/summary?ref=Romans+8"), (200, json!({ "status": "none", "book": "Romans", "chapter": 8 })));
    assert_eq!(host.get("/api/summary?ref=nonsense"), (400, json!({ "detail": "Not a Bible chapter: 'nonsense'" })));
    assert_eq!(host.post("/api/summary", json!({ "ref": "Hezekiah 3" })), (400, json!({ "detail": "Not a Bible chapter: 'Hezekiah 3'" })));

    let events = host.stream("/api/summary", json!({ "ref": "Romans 8:1-4" }));
    let (text, done) = whole(&events);
    assert_eq!(text, "Paul writes of life in the Spirit.");
    // It came as it was written: more than one piece of text, the first well before the end.
    let texts: Vec<&(Duration, Value)> = events.iter().filter(|(_, e)| e["type"] == "text").collect();
    assert!(texts.len() >= 2, "the text came in {} piece(s): {events:?}", texts.len());
    let (first, last) = (texts[0].0, events.last().unwrap().0);
    assert!(last - first >= Duration::from_millis(400), "the first words came {:?} before the end", last - first);
    // The end says what it was written from, each source as the original lists it.
    assert_eq!((&done["type"], &done["error"]), (&json!("done"), &Value::Null));
    let sources = done["sources"].as_array().unwrap();
    assert!(sources.len() >= 3, "{sources:?}");
    let calvin = sources.iter().find(|s| s["name"] == "Calvin").expect("Calvin on Romans 8");
    assert_eq!((&calvin["author"], &calvin["work"]), (&json!("John Calvin"), &json!("Commentary on Romans")), "{calvin}");
    assert!(calvin["id"].as_str().unwrap().starts_with("calvin_romans.") && calvin["span"].as_str().unwrap().starts_with("Romans 8"), "{calvin}");
    assert!(sources.iter().all(|s| s.as_object().unwrap().len() == 5 && ["id", "author", "name", "work", "span"].iter().all(|k| s[*k].is_string())));

    // Now it is kept: the page is told so, and asking again gives it whole and at once.
    let (status, kept) = host.get("/api/summary?ref=Rom+8");
    assert_eq!((status, &kept["status"], &kept["text"], &kept["hidden"]), (200, &json!("saved"), &json!("Paul writes of life in the Spirit."), &json!(false)));
    assert_eq!((&kept["book"], &kept["chapter"], &kept["sources"], kept["model"].is_string(), kept["created"].as_str().unwrap().len()), (&json!("Rom"), &json!(8), &done["sources"], true, 25));
    let again = host.stream("/api/summary", json!({ "ref": "Romans 8" }));
    assert_eq!(again.iter().map(|(_, e)| e.clone()).collect::<Vec<_>>(), [json!({ "type": "text", "text": "Paul writes of life in the Spirit." }), done.clone()]);
    assert!(again.last().unwrap().0 < Duration::from_millis(250), "a kept summary is not written again");

    // A chapter no commentary is on: the stream opens and ends at once with the reason, as the original's does.
    // (Every chapter of this library has commentary, so this is shown by the part's own test, not here.)

    // ---- a quick explanation of verses
    let prefs = json!({ "audience": "student", "tradition": "", "lens": "", "bible": "kjv", "shelves": [] });
    let events = host.stream("/api/explain", json!({ "ref": "john 3:16", "question": "", "prefs": prefs }));
    let (text, done) = whole(&events);
    assert_eq!(text, "Paul writes of life in the Spirit.");
    assert!(events.iter().filter(|(_, e)| e["type"] == "text").count() >= 2, "{events:?}");
    assert_eq!(done["error"], Value::Null);
    assert!(done["sources"].as_array().unwrap().iter().any(|s| s["span"].as_str().unwrap().contains("John 3")), "{done}");
    // Asked without a question, it is kept for the next reader with the same settings (the shelves
    // aside), under the verses as they were typed, as the original keeps it.
    let shelves = json!({ "audience": "student", "tradition": "", "lens": "", "bible": "kjv", "shelves": ["fathers"] });
    let again = host.stream("/api/explain", json!({ "ref": "john 3:16", "question": "", "prefs": shelves }));
    assert_eq!((again.len(), &again[0].1["text"], again[1].1 == done), (2, &json!("Paul writes of life in the Spirit."), true));
    assert!(again.last().unwrap().0 < Duration::from_millis(250));
    let typed_otherwise = host.stream("/api/explain", json!({ "ref": "John 3:16", "question": "", "prefs": prefs }));
    assert!(typed_otherwise.last().unwrap().0 >= Duration::from_millis(400), "written again, as the original would");
    // A question about them is answered afresh, and streamed too.
    let asked = host.stream("/api/explain", json!({ "ref": "John 3:16", "question": "Who is 'the world'?", "prefs": prefs }));
    assert!(asked.iter().filter(|(_, e)| e["type"] == "text").count() >= 2 && asked.last().unwrap().0 >= Duration::from_millis(400));
    assert_eq!(host.post("/api/explain", json!({ "ref": "the prodigal son", "question": "" })), (400, json!({ "detail": "Not a Bible reference: 'the prodigal son'" })));

    // ---- a book's introduction: readers never have one written, so there is none here (one written
    // ahead of time is in the next test)
    assert_eq!(host.get("/api/intro?book=Romans"), (404, json!({ "detail": "No introduction to Romans yet." })));
    assert_eq!(host.get("/api/intro?book=Psalm"), (404, json!({ "detail": "No introduction to Psalms yet." })));
    assert_eq!(host.get("/api/intro?book=Hezekiah"), (400, json!({ "detail": "Not a book of the Bible: 'Hezekiah'" })));

    // ---- what the study aids cost is in the reader's own account, under the original's labels
    let (_, costs) = host.get("/api/costs");
    let labels: Vec<&str> = costs["kinds"].as_array().unwrap().iter().map(|k| k["label"].as_str().unwrap()).collect();
    assert!(labels.contains(&"Commentary summaries") && labels.contains(&"Quick explanations"), "{labels:?}");

    // ---- how long an answer usually takes
    let start = json!({ "answer": { "usual": 75, "long": 180, "answers": 0 }, "deeper": { "usual": 150, "long": 300, "answers": 0 } });
    assert_eq!(host.get("/api/typical-times"), (200, start));
    // Five answers are enough to go on: the times are then the real ones (here, a moment each).
    let chat = host.post("/api/sessions", json!({})).1["id"].as_str().unwrap().to_string();
    for n in 0..5 {
        let events = host.stream(&format!("/api/sessions/{chat}/messages"), json!({ "text": format!("What is grace? ({n})") }));
        assert_eq!(events.last().unwrap().1["type"], "done", "{events:?}");
    }
    let (_, times) = host.get("/api/typical-times");
    assert_eq!((&times["answer"]["answers"], &times["deeper"]), (&json!(5), &json!({ "usual": 150, "long": 300, "answers": 0 })));
    assert!(times["answer"]["usual"].as_u64().unwrap() < 30 && times["answer"]["long"].as_u64() >= times["answer"]["usual"].as_u64(), "{times}");

    // ---- a refusal carries the status the original gives it
    assert_eq!(host.post("/api/sessions/nosuchchat/messages", json!({ "text": "Hello?" })), (404, json!({ "detail": "No such chat session (it may have expired). Start a new chat." })));
    assert_eq!(host.post(&format!("/api/sessions/{chat}/messages"), json!({ "text": "  " })), (400, json!({ "detail": "Empty message" })));
}

#[test]
fn guessing_at_a_password_or_a_code_is_stopped_after_ten_failures() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-host-guard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let mut host = Host::start(&data, &state);
    assert_eq!(host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" })).0, 200);
    let owner = host.cookie.clone();
    // An invitation says what a friend may ask in a day, as the original's does.
    let (status, invitation) = host.post("/api/invitations", json!({ "note": "for Ann" }));
    assert_eq!((status, &invitation["daily_questions"], &invitation["days"]), (200, &json!(10), &json!(14)), "{invitation}");
    let path = invitation["path"].as_str().unwrap().replace("/join/", "/api/invitations/");

    // Signing in rightly, however often, is never a failure.
    for _ in 0..12 {
        assert_eq!(host.post("/api/login", json!({ "username": "david", "password": "correct horse battery" })).0, 200);
    }
    // A good code is no failure either; an unknown one is, and so is a wrong password.
    host.cookie.clear();
    assert_eq!(host.get(&path), (200, json!({ "ok": true })));
    assert_eq!(host.get("/api/invitations/AAAA-BBBB"), (404, json!({ "detail": "This invitation has expired or has already been used." })));
    for n in 0..9 {
        assert_eq!(host.post("/api/login", json!({ "username": "david", "password": format!("guess {n}") })), (401, json!({ "detail": "That username and password don't match." })));
    }
    // Ten failures: now everything that could be a guess is refused, the right password too.
    let blocked = (429, json!({ "detail": "Too many failed attempts. Try again in a few minutes." }));
    assert_eq!(host.post("/api/login", json!({ "username": "david", "password": "guess again" })), blocked);
    assert_eq!(host.post("/api/login", json!({ "username": "david", "password": "correct horse battery" })), blocked);
    assert_eq!(host.get(&path), blocked);
    assert_eq!(host.post("/api/signup", json!({ "email": "a@b.example", "name": "A", "password": "correct horse battery", "answer": "x" })), blocked);
    // Someone already signed in is not affected, and the owner's list says what happened, once.
    host.cookie = owner;
    assert_eq!(host.get("/api/me").0, 200);
    let (_, events) = host.get("/api/admin/events");
    let kinds: Vec<&str> = events["events"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds.iter().filter(|k| **k == "blocked").count(), 1, "{kinds:?}");
    assert_eq!((kinds.iter().filter(|k| **k == "login_failed").count(), kinds.iter().filter(|k| **k == "invite_failed").count()), (9, 1), "{kinds:?}");
}

#[test]
fn an_introduction_written_ahead_of_time_is_given_as_the_original_gives_it() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-host-intros-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    // Written as the original's are, from the command line with Theo stopped (`theo intros write`).
    let stand_in = state.join("claude-stand-in");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(&stand_in, STAND_IN).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&stand_in, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let written = Command::new(env!("CARGO_BIN_EXE_theo")).env("TYPESAFE_API_KEY", "").env("TYPESAFE_API_KEY_FILE", "/nonexistent/no-jev-key-in-tests").args(["intros", "write", "--data"]).arg(&data).arg("--state").arg(&state).args(["Rom", "Hezekiah"]).env("THEO_CLAUDE", &stand_in).output().unwrap();
    let said = String::from_utf8_lossy(&written.stdout);
    assert!(said.contains("Rom: written, 7 words") && said.contains("Hezekiah: failed (Not a book of the Bible: 'Hezekiah')"), "{said}");
    assert!(!written.status.success(), "one failed, so the command says so");

    let mut host = Host::start(&data, &state);
    assert_eq!(host.get("/api/intro?book=Romans").0, 401);
    assert_eq!(host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" })).0, 200);
    let (status, intro) = host.get("/api/intro?book=romans");
    assert_eq!(status, 200, "{intro}");
    // The original's fields, and no others.
    let mut keys: Vec<&String> = intro.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["book", "created", "model", "sources", "text", "title"]);
    assert_eq!((&intro["book"], &intro["title"], &intro["text"]), (&json!("Romans"), &json!("Romans"), &json!("Paul writes of life in the Spirit.")));
    assert!(intro["model"].is_string() && intro["created"].as_str().unwrap().len() == 25, "{intro}");
    let sources = intro["sources"].as_array().unwrap();
    assert!(!sources.is_empty());
    for s in sources {
        let mut keys: Vec<&String> = s.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["author", "heading", "id", "kind", "name", "work"], "{s}");
        assert!(["intro", "dictionary", "outline"].contains(&s["kind"].as_str().unwrap()), "{s}");
    }
    // Other books still have none.
    assert_eq!(host.get("/api/intro?book=Psalm"), (404, json!({ "detail": "No introduction to Psalms yet." })));
    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}
