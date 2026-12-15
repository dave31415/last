//! The host as a browser meets it: the real program, the real library and a real state file, with
//! a stand-in for the Claude program so that no AI model is called. Skipped when the library's
//! data is not on this machine (see the README, "The real library").

use serde_json::{Value, json};
use std::io::{Read, Write};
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
        let child = Command::new(env!("CARGO_BIN_EXE_theo"))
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
        (head[9..12].parse().unwrap(), serde_json::from_str(text).unwrap_or(Value::Null))
    }
    fn get(&mut self, path: &str) -> (u16, Value) { self.call("GET", path, None) }
    fn post(&mut self, path: &str, body: Value) -> (u16, Value) { self.call("POST", path, Some(body)) }
    /// The pieces of a chat's answer, once it has closed.
    fn answer(&mut self, chat: &str) -> Value {
        for _ in 0..200 {
            let (_, got) = self.get(&format!("/api/pieces?chat={chat}&after=0"));
            if let Some(closed) = got["pieces"].as_array().and_then(|p| p.iter().find(|p| p["kind"] == "closed")) { return closed.clone(); }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("no answer came");
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_reader_sets_up_signs_in_asks_and_is_still_there_after_a_stop() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-host-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let mut host = Host::start(&data, &state);

    // A new Theo has no owner, and nothing is given to someone who has not signed in.
    assert_eq!(host.get("/api/start").1, json!({ "has_owner": false, "me": null }));
    assert_eq!(host.get("/api/saved").0, 401);
    assert_eq!(host.get("/").0, 200);

    // The first person makes the owner's account and is signed in. Nobody can do that twice.
    let (status, me) = host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" }));
    assert_eq!((status, &me["owner"], &me["name"]), (200, &json!(true), &json!("David Smith")));
    assert_eq!(host.post("/api/setup", json!({ "username": "eve", "name": "Eve", "password": "correct horse battery" })).0, 403);

    // The password is checked by a real hasher: the wrong one is refused, the right one signs in.
    let token = std::mem::take(&mut host.cookie);
    assert_eq!(host.post("/api/sign-in", json!({ "username": "david", "password": "not the password" })).0, 401);
    assert!(host.cookie.is_empty());
    assert_eq!(host.post("/api/sign-in", json!({ "username": "david", "password": "correct horse battery" })).0, 200);
    assert!(!host.cookie.is_empty() && host.cookie != token, "a new sign-in has a new token");

    // A question goes in; the agent (the stand-in) answers; the answer comes back as pieces and is saved.
    let (_, opened) = host.post("/api/chat", json!({}));
    let chat = opened["chat"].as_str().unwrap().to_string();
    assert_eq!(host.post("/api/ask", json!({ "chat": chat, "question": "What is grace?" })), (200, json!({ "asked": true })));
    let closed = host.answer(&chat);
    assert_eq!((&closed["answer"], &closed["outcome"], &closed["cost_micros"]), (&json!("Grace is unmerited favour."), &json!("finished"), &json!(20_000)));
    assert_eq!(host.get("/api/saved").1["conversations"].as_array().unwrap().len(), 1);

    // A shorter version comes from the small model (the stand-in), and a chapter from the real library.
    assert_eq!(host.post("/api/shorter", json!({ "answer": "Grace is unmerited favour, freely given.", "audience": "" })).1["text"], "Favour.");
    let (_, psalm) = host.get("/api/chapter?ref=Psalm+23");
    assert_eq!((psalm["verses"].as_array().unwrap().len(), &psalm["next"]), (6, &json!("Psalm 24")));

    // The program stops and starts from its file. The browser's token still stands for David, and
    // his conversation is still saved.
    let cookie = host.cookie.clone();
    drop(host);
    let mut host = Host::start(&data, &state);
    host.cookie = cookie;
    assert_eq!(host.get("/api/start").1["me"]["username"], "david");
    assert_eq!(host.get("/api/saved").1["conversations"].as_array().unwrap().len(), 1);

    // Signing out ends it: the old token stands for no one.
    let old = host.cookie.clone();
    assert_eq!(host.post("/api/sign-out", json!({})).0, 200);
    host.cookie = old;
    assert_eq!(host.get("/api/saved").0, 401);

    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}
