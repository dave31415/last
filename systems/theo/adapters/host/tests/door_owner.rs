//! The owner's pages as a browser meets them: the real program, the real library and a real state
//! file, with a stand-in for the Claude program so that no AI model is called. Skipped when the
//! library's data is not on this machine (see the README, "The real library").
//!
//! The helpers are those of `door.rs`, copied so that the two files can change apart.

mod times;

use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Stands in for the Claude program: as the agent it says one sentence and finishes; as the small
/// model it writes one word.
const STAND_IN: &str = r#"#!/bin/sh
cat > /dev/null
case " $* " in
  *" stream-json "*)
    echo '{"type":"assistant","message":{"content":[{"type":"text","text":"Grace is unmerited favour."}]}}'
    echo '{"type":"result","is_error":false,"total_cost_usd":0.02,"duration_api_ms":5,"num_turns":1,"usage":{}}' ;;
  *) echo '{"type":"result","is_error":false,"result":"Favour.","total_cost_usd":0.001}' ;;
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
            std::thread::sleep(std::time::Duration::from_millis(50));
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
    /// Ask in a chat and read the stream of the answer to its end: every event, in order.
    fn ask(&mut self, chat: &str, text: &str) -> Vec<Value> {
        let body = json!({ "text": text }).to_string();
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(stream, "POST /api/sessions/{chat}/messages HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nCookie: {}\r\nContent-Length: {}\r\n\r\n{body}", self.cookie, body.len()).unwrap();
        // The stream comes in chunks: a length in hexadecimal, that many bytes, and so on; a chunk
        // of no bytes is the end. The connection need not close.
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
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const OWNER_ONLY: &str = "Only the owner can do that.";

#[test]
fn the_owners_pages_answer_the_owner_and_refuse_everyone_else() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-owner-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let mut host = Host::start(&data, &state);

    // David sets Theo up and opens sign-up. Ann signs up, which signs her in on the trial.
    assert_eq!(host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" })).0, 200);
    assert_eq!(host.call("PUT", "/api/admin/signup", Some(json!({ "question": "Who wrote Romans?", "answer": "Paul" }))).0, 200);
    let david = std::mem::take(&mut host.cookie);
    let (status, ann_is) = host.post("/api/signup", json!({ "email": "ann@example.com", "name": "Ann Jones", "password": "correct horse battery", "answer": "Paul" }));
    assert_eq!((status, &ann_is["role"], &ann_is["quota"]["kind"]), (200, &json!("friend"), &json!("trial")), "{ann_is}");
    assert!(ann_is.get("attention").is_none(), "what is waiting is the owner's to know");
    let ann = host.cookie.clone();

    // Ann is refused every one of the owner's pages, by Theo's parts, in the original's words.
    for path in ["/api/admin/attention", "/api/admin/now", "/api/admin/answers", "/api/admin/feedback", "/api/admin/public", "/api/admin/costs"] {
        assert_eq!(host.get(path), (403, json!({ "detail": OWNER_ONLY })), "{path}");
    }
    assert_eq!(host.post("/api/admin/seen", json!({ "what": "answers" })), (403, json!({ "detail": OWNER_ONLY })));
    assert_eq!(host.post("/api/admin/feedback/1", json!({ "done": true })), (403, json!({ "detail": OWNER_ONLY })));
    assert_eq!(host.call("PUT", "/api/admin/public/abc/featured", Some(json!({ "on": true }))), (403, json!({ "detail": OWNER_ONLY })));

    // Ann asks a question, leaves her chat open, and writes to the owner.
    let chat = host.post("/api/sessions", json!({ "prefs": {} })).1["id"].as_str().unwrap().to_string();
    let events = host.ask(&chat, "What is grace?");
    assert_eq!(events.last().unwrap()["type"], "done");
    assert_eq!(host.post("/api/feedback", json!({ "kind": "suggestion", "text": "More maps, please." })).0, 200);

    // Her own usage: what her question cost, with a figure for the day, asked in her own name.
    let (status, mine) = host.get("/api/costs?days=30");
    assert_eq!((status, &mine["days"], &mine["cost"], &mine["questions"]), (200, &json!(30), &json!(0.02), &json!(1)), "{mine}");
    assert_eq!(mine["kinds"], json!([{ "label": "Answers", "cost": 0.02 }]));
    let today = mine["daily"][0]["day"].as_str().unwrap().to_string();
    assert_eq!((mine["daily"].as_array().unwrap().len(), today.len(), &mine["daily"][0]["cost"]), (1, 10, &json!(0.02)), "{mine}");
    assert_eq!((&mine["quota"]["kind"], &mine["quota"]["used"]), (&json!("trial"), &json!(1)));

    // Someone gets David's password wrong.
    host.cookie.clear();
    assert_eq!(host.post("/api/login", json!({ "username": "david", "password": "not the password" })).0, 401);

    // ---- David. What is waiting: Ann's message, the failed sign-in, the sign-up.
    host.cookie = david.clone();
    let (status, waiting) = host.get("/api/admin/attention");
    assert_eq!(status, 200);
    assert_eq!(waiting, json!({ "waiting": 0, "feedback": 1, "answers": 0, "signins": 1, "signups": 1, "total": 3, "seen": { "answers": "", "signins": "", "signups": "" } }));
    // The same counts ride on /api/me, for the Admin button.
    let me = host.get("/api/me").1;
    assert_eq!((&me["attention"]["total"], &me["attention"]["feedback"], &me["waiting"]), (&json!(3), &json!(1), &json!(0)), "{me}");
    // Looked at, the sign-ups are no longer counted, and when is remembered.
    let (status, after) = host.post("/api/admin/seen", json!({ "what": "signups" }));
    assert_eq!((status, &after["signups"], &after["signins"], &after["total"]), (200, &json!(0), &json!(1), &json!(2)), "{after}");
    let seen = after["seen"]["signups"].as_str().unwrap().to_string();
    assert!(seen.starts_with(&today) && after["seen"]["signins"] == "", "{after}");
    assert_eq!(host.post("/api/admin/seen", json!({ "what": "everything" })).0, 422);

    // Who is here now: Ann's chat is open with its one question, and both were active today.
    let (status, now) = host.get("/api/admin/now");
    assert_eq!((status, &now["answering"]), (200, &json!([])), "{now}");
    assert_eq!((now["open"].as_array().unwrap().len(), &now["open"][0]["name"], &now["open"][0]["questions"]), (1, &json!("Ann Jones"), &json!(1)), "{now}");
    assert!(now["open"][0]["idle_seconds"].is_u64() && now["open"][0]["asleep"].is_boolean());
    let mut recent: Vec<&str> = now["recent"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    recent.sort();
    assert_eq!(recent, ["Ann Jones", "David Smith"]);
    assert!(now["recent"].as_array().unwrap().iter().all(|p| p["id"].is_u64() && p["username"].is_string() && p["last_seen"].is_string() && p["questions"].is_u64()));

    // How answers ended: one, and it went well.
    let (status, answers) = host.get("/api/admin/answers?days=7");
    assert_eq!((status, answers), (200, json!({ "days": 7, "counts": { "ok": 1 }, "unsaved": 0, "problems": [] })));

    // Feedback: Ann's message with her name; marked done, it no longer waits.
    let (status, feedback) = host.get("/api/admin/feedback");
    assert_eq!((status, &feedback["open"], feedback["items"].as_array().unwrap().len()), (200, &json!(1), 1), "{feedback}");
    let item = &feedback["items"][0];
    assert_eq!((&item["kind"], &item["text"], &item["name"], &item["username"], &item["done"], &item["rating"], &item["question"]), (&json!("suggestion"), &json!("More maps, please."), &json!("Ann Jones"), &json!("ann@example.com"), &json!(false), &Value::Null, &Value::Null), "{item}");
    let id = item["id"].as_u64().unwrap();
    assert_eq!(host.post(&format!("/api/admin/feedback/{id}"), json!({ "done": true })), (200, json!({ "ok": true })));
    let feedback = host.get("/api/admin/feedback").1;
    assert_eq!((&feedback["open"], &feedback["items"][0]["done"]), (&json!(0), &json!(true)));
    assert_eq!(host.get("/api/admin/attention").1["feedback"], 0);
    assert_eq!(host.post("/api/admin/feedback/99", json!({ "done": true })), (404, json!({ "detail": "No such feedback." })));

    // What Theo has cost: in all, by reader with their name and questions, by kind, and day by day.
    let (status, costs) = host.get("/api/admin/costs?days=7");
    assert_eq!((status, &costs["days"], &costs["total"]["cost"], &costs["total"]["calls"], &costs["total"]["unpriced"]), (200, &json!(7), &json!(0.02), &json!(1), &json!(0)), "{costs}");
    let user = &costs["users"][0];
    assert_eq!((&user["name"], &user["username"], &user["questions"], &user["cost"], &user["per_question"]), (&json!("Ann Jones"), &json!("ann@example.com"), &json!(1), &json!(0.02), &json!(0.02)), "{user}");
    assert_eq!((&costs["kinds"][0]["kind"], &costs["kinds"][0]["label"], &costs["kinds"][0]["cost"]), (&json!("answer"), &json!("Answers"), &json!(0.02)));
    assert_eq!(costs["daily"], json!([{ "day": today, "calls": 1, "cost": 0.02, "input": 0, "cache_write": 0, "cache_read": 0, "output": 0, "cached": 0, "unpriced": 0 }]));
    let speed = &costs["speed"][0];
    assert_eq!((&speed["kind"], &speed["label"], &speed["answers"]), (&json!("answer"), &json!("Answers"), &json!(1)), "{speed}");
    assert!(["total", "slowest", "start", "model", "tools", "other", "turns", "tool_calls"].iter().all(|k| speed[*k].is_number()), "{speed}");
    assert_eq!(costs["models"], json!([]));
    // The people page still sets each person's cost beside their questions.
    let people = host.get("/api/admin/people").1;
    assert_eq!(people["people"].as_array().unwrap().iter().map(|p| p["cost_30d"].as_f64().unwrap()).sum::<f64>(), 0.02);

    // Public links: none has been made, and one that is not there cannot be shown on the front page.
    assert_eq!(host.get("/api/admin/public"), (200, json!({ "pages": [] })));
    assert_eq!(host.call("PUT", "/api/admin/public/nosuchkey/featured", Some(json!({ "on": true }))), (404, json!({ "detail": "No such public link." })));
    assert_eq!(host.call("PUT", "/api/admin/public/nosuchkey/featured", Some(json!({}))).0, 422);

    // The sign-in log names each kind of event as the pages know it.
    let log = host.get("/api/admin/events?days=7").1;
    let mut kinds: Vec<&str> = log["events"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    kinds.sort();
    assert_eq!(kinds, ["login_failed", "signup"]);

    // Across a stop and a start: what the owner had looked at is still remembered, and so is the day's cost.
    drop(host);
    let mut host = Host::start(&data, &state);
    host.cookie = david;
    let again = host.get("/api/admin/attention").1;
    assert_eq!((&again["seen"]["signups"], &again["signups"], &again["signins"]), (&json!(seen), &json!(0), &json!(1)), "{again}");
    assert_eq!(host.get("/api/admin/costs").1["daily"][0]["cost"], 0.02);
    host.cookie = ann;
    assert_eq!(host.get("/api/costs").1["cost"], 0.02);
    assert_eq!(host.get("/api/admin/costs").0, 403);

    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}
