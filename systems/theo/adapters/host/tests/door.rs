//! The host as a browser meets it: the real program, the real library and a real state file, with
//! a stand-in for the Claude program so that no AI model is called. Skipped when the library's
//! data is not on this machine (see the README, "The real library").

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

#[test]
fn the_originals_addresses_carry_a_reader_from_setting_up_to_a_saved_answer_and_across_a_stop() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-host-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let mut host = Host::start(&data, &state);

    // Nothing is given to someone who has not signed in; the reason is where the pages look for it.
    assert_eq!(host.get("/api/me"), (401, json!({ "detail": "Please sign in." })));
    assert_eq!(host.get("/api/conversations").0, 401);
    assert_eq!(host.get("/api/admin/people").0, 401);
    // The front page's list of the library is for anyone.
    assert_eq!(host.get("/api/library/public").0, 200);

    // The first person makes the owner's account and is signed in. Nobody can do that twice.
    let (status, me) = host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" }));
    assert_eq!((status, &me["role"], &me["name"], &me["quota"]["kind"]), (200, &json!("owner"), &json!("David Smith"), &json!("none")));
    assert_eq!(host.post("/api/setup", json!({ "username": "eve", "name": "Eve", "password": "correct horse battery" })).0, 403);

    // The password is checked by a real hasher: the wrong one is refused, the right one signs in.
    let token = std::mem::take(&mut host.cookie);
    assert_eq!(host.post("/api/login", json!({ "username": "david", "password": "not the password" })), (401, json!({ "detail": "That username and password don't match." })));
    assert!(host.cookie.is_empty());
    assert_eq!(host.post("/api/login", json!({ "username": "david", "password": "correct horse battery" })).0, 200);
    assert!(!host.cookie.is_empty() && host.cookie != token, "a new sign-in has a new token");

    // Settings are kept with the account and come back with it.
    assert_eq!(host.call("PUT", "/api/prefs", Some(json!({ "answer": { "bible": "bsb" }, "profile": { "audience": "student" }, "other": 1 }))).0, 200);
    assert_eq!(host.get("/api/me").1["prefs"], json!({ "answer": { "bible": "bsb" }, "profile": { "audience": "student" } }));

    // A question goes in; the answer comes back as a stream that ends with the whole answer, and is saved.
    let chat = host.post("/api/sessions", json!({ "prefs": { "audience": "student" } })).1["id"].as_str().unwrap().to_string();
    let events = host.ask(&chat, "What is grace?");
    let done = events.last().unwrap();
    assert_eq!((&done["type"], &done["answer"], &done["error"], &done["cost_usd"]), (&json!("done"), &json!("Grace is unmerited favour."), &Value::Null, &json!(0.02)));
    assert_eq!(done["settings"], json!([["About you", "A student of theology, or a serious reader"], ["Church background", "Not set"], ["Answers centre on", "Reformed theology"], ["Bible", "King James Version"]]));
    let conversation = done["conversation"].as_str().unwrap().to_string();

    // A second question in the same chat: its stream holds its own answer only, not the first again.
    let events = host.ask(&chat, "And mercy?");
    assert_eq!(events.iter().filter(|e| e["type"] == "done").count(), 1);

    let (_, saved) = host.get("/api/conversations");
    assert_eq!((saved.as_array().unwrap().len(), &saved[0]["name"], &saved[0]["session"]), (1, &json!(conversation), &json!(conversation)));
    let (_, whole) = host.get(&format!("/api/conversations/{conversation}"));
    assert_eq!((whole["turns"].as_array().unwrap().len(), &whole["turns"][0]["question"]), (2, &json!("What is grace?")));
    assert!(whole["markdown"].as_str().unwrap().contains("## What is grace?"));
    assert_eq!(host.get("/api/conversations/search?q=mercy").1.as_array().unwrap().len(), 1);

    // A shorter version comes from the small model (the stand-in); a passage and the shelves from the real library.
    assert_eq!(host.post("/api/summarize", json!({ "text": "Grace is unmerited favour, freely given.", "audience": "" })).1["text"], "Favour.");
    assert!(!host.get("/api/shelves").1.as_array().unwrap().is_empty());
    assert!(!host.get("/api/library").1["shelves"].as_array().unwrap().is_empty());
    // The chat page reads both of these while an answer is written, and goes blank without them.
    let usual = host.get("/api/typical-times").1;
    assert!(usual["answer"]["long"].as_f64().unwrap() > 0.0 && usual["deeper"]["usual"].as_f64().unwrap() > 0.0);
    let (_, chapter) = host.get("/api/bible?ref=John+3:16");
    assert_eq!((&chapter["book"], &chapter["highlight"], &chapter["next"]), (&json!("John"), &json!([16]), &json!("John 4")));
    assert_eq!(host.get("/api/search?q=John+3:16").1, json!({ "kind": "reference", "query": "John 3:16", "ref": "John 3:16" }));
    assert_eq!(host.get("/api/node/no.such.place").0, 404);

    // The owner's pages: everyone with an account, and the limits, which can be changed.
    assert_eq!(host.get("/api/admin/people").1["people"].as_array().unwrap().len(), 1);
    let (_, changed) = host.call("PUT", "/api/admin/settings", Some(json!({ "limits": { "daily_questions": 12, "max_active": 4 } })));
    let value = |key: &str| changed["limits"].as_array().unwrap().iter().find(|l| l["key"] == key).unwrap()["value"].clone();
    assert_eq!((value("daily_questions"), value("max_active")), (json!(12), json!(4)));

    // An address the original does not have is answered as the original's server answers it; one
    // it has that is not built here says so.
    assert_eq!(host.get("/api/no-such-thing"), (404, json!({ "detail": "Not Found" })));
    assert_eq!(host.post("/api/no-such-thing", json!({})), (405, json!({ "detail": "Method Not Allowed" })));
    assert_eq!(host.get("/api/admin/no-such-thing"), (404, json!({ "detail": "Not Found" })));
    assert_eq!(host.call("DELETE", "/api/shelves", None), (405, json!({ "detail": "Method Not Allowed" })));
    assert_eq!(host.get("/api/crossrefs?ref=John+3:16").0, 501);

    // The program stops and starts from its file. The browser's token still stands for David, and
    // his conversation is still saved.
    let cookie = host.cookie.clone();
    drop(host);
    let mut host = Host::start(&data, &state);
    host.cookie = cookie;
    assert_eq!(host.get("/api/me").1["username"], "david");
    assert_eq!(host.get("/api/conversations").1.as_array().unwrap().len(), 1);

    // Deleting it removes it; signing out ends the session: the old token stands for no one.
    assert_eq!(host.call("DELETE", &format!("/api/conversations/{conversation}"), None).0, 200);
    assert!(host.get("/api/conversations").1.as_array().unwrap().is_empty());
    let old = host.cookie.clone();
    assert_eq!(host.post("/api/logout", json!({})).0, 200);
    host.cookie = old;
    assert_eq!(host.get("/api/me").0, 401);

    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}
