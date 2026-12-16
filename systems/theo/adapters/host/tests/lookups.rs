//! The agent's lookups, from the Claude program's tool call to the part that decides and back:
//! the real host, the real library, and a stand-in for the Claude program that starts the tool
//! server it is told to start and calls it, as the real one does. No AI model is called.
//! Skipped when the library's data is not on this machine (see the README, "The real library").

use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Stands in for the Claude program. As the agent it takes each line of the question as a
/// lookup: it calls the `st` tool of the server it was told to start, and reports the call and
/// its result as the real program does. It writes down what it was told, for the test to read.
const STAND_IN: &str = r#"#!/usr/bin/env python3
import json, os, subprocess, sys
args, question = sys.argv[1:], sys.stdin.read()
def say(o): print(json.dumps(o), flush=True)
if "stream-json" not in args:
    say({"type": "result", "is_error": False, "result": "Favour.", "total_cost_usd": 0.001})
    sys.exit()
after = lambda name: args[args.index(name) + 1]
with open(os.path.join(os.path.dirname(sys.argv[0]), "told.txt"), "w") as f:
    f.write("--tools [" + after("--tools") + "] --allowedTools [" + after("--allowedTools") + "]\n" + after("--system-prompt"))
server = json.loads(after("--mcp-config"))["mcpServers"]["library"]
tool = subprocess.Popen([server["command"], *server["args"]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
def call(n, method, params):
    tool.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n, "method": method, "params": params}) + "\n")
    tool.stdin.flush()
    return json.loads(tool.stdout.readline())["result"]
call(1, "initialize", {"protocolVersion": "2024-11-05"})
assert call(2, "tools/list", {})["tools"][0]["name"] == "st"
for n, command in enumerate(question.splitlines(), 3):
    if command.startswith("skill "):
        say({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": f"t{n}", "name": "Skill", "input": {"skill": command[6:]}}]}})
        say({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": f"t{n}", "content": "Launching skill"}]}})
        continue
    say({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": f"t{n}", "name": "mcp__library__st", "input": {"command": command}}]}})
    text = call(n, "tools/call", {"name": "st", "arguments": {"command": command}})["content"][0]["text"]
    say({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": f"t{n}", "content": text}]}})
say({"type": "assistant", "message": {"content": [{"type": "text", "text": "Looked up."}]}})
say({"type": "result", "is_error": False, "total_cost_usd": 0.02, "duration_api_ms": 5, "num_turns": 1, "usage": {}})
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
    fn start(data: &Path, state: &Path, extra: &[&str]) -> Host {
        let stand_in = state.join("claude-stand-in");
        std::fs::create_dir_all(state).unwrap();
        std::fs::write(&stand_in, STAND_IN).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&stand_in, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let child = Command::new(env!("CARGO_BIN_EXE_theo")).env("TYPESAFE_API_KEY", "").env("TYPESAFE_API_KEY_FILE", "/nonexistent/no-jev-key-in-tests")
            .args(["serve", "--data"]).arg(data).arg("--state").arg(state).args(["--listen", &format!("127.0.0.1:{port}")])
            .args(extra).env("THEO_CLAUDE", &stand_in).stdout(Stdio::null()).spawn().unwrap();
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

/// What the reader was shown of each lookup, in order: (its label, what it found).
fn shown(events: &[Value]) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut out: Vec<(String, String)> = Vec::new();
    for e in events {
        match e["type"].as_str() {
            Some("activity") => out.push((text(&e["label"]), String::new())),
            Some("result") => out.last_mut().unwrap().1 = text(&e["detail"]),
            _ => {}
        }
    }
    out
}

#[test]
fn a_lookup_goes_from_the_tool_through_theo_and_back() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-lookups-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let skill = state.join("skill.md");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(&skill, "---\nname: research-question\ndescription: A thorough look.\n---\nSearch every shelf.\n").unwrap();
    let mut host = Host::start(&data, &state, &["--skill", skill.to_str().unwrap()]);
    assert_eq!(host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" })).0, 200);
    let chat = host.post("/api/sessions", json!({ "prefs": { "audience": "student", "bible": "bsb", "shelves": ["fathers"] } })).1["id"].as_str().unwrap().to_string();

    let question = ["read wcf.11.1", "read wcf1647.11.1", "search \"alone instrument of justification\" -w wcf -k 1", "cited \"Rom 8:28\" -c standards -k 1", "skill research-question", "log-improvement --kind tool-gap --what \"a test\\nof two lines\""].join("\n");
    let events = host.ask(&chat, &question);
    let shown = shown(&events);
    let labels: Vec<&str> = shown.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(labels, ["Reading WCF 11.1", "Reading WCF 11.1", "Searching “alone instrument of justification”", "Finding where the books cite Rom 8:28", "Doing a thorough lookup across the library", "Noting something for the developers"]);
    // The owner's agent is given the owner's text, and not the second copy kept for other readers.
    assert!(shown[0].1.starts_with("# Chapter 11. Of Justification › 11.1\nCite as: WCF 11.1"), "{}", shown[0].1);
    assert_eq!(shown[1].1, "Error: No such node: wcf1647.11.1\n");
    // With the library's vectors the search is by words and meaning, as the original's, and says
    // nothing of it; without them it says plainly that it searched by words only.
    let by_words_only = !data.join("vectors").exists() || !data.join("models").exists();
    assert_eq!(shown[2].1.starts_with("**Note: this search was by words only.**"), by_words_only, "{}", shown[2].1);
    assert!(shown[2].1.contains("- `wcf.11.2` (Section, 58w) — WCF 11.2"), "{}", shown[2].1);
    assert!(shown[3].1.starts_with("# Romans 8:28: cited in "), "{}", shown[3].1);
    assert_eq!(shown[5].1, "Logged (tool-gap).\n");
    assert_eq!(events.last().unwrap()["answer"], json!("Looked up."));
    // Only the reading that worked is listed as a passage read.
    let read: Vec<&str> = events.last().unwrap()["read"].as_array().unwrap().iter().filter_map(|p| p["id"].as_str()).collect();
    assert_eq!(read, ["wcf.11.1"]);

    // The note was written down outside, on one line, as the owner's.
    let log = std::fs::read_to_string(state.join("improvements/log.md")).unwrap();
    assert!(log.starts_with("\n### 20") && log.ends_with(" · tool-gap · open\n**What happened:** a test\\nof two lines\n"), "{log:?}");

    // What the agent was told: the standing words, then what Theo added for this reader's settings;
    // and it was given the skill.
    let told = std::fs::read_to_string(state.join("told.txt")).unwrap();
    assert!(told.starts_with("--tools [Skill] --allowedTools [mcp__library__st,Skill(research-question)]\nYou are Theo"), "{}", &told[..200]);
    assert!(!told.contains("# Who you are answering"), "the owner is not told they are a member of the church");
    assert!(told.contains("\n\n# The reader\n\nThe reader studies theology."));
    assert!(told.contains("**This reader's Bible: the Berean Standard Bible (BSB).**"));
    assert!(told.ends_with("# The reader's preferences\n\n**Shelves the reader wants more of:** the Church Fathers. When they bear on the question, search them as well and draw on them where they help. This adds to the \"Which shelf leads\" table and the weight of sources; it doesn't replace them."));
    assert_eq!(std::fs::read_to_string(state.join("agent/.claude/skills/research-question/SKILL.md")).unwrap(), std::fs::read_to_string(&skill).unwrap());

    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}
