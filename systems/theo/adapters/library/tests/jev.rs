//! The agent's `topic` and `search --rerank` asking Jev, against a stand-in Jev: a small HTTP
//! server in this test that answers as the TypeSafe API does (`POST /v1/systemone`, shaped from
//! the `typesafe-sdk` the original uses). The real Jev is never asked here.
//!
//! Needs the library's data with its vectors; skipped without them. The library is opened from a
//! folder of links in the temporary folder, so the answers it remembers are written there.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use shared::Library;
use theo_library::IndexLibrary;
use theo_library::jev::{Credentials, Settings};

const KEY: &str = "stand-in-key-7";

/// What the stand-in was sent: the authorization and the body of each request.
type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// A stand-in Jev: the first request is answered 503 (to be tried again); a wrong key 401; else
/// 0.9 for a passage that has the word ("faith" for a question, "justif" for a topic), 0.2 if not.
fn stand_in() -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let log = log.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut line, mut length, mut auth) = (String::new(), 0usize, String::new());
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with("POST /v1/systemone "), "{line}");
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    if h.trim().is_empty() { break; }
                    let (name, value) = h.split_once(':').unwrap();
                    match name.to_lowercase().as_str() {
                        "content-length" => length = value.trim().parse().unwrap(),
                        "authorization" => auth = value.trim().to_string(),
                        _ => {}
                    }
                }
                let mut body = vec![0u8; length];
                reader.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                let n = {
                    let mut log = log.lock().unwrap();
                    log.push((auth.clone(), body.clone()));
                    log.len()
                };
                let (status, answer) = if n == 1 {
                    ("503 Service Unavailable", r#"{"detail":"busy"}"#.to_string())
                } else if auth != format!("Bearer {KEY}") {
                    ("401 Unauthorized", r#"{"detail":"Invalid API key"}"#.to_string())
                } else {
                    let passage = body["state"]["passage"].as_str().unwrap_or("").to_lowercase();
                    let word = if body["state"].get("topic").is_some() { "justif" } else { "faith" };
                    let p = if passage.contains(word) { 0.9 } else { 0.2 };
                    ("200 OK", format!(r#"{{"model":"jev-stand-in","answers":{{"addresses":{{"type":"noul","noul":{p}}}}},"usage":{{"input_tokens":{},"output_tokens":1}}}}"#, passage.len() / 4))
                };
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
            });
        }
    });
    (address, seen)
}

/// A folder of links to the library, so that what is remembered is written apart.
fn library_folder() -> Option<PathBuf> {
    let real = std::env::var_os("THEO_DATA").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../data"));
    let real = std::fs::canonicalize(&real).ok()?;
    if !real.join("vectors/bge-small-en-v1.5.npz").exists() || !real.join("models").exists() {
        eprintln!("SKIPPED: no library with vectors at {}", real.display());
        return None;
    }
    let dir = std::env::temp_dir().join(format!("theo-jev-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("vectors")).unwrap();
    for name in ["theology.db", "catalog.json", "topics.json", "models"] {
        std::os::unix::fs::symlink(real.join(name), dir.join(name)).unwrap();
    }
    for name in ["bge-small-en-v1.5.npz", "bge-small-en-v1.5.vecs.npy"] {
        std::os::unix::fs::symlink(real.join("vectors").join(name), dir.join("vectors").join(name)).unwrap();
    }
    Some(dir)
}

fn words(command: &[&str]) -> Vec<String> {
    command.iter().map(|w| w.to_string()).collect()
}

fn with_key(dir: &Path, address: &str, key: Option<&str>) -> IndexLibrary {
    let file = dir.join(format!("key-{}.txt", key.unwrap_or("none")));
    if let Some(key) = key {
        std::fs::write(&file, format!("{key}\n")).unwrap();
    }
    let mut library = IndexLibrary::open(dir).unwrap();
    library.ask_jev(Settings { credentials: Credentials::file(&file), base_url: address.to_string(), model: "jev-latest".into(), threads: 4 });
    library
}

#[test]
fn topic_and_rerank_ask_jev_as_the_original_does() {
    let Some(dir) = library_folder() else { return };
    let (address, seen) = stand_in();
    let count = || seen.lock().unwrap().len();
    let search = words(&["search", "justification by faith", "--rerank", "-w", "wcf,hodge,berkhof", "-k", "2"]);
    let topic = words(&["topic", "justification", "-w", "wcf,hodge,berkhof", "-k", "2"]);

    // Without a key, as before: said plainly, and nothing is sent.
    let none = with_key(&dir, &address, None);
    if none.meaning().is_none() {
        eprintln!("SKIPPED: the vectors are not of this index's build");
        return;
    }
    assert!(none.agent_lookup(&search, &[]).text.starts_with("**Note: --rerank was not applied.** The judging service (Jev) has no key here;"));
    assert!(none.agent_lookup(&topic, &[]).text.contains("and none was judged.**"));
    assert_eq!(count(), 0);

    // A wrong key: every judgment fails (after the stand-in's first 503 is tried again), and says so.
    let wrong = with_key(&dir, &address, Some("wrong-key"));
    let found = wrong.agent_lookup(&search, &[]);
    assert!(found.text.contains("of the Jev judgments failed** (Jev answered 401: Invalid API key). Those candidates keep their search order, marked *not judged*."), "{}", found.text);
    assert!(found.text.contains(" · not reranked (not judged)"));
    // (Asked with other options: a result with failures is kept half an hour, as in the original.)
    let found = wrong.agent_lookup(&words(&["topic", "justification", "-w", "wcf,hodge,berkhof", "-k", "1"]), &[]);
    assert!(found.text.contains("Jev judgments failed**; those candidates are left out.") && found.text.contains("No passage reaches the threshold."), "{}", found.text);
    assert!(wrong.judge().unwrap().tally().failed > 0);

    // The right key.
    let right = with_key(&dir, &address, Some(KEY));
    let before = count();
    let found = right.agent_lookup(&search, &[]);
    let asked = count() - before;
    assert!(asked > 0 && !found.text.contains("**Note"), "{}", found.text);
    let lines: Vec<&str> = found.text.lines().filter(|l| l.starts_with("- `")).collect();
    assert!(!lines.is_empty() && lines.iter().all(|l| l.ends_with(" · jev 0.90") || l.ends_with(" · jev 0.20")), "{}", found.text);
    // Within a work, those Jev favours first; the works by their best.
    for w in ["wcf", "hodge", "berkhof"] {
        let marks: Vec<&str> = lines.iter().filter(|l| l.starts_with(&format!("- `{w}."))).map(|l| &l[l.len() - 4..]).collect();
        assert!(marks.windows(2).all(|p| p[0] >= p[1]) && marks.len() <= 2, "{w}: {marks:?}");
    }
    assert!(found.works.iter().all(|(w, _)| ["wcf", "hodge", "berkhof"].contains(&w.as_str())));
    // Sent as the SDK sends it.
    {
        let log = seen.lock().unwrap();
        let (auth, body) = log.last().unwrap();
        assert_eq!(auth, &format!("Bearer {KEY}"));
        assert_eq!(body["model"], "jev-latest");
        assert_eq!(body["state"].as_object().unwrap().keys().collect::<Vec<_>>(), ["passage", "question"]);
        assert_eq!(body["state"]["question"], "justification by faith");
        assert_eq!(body["questions"]["addresses"]["type"], "noul");
        assert!(body["questions"]["addresses"]["instructions"].as_str().unwrap().starts_with("`question` is a question someone brought to a library"));
        assert!(body["questions"]["addresses"]["criteria"]["true"].as_str().unwrap().starts_with("The passage discusses the subject"));
    }
    // Asked again, every answer is remembered: nothing is sent, and the text is the same.
    let before = count();
    assert_eq!(right.agent_lookup(&search, &[]).text, found.text);
    assert_eq!(count(), before);
    let remembered = std::fs::read_to_string(dir.join("vectors/rerank_cache.jsonl")).unwrap();
    assert!(remembered.lines().count() >= asked && remembered.lines().all(|l| l.starts_with("{\"key\": \"") && l.contains("\"noul\": ")));
    assert!(!remembered.contains(KEY));

    // A work left out is not sent and not listed.
    let before = count();
    let found = right.agent_lookup(&words(&["search", "the decrees of God", "--rerank", "-w", "wcf,hodge", "-k", "2"]), &words(&["wcf"]));
    assert!(count() > before && !found.text.contains("`wcf.") && !found.works.iter().any(|(w, _)| w == "wcf"), "{}", found.text);
    let before = count();
    let found = right.agent_lookup(&words(&["search", "the decrees of God", "--rerank", "-w", "wcf", "-k", "2"]), &words(&["wcf"]));
    assert_eq!((count(), found.text.as_str()), (before, "No matches.\n"));

    // The topic: only passages Jev accepts, best works first, by shelf.
    let before = count();
    let found = right.agent_lookup(&topic, &[]);
    assert!(count() > before, "{}", found.text);
    assert!(found.text.starts_with("# Justification\n\n") && !found.text.contains("**Note"), "{}", found.text);
    let lines: Vec<&str> = found.text.lines().filter(|l| l.starts_with("- `")).collect();
    assert!(!lines.is_empty() && lines.iter().all(|l| l.ends_with(" · jev 0.90")), "{}", found.text);
    {
        let log = seen.lock().unwrap();
        let (_, body) = log.last().unwrap();
        let statement: Value = serde_json::from_str(body["state"]["topic"].as_str().unwrap()).unwrap();
        assert_eq!(statement["name"], "Justification");
        assert!(body["state"]["topic"].as_str().unwrap().starts_with("{\"name\": \"Justification\", \"definition\": "));
    }
    // A repeat is served from the kept result, even by a library opened afresh.
    let before = count();
    let again = with_key(&dir, &address, Some(KEY)).agent_lookup(&topic, &[]);
    assert_eq!((again.text.as_str(), count()), (found.text.as_str(), before));
    assert_eq!(again.works, found.works);
    let kept: Vec<String> = std::fs::read_dir(dir.join("cache/topics")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    assert_eq!((kept.iter().filter(|f| f.ends_with(".partial.md")).count(), kept.len()), (1, 2), "{kept:?}");
    // With a threshold no passage reaches.
    let high = right.agent_lookup(&words(&["topic", "justification", "-w", "wcf,hodge,berkhof", "--threshold", "0.95"]), &[]);
    assert!(high.text.ends_with("No passage reaches the threshold. Try `st search` with other words.\n"), "{}", high.text);
    let t = right.judge().unwrap().tally();
    assert!(t.asked > 0 && t.remembered > 0 && t.input_tokens > 0 && t.failed == 0, "{t:?}");

    let _ = std::fs::remove_dir_all(&dir);
}
