//! Jev, the judging service (TypeSafe), as the original's `st/jev.py` and `st/rerank.py` ask it.
//!
//! The agent's `topic` and `search --rerank` ask Jev, for each passage found, whether it treats
//! the subject or addresses the question: one request a passage, a probability back. This is
//! finding, not deciding: what is sent is what the library has already found on the view of the
//! index the command was given, and only works whose licence lets their text go to judges
//! (`send_to: judges` in the catalog), as in the original. Which works a reader or the AI may
//! draw on is decided in Theo's parts, as before.
//!
//! The key is read as the original reads it: the `TYPESAFE_API_KEY` variable; else the file
//! `TYPESAFE_API_KEY_FILE` names; else `~/.config/jev/api_key.txt`. The file is read when Jev is
//! about to be asked, so a key put in place later is used without a restart. The key is never
//! printed, logged or written anywhere; it goes to `curl` on its input, not on its command line
//! (there is no TLS library among the adapters' crates, and the build is offline).
//!
//! The request is the SDK's (`typesafe-sdk` 0.7.6): `POST {base}/v1/systemone` with
//! `{"state", "model", "questions"}` and a bearer key; the base address and the model may be set
//! as the SDK lets them be (`TYPESAFE_BASE_URL`, `TYPESAFE_DEFAULT_MODEL`). Failed requests are
//! tried again as the SDK does: twice more, on 408, 429, 5xx, a lost connection or a timeout,
//! after half a second and then a second (or what the service asks), within 30 seconds.
//!
//! Every answer is remembered as the original remembers it, in `vectors/rerank_cache.jsonl`
//! beside the index (one `{"key", "noul"}` a line, the key the SHA-256 of the instructions, the
//! question and the passage), so asking again costs nothing. The file is the original's own
//! format: either can read the other's.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Where the key is: given directly, or else in a file, read only when Jev is asked.
#[derive(Clone)]
pub struct Credentials {
    key: String,
    pub key_file: PathBuf,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Credentials {{ key: {}, key_file: {:?} }}", if self.key.is_empty() { "none given" } else { "given" }, self.key_file)
    }
}

impl Credentials {
    /// As the original's `st.settings.load` reads them from the environment.
    pub fn from_env() -> Credentials {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let file = std::env::var("TYPESAFE_API_KEY_FILE").ok().filter(|f| !f.is_empty()).map(|f| expand_home(&f, &home)).unwrap_or_else(|| home.join(".config/jev/api_key.txt"));
        Credentials { key: std::env::var("TYPESAFE_API_KEY").unwrap_or_default().trim().to_string(), key_file: file }
    }
    /// A key file only (for tests and for comparing).
    pub fn file(key_file: &Path) -> Credentials {
        Credentials { key: String::new(), key_file: key_file.to_path_buf() }
    }
    /// The key, or why there is none (`jev.api_key`), in the original's words.
    pub fn key(&self) -> Result<String, String> {
        if !self.key.is_empty() {
            return Ok(self.key.clone());
        }
        let key = match std::fs::read_to_string(&self.key_file) {
            Ok(k) => k.trim().to_string(),
            Err(_) => return Err(format!("No TypeSafe API key: set TYPESAFE_API_KEY or put the key in {}", self.key_file.display())),
        };
        if key.is_empty() {
            return Err(format!("TypeSafe API key file is empty: {}", self.key_file.display()));
        }
        Ok(key)
    }
}

fn expand_home(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if path == "~" => home.to_path_buf(),
        None => PathBuf::from(path),
    }
}

/// How Jev is reached.
#[derive(Debug, Clone)]
pub struct Settings {
    pub credentials: Credentials,
    /// The API's root, without a closing slash.
    pub base_url: String,
    pub model: String,
    /// How many requests are open at once (the original: 16 threads).
    pub threads: usize,
}

impl Settings {
    pub fn from_env() -> Settings {
        let var = |name: &str, default: &str| std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string());
        Settings { credentials: Credentials::from_env(), base_url: var("TYPESAFE_BASE_URL", "https://api.typesafe.ai").trim_end_matches('/').to_string(), model: var("TYPESAFE_DEFAULT_MODEL", "jev-latest"), threads: 16 }
    }
}

/// One question to Jev: does this passage answer this subject, as the instructions put it?
pub struct Ask<'a> {
    /// The subject's name in the state: "question" or "topic".
    pub subject_key: &'a str,
    pub subject: &'a str,
    pub passage: &'a str,
    pub instructions: &'a str,
    /// What counts as yes, and as no.
    pub criteria: (&'a str, &'a str),
}

/// What asking cost, over the life of a judge.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tally {
    /// Requests answered by Jev (each one billed).
    pub asked: usize,
    /// Answers given from memory, without asking.
    pub remembered: usize,
    /// Requests that failed after their retries.
    pub failed: usize,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Any answer header that speaks of cost or credit, as last seen.
    pub cost_headers: Vec<(String, String)>,
}

/// Asks Jev, and remembers every answer in a file beside the index's vectors. Safe to use from
/// several threads.
pub struct Judge {
    pub settings: Settings,
    file: PathBuf,
    answers: Mutex<Option<HashMap<String, f64>>>,
    tally: Mutex<Tally>,
}

impl Judge {
    /// A judge for the library in `data`, remembering its answers in `data/vectors`.
    pub fn new(settings: Settings, data: &Path) -> Judge {
        Judge { settings, file: data.join("vectors").join("rerank_cache.jsonl"), answers: Mutex::new(None), tally: Mutex::default() }
    }

    /// The key, or why Jev cannot be asked.
    pub fn key(&self) -> Result<String, String> {
        self.settings.credentials.key()
    }

    pub fn tally(&self) -> Tally {
        self.tally.lock().map(|t| t.clone()).unwrap_or_default()
    }

    fn remembered(&self, key: &str) -> Option<f64> {
        let mut answers = self.answers.lock().ok()?;
        let answers = answers.get_or_insert_with(|| {
            let mut found = HashMap::new();
            for line in std::fs::read_to_string(&self.file).unwrap_or_default().lines() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(line)
                    && let (Some(k), Some(p)) = (v["key"].as_str(), v["noul"].as_f64())
                {
                    found.insert(k.to_string(), p);
                }
            }
            found
        });
        answers.get(key).copied()
    }

    fn remember(&self, key: &str, p: f64) {
        let Ok(mut answers) = self.answers.lock() else { return };
        answers.get_or_insert_with(HashMap::new).insert(key.to_string(), p);
        // Kept in memory even where the folder cannot be written (a read-only library).
        if let Some(dir) = self.file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&self.file) {
            let _ = writeln!(f, "{{\"key\": \"{key}\", \"noul\": {}}}", python_float(p));
        }
    }

    /// Jev's probability that the passage answers to the subject: remembered, or asked.
    pub fn ask(&self, api_key: &str, a: &Ask) -> Result<f64, String> {
        let key = sha256_hex(format!("{}\0{}\0{}", a.instructions, a.subject, a.passage).as_bytes());
        if let Some(p) = self.remembered(&key) {
            if let Ok(mut t) = self.tally.lock() { t.remembered += 1; }
            return Ok(p);
        }
        let body = format!(
            "{{\"state\":{{{}:{},\"passage\":{}}},\"model\":{},\"questions\":{{\"addresses\":{{\"type\":\"noul\",\"instructions\":{},\"criteria\":{{\"true\":{},\"false\":{}}}}}}}}}",
            js(a.subject_key), js(a.subject), js(a.passage), js(&self.settings.model), js(a.instructions), js(a.criteria.0), js(a.criteria.1));
        let answer = match self.post(api_key, &body) {
            Ok(a) => a,
            Err(e) => {
                if let Ok(mut t) = self.tally.lock() { t.failed += 1; }
                return Err(e);
            }
        };
        let v: serde_json::Value = serde_json::from_str(&answer.body).map_err(|_| "Jev's answer was not JSON".to_string())?;
        let got = &v["answers"]["addresses"];
        let p = match (got["type"].as_str(), got["noul"].as_f64()) {
            (Some("noul"), Some(p)) => p,
            _ => return Err("Jev's answer has no probability for the question".to_string()),
        };
        if let Ok(mut t) = self.tally.lock() {
            t.asked += 1;
            t.input_tokens += v["usage"]["input_tokens"].as_u64().unwrap_or(0);
            t.output_tokens += v["usage"]["output_tokens"].as_u64().unwrap_or(0);
            for (name, value) in answer.headers {
                if ["cost", "credit", "price", "billing", "balance"].iter().any(|w| name.contains(w)) {
                    match t.cost_headers.iter_mut().find(|(n, _)| *n == name) {
                        Some(h) => h.1 = value,
                        None => t.cost_headers.push((name, value)),
                    }
                }
            }
        }
        self.remember(&key, p);
        Ok(p)
    }

    /// Ask every question, so many at once; the answers in the order asked.
    pub fn ask_all(&self, api_key: &str, asks: &[Ask]) -> Vec<Result<f64, String>> {
        let out: Vec<Mutex<Option<Result<f64, String>>>> = asks.iter().map(|_| Mutex::new(None)).collect();
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..self.settings.threads.max(1).min(asks.len().max(1)) {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= asks.len() {
                        break;
                    }
                    let r = self.ask(api_key, &asks[i]);
                    if let Ok(mut slot) = out[i].lock() { *slot = Some(r); }
                });
            }
        });
        out.into_iter().map(|m| m.into_inner().ok().flatten().unwrap_or_else(|| Err("not asked".to_string()))).collect()
    }

    /// One request, tried again as the SDK does.
    fn post(&self, api_key: &str, body: &str) -> Result<Answer, String> {
        if api_key.is_empty() || !api_key.chars().all(|c| c.is_ascii_graphic()) {
            return Err("API key must contain only printable ASCII characters without whitespace.".to_string());
        }
        let began = Instant::now();
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            let (outcome, retry, wait) = match self.send(api_key, body, attempt) {
                Ok(a) if a.status < 300 => return Ok(a),
                Ok(a) => {
                    let asked = header(&a.headers, "retry-after-ms").and_then(|v| v.trim().parse::<f64>().ok()).map(|ms| ms / 1000.0)
                        .or_else(|| header(&a.headers, "retry-after").and_then(|v| v.trim().parse::<f64>().ok()));
                    let retry = a.status == 408 || a.status == 429 || (500..600).contains(&a.status);
                    (Err(format!("Jev answered {}: {}", a.status, message(&a.body))), retry, asked)
                }
                Err(e) => (Err(e), true, None),
            };
            let wait = wait.filter(|w| w.is_finite() && *w >= 0.0).unwrap_or_else(|| backoff(attempt));
            if !retry || attempt > 2 || began.elapsed().as_secs_f64() + wait >= 30.0 {
                return outcome;
            }
            std::thread::sleep(Duration::from_secs_f64(wait));
        }
    }

    fn send(&self, api_key: &str, body: &str, attempt: u32) -> Result<Answer, String> {
        let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let mut config = String::new();
        for (name, value) in [("url", format!("{}/v1/systemone", self.settings.base_url)), ("proto", "=http,https".into()), ("max-time", "10".into()), ("dump-header", "-".into())] {
            config.push_str(&format!("{name} = {}\n", quote(&value)));
        }
        let mut headers = vec![format!("Authorization: Bearer {api_key}"), "Accept: application/json".into(), "Content-Type: application/json".into(), "User-Agent: theo-st".into(), "Expect:".into()];
        if attempt > 1 {
            headers.push(format!("X-TypeSafe-Retry-Count: {}", attempt - 1));
        }
        for h in headers {
            config.push_str(&format!("header = {}\n", quote(&h)));
        }
        config.push_str(&format!("data-binary = {}\n", quote(body)));
        let mut child = Command::new("curl").args(["--silent", "--show-error", "--config", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
            .map_err(|e| format!("could not start curl to reach Jev: {e}"))?;
        // Written from a thread of its own, so that a large answer cannot block the writing.
        let mut stdin = child.stdin.take().ok_or("curl has no input")?;
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(config.as_bytes());
        });
        let mut out = Vec::new();
        if let Some(mut o) = child.stdout.take() { let _ = o.read_to_end(&mut out); }
        let mut err = String::new();
        if let Some(mut e) = child.stderr.take() { let _ = e.read_to_string(&mut err); }
        let _ = writer.join();
        let status = child.wait().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!("Connection error: {}", err.trim().trim_start_matches("curl: ")));
        }
        parse_answer(&String::from_utf8_lossy(&out))
    }
}

/// Jev's answer: its status, headers (names in lower case) and body.
struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

fn parse_answer(raw: &str) -> Result<Answer, String> {
    let mut rest = raw;
    loop {
        let (head, after) = rest.split_once("\r\n\r\n").or_else(|| rest.split_once("\n\n")).ok_or("Jev's answer was cut short")?;
        let mut lines = head.lines();
        let status: u16 = lines.next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse().ok()).ok_or("Jev's answer has no status")?;
        if (100..200).contains(&status) {
            rest = after;
            continue;
        }
        let headers = lines.filter_map(|l| l.split_once(':')).map(|(n, v)| (n.trim().to_lowercase(), v.trim().to_string())).collect();
        return Ok(Answer { status, headers, body: after.to_string() });
    }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

/// What an error answer says (`errors.extract_message`), at most 200 letters.
fn message(body: &str) -> String {
    let said = match serde_json::from_str::<serde_json::Value>(body) {
        Ok(v) => [&v["error"], &v["error"]["message"], &v["message"], &v["detail"], &v["detail"]["message"]].iter().find_map(|x| x.as_str().map(String::from))
            .or_else(|| v["detail"].as_array().map(|list| list.iter().filter_map(|e| e["msg"].as_str()).collect::<Vec<_>>().join("; "))),
        Err(_) => Some(body.trim().to_string()),
    };
    let said = said.filter(|s| !s.is_empty()).unwrap_or_else(|| "no message".to_string());
    said.chars().take(200).collect()
}

/// The SDK's wait before a retry: half a second, doubled each time, up to five, less up to a quarter.
fn backoff(attempt: u32) -> f64 {
    let base = (0.5 * 2f64.powi(attempt as i32 - 1)).min(5.0);
    let jitter = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) % 1000) as f64 / 1000.0;
    base * (1.0 - jitter * 0.25)
}

/// A text as JSON writes it (the escapes Python's `json.dumps` and the SDK's encoder make).
pub fn js(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

/// A number as Python's `json.dumps` writes it (the shortest that reads back the same).
fn python_float(p: f64) -> String {
    let s = format!("{p:?}");
    if s.contains('e') || s.contains('.') { s } else { format!("{s}.0") }
}

/// Python's `round(x, 3)`: the nearest number of three decimals, ties to even on the exact value.
pub fn round3(x: f64) -> f64 {
    format!("{x:.3}").parse().unwrap_or(x)
}

// ------------------------------------------------------------------ SHA-256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// The SHA-256 of some bytes, in lower-case hexadecimal (as Python's `hexdigest`).
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            (hh, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_is_right() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        assert_eq!(sha256_hex(&[b'a'; 1000]), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }

    #[test]
    fn numbers_are_written_and_rounded_as_python_does() {
        assert_eq!((python_float(0.5), python_float(1.0), python_float(0.123456789)), ("0.5".to_string(), "1.0".to_string(), "0.123456789".to_string()));
        assert_eq!((round3(0.0625), round3(0.9995), round3(0.12345)), (0.062, 1.0, 0.123));
    }

    #[test]
    fn the_key_is_read_from_its_file_and_never_shown() {
        let dir = std::env::temp_dir().join(format!("jev-key-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("key.txt");
        let c = Credentials::file(&file);
        assert!(c.key().unwrap_err().starts_with("No TypeSafe API key: set TYPESAFE_API_KEY or put the key in "));
        std::fs::write(&file, "  \n").unwrap();
        assert!(c.key().unwrap_err().starts_with("TypeSafe API key file is empty: "));
        std::fs::write(&file, " secret-key-1\n").unwrap();
        assert_eq!(c.key().unwrap(), "secret-key-1");
        let given = Credentials { key: "secret-key-2".into(), key_file: file.clone() };
        assert!(!format!("{given:?}{c:?}").contains("secret"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_answer_is_read_past_a_continue() {
        let a = parse_answer("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 429 Too Many\r\nRetry-After: 2\r\n\r\n{\"detail\":\"slow down\"}").ok().unwrap();
        assert_eq!((a.status, header(&a.headers, "retry-after"), message(&a.body)), (429, Some("2"), "slow down".to_string()));
    }
}
