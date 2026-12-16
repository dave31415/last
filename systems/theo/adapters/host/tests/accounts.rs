//! Getting in, the owner's people and settings, feedback, and the pages' own files, as a browser
//! meets them: the real program, the real library, a real state file, and a small table of
//! countries made here. Where a request comes from is said as the original's server reads it
//! behind its proxy (`X-Forwarded-For`, from this machine). Each answer was written against the
//! original's code (`routes/auth.py`, `routes/admin.py`, `routes/feedback.py`, `api.py`).
//! Skipped when the library's data is not on this machine.

mod times;

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const GOOD: &str = "correct horse battery";
const ABROAD: &str = "That didn't work. If you should be able to get in, ask the person who told you about Theo.";
const SPENT: &str = "This invitation has expired or has already been used.";
/// Addresses in the table of countries made for these tests.
const HOME: &str = "1.1.1.1";
const BELGIUM: &str = "2.2.2.2";
const NOWHERE: &str = "3.3.3.3";

fn data() -> Option<PathBuf> {
    let dir = std::env::var_os("THEO_DATA").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../data"));
    if dir.join("theology.db").exists() { Some(dir) } else { eprintln!("SKIPPED: no library data at {}", dir.display()); None }
}

/// A fresh folder for one test's state.
fn folder(name: &str) -> PathBuf {
    let state = std::env::temp_dir().join(format!("theo-accounts-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    std::fs::create_dir_all(&state).unwrap();
    state
}

/// A table of countries in DB-IP's form, gzipped as the original keeps it.
fn countries(state: &Path) -> PathBuf {
    let plain = state.join("countries.csv");
    std::fs::write(&plain, "1.0.0.0,1.255.255.255,US\n2.0.0.0,2.255.255.255,BE\n3.0.0.0,3.255.255.255,ZZ\n2a00::,2a00:ffff:ffff:ffff:ffff:ffff:ffff:ffff,FR\n").unwrap();
    assert!(Command::new("gzip").arg("-f").arg(&plain).status().unwrap().success());
    state.join("countries.csv.gz")
}

struct Reply {
    status: u16,
    head: String,
    body: Value,
    text: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().find_map(|l| l.split_once(": ").filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string()))
    }
}

struct Host {
    child: Child,
    port: u16,
    cookie: String,
    /// Where the next requests come from, as the proxy says.
    from: String,
}

impl Host {
    fn start(data: &Path, state: &Path, extra: &[&str]) -> Host {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let child = Command::new(env!("CARGO_BIN_EXE_theo")).env("TYPESAFE_API_KEY", "").env("TYPESAFE_API_KEY_FILE", "/nonexistent/no-jev-key-in-tests")
            .args(["serve", "--data"]).arg(data).arg("--state").arg(state).args(["--listen", &format!("127.0.0.1:{port}")]).args(extra)
            .env("THEO_CLAUDE", "/bin/false").env_remove("FORWARDED_ALLOW_IPS").stdout(Stdio::null()).spawn().unwrap();
        let host = Host { child, port, cookie: String::new(), from: String::new() };
        for _ in 0..200 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() { return host; }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the host did not start");
    }
    fn send(&mut self, method: &str, path: &str, body: Option<Value>, headers: &str) -> Reply {
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let forwarded = if self.from.is_empty() { String::new() } else { format!("X-Forwarded-For: {}\r\n", self.from) };
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\n{forwarded}{headers}Cookie: {}\r\nContent-Length: {}\r\n\r\n{body}", self.cookie, body.len()).unwrap();
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).unwrap();
        let reply = String::from_utf8_lossy(&reply).into_owned();
        let (head, text) = reply.split_once("\r\n\r\n").unwrap();
        let r = Reply { status: head[9..12].parse().unwrap(), head: head.to_string(), body: serde_json::from_str(text).unwrap_or(Value::Null), text: text.to_string() };
        times::check(path, &r.body);
        if let Some(set) = r.header("Set-Cookie") {
            self.cookie = set.split(';').next().unwrap().to_string();
        }
        r
    }
    fn call(&mut self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let r = self.send(method, path, body, "");
        (r.status, r.body)
    }
    fn get(&mut self, path: &str) -> (u16, Value) { self.call("GET", path, None) }
    fn post(&mut self, path: &str, body: Value) -> (u16, Value) { self.call("POST", path, Some(body)) }
    fn put(&mut self, path: &str, body: Value) -> (u16, Value) { self.call("PUT", path, Some(body)) }
    /// Sign in from where the next requests come from; the status.
    fn login(&mut self, username: &str, password: &str) -> (u16, Value) {
        self.cookie.clear();
        self.post("/api/login", json!({ "username": username, "password": password }))
    }
    /// The owner's list of sign-in problems, newest first: kind, who, detail and country.
    fn events(&mut self) -> Vec<(String, String, String, String)> {
        let (status, events) = self.get("/api/admin/events");
        assert_eq!(status, 200, "{events}");
        events["events"].as_array().unwrap().iter().map(|e| [&e["kind"], &e["who"], &e["detail"], &e["country"]].map(|v| v.as_str().unwrap().to_string()).into()).map(|[a, b, c, d]: [String; 4]| (a, b, c, d)).collect()
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The owner's account in a new Theo, signed in, from this machine.
fn owner(host: &mut Host) -> String {
    let (status, me) = host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": GOOD }));
    assert_eq!(status, 200, "{me}");
    host.cookie.clone()
}

fn invitation(host: &mut Host, owner: &str, body: Value) -> String {
    let mine = std::mem::replace(&mut host.cookie, owner.to_string());
    let from = std::mem::take(&mut host.from);
    let (status, made) = host.post("/api/invitations", body);
    assert_eq!(status, 200, "{made}");
    host.cookie = mine;
    host.from = from;
    made["path"].as_str().unwrap().rsplit('/').next().unwrap().to_string()
}

#[test]
fn getting_in_at_home_and_from_abroad() {
    let Some(data) = data() else { return };
    let state = folder("in");
    let table = countries(&state);
    let mut host = Host::start(&data, &state, &["--countries", table.to_str().unwrap()]);
    let david = owner(&mut host);

    // Who is signed in: the cookie is given again each time, for another 30 days.
    let me = host.send("GET", "/api/me", None, "");
    assert_eq!((me.status, &me.body["username"]), (200, &json!("david")));
    let set = me.header("Set-Cookie").unwrap();
    assert_eq!(set, format!("{david}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000"));
    // Over HTTPS (as the proxy says), only over HTTPS.
    assert!(host.send("GET", "/api/me", None, "X-Forwarded-Proto: https\r\n").header("Set-Cookie").unwrap().ends_with("; Secure"));
    // Without a sign-in, nothing to renew.
    host.cookie.clear();
    let nobody = host.send("GET", "/api/me", None, "");
    assert_eq!((nobody.status, nobody.header("Set-Cookie")), (401, None));
    host.cookie = david.clone();

    // Invitations: the role asked for, and the link from the address the request came to.
    let (status, made) = host.post("/api/invitations", json!({ "note": "for Ann" }));
    let code = made["path"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    assert_eq!((status, &made["link"], &made["days"], &made["daily_questions"]), (200, &json!(format!("http://localhost/join/{code}")), &json!(14), &json!(10)));
    let https = host.send("POST", "/api/invitations", Some(json!({ "role": "owner" })), "X-Forwarded-Proto: https\r\n").body;
    assert!(https["link"].as_str().unwrap().starts_with("https://localhost/join/"), "{https}");
    assert_eq!(https["daily_questions"], Value::Null, "an owner has no daily limit");
    assert_eq!(host.post("/api/invitations", json!({ "role": "boss" })), (400, json!({ "detail": "Unknown role 'boss'" })));
    assert_eq!(host.put("/api/admin/settings", json!({ "site_url": "https://theo.example.org/" })).0, 200);
    let (_, made) = host.post("/api/invitations", json!({ "role": "friend" }));
    assert!(made["link"].as_str().unwrap().starts_with("https://theo.example.org/join/"), "{made}");

    // From abroad: nobody may open or accept an invitation, sign up, or sign in, unless they are
    // the owner or allowed abroad. They are told the same sentence, whatever they tried.
    assert_eq!(host.put("/api/admin/signup", json!({ "question": "", "answer": "Main" })).0, 200);
    host.cookie.clear();
    host.from = BELGIUM.into();
    assert_eq!(host.get(&format!("/api/invitations/{code}")), (400, json!({ "detail": ABROAD })));
    assert_eq!(host.post(&format!("/api/invitations/{code}"), json!({ "username": "ann", "name": "Ann", "password": GOOD })), (400, json!({ "detail": ABROAD })));
    assert_eq!(host.post("/api/signup", json!({ "email": "bea@example.org", "name": "Bea  Lee", "password": GOOD, "answer": "Main" })), (400, json!({ "detail": ABROAD })));

    // At home (or where nobody knows): the code is good, taken once, and then spent.
    host.from = NOWHERE.into();
    assert_eq!(host.get(&format!("/api/invitations/{code}")), (200, json!({ "ok": true })));
    host.from = HOME.into();
    let (status, ann) = host.post(&format!("/api/invitations/{code}"), json!({ "username": "ann", "name": "Ann  Lee", "password": GOOD }));
    assert_eq!((status, &ann["username"], &ann["name"], &ann["role"], &ann["quota"]["kind"]), (200, &json!("ann"), &json!("Ann Lee"), &json!("friend"), &json!("daily")), "{ann}");
    assert!(!host.cookie.is_empty(), "the new reader is signed in");
    host.cookie.clear();
    assert_eq!(host.post(&format!("/api/invitations/{code}"), json!({ "username": "cat", "name": "Cat", "password": GOOD })), (400, json!({ "detail": SPENT })));
    assert_eq!(host.get(&format!("/api/invitations/{code}")), (404, json!({ "detail": SPENT })));

    // Signing in: at home as usual; from abroad refused even with the right password, but not
    // the owner; and a reader the owner allows abroad gets in from there too.
    assert_eq!(host.login("ann", GOOD).0, 200);
    assert_eq!(host.login("ann", "not the password"), (401, json!({ "detail": "That username and password don't match." })));
    assert_eq!(host.login("nobody", GOOD), (401, json!({ "detail": "That username and password don't match." })));
    host.from = BELGIUM.into();
    assert_eq!(host.login("ann", GOOD), (401, json!({ "detail": ABROAD })));
    assert_eq!(host.login("ann", "not the password"), (401, json!({ "detail": ABROAD })));
    assert!(host.cookie.is_empty());
    assert_eq!(host.login("david", GOOD).0, 200);
    let (_, people) = host.get("/api/admin/people");
    let ann_id = people["people"].as_array().unwrap().iter().find(|p| p["username"] == "ann").unwrap()["id"].clone();
    assert_eq!(host.post(&format!("/api/admin/people/{ann_id}"), json!({ "abroad": true })), (200, json!({ "ok": true })));
    assert_eq!(host.login("ann", GOOD).0, 200);
    // An address given as IPv6 is looked up too.
    host.from = "2a00::1".into();
    assert_eq!(host.login("nobody", GOOD), (401, json!({ "detail": ABROAD })));

    // The owner's list says what happened, with each address's country, and when the table of
    // countries was put in place.
    host.from.clear();
    host.cookie = david;
    let events = host.events();
    let row = |kind: &str, who: &str, detail: &str, country: &str| (kind.to_string(), who.to_string(), detail.to_string(), country.to_string());
    assert_eq!(events, [
        row("login_failed", "nobody", "no such account", "FR"),
        row("login_failed", "ann", "wrong password", "BE"),
        row("login_failed", "ann", "right password, but outside the US", "BE"),
        row("login_failed", "nobody", "no such account", "US"),
        row("login_failed", "ann", "wrong password", "US"),
        row("invite_failed", "", "expired, used or unknown code", "US"),
        row("signup_failed", "Bea Lee <bea@example.org>", "outside the US; right answer", "BE"),
        row("invite_failed", "ann", "outside the US; a good code", "BE"),
        row("invite_failed", "", "outside the US; a good code", "BE"),
    ]);
    let (_, all) = host.get("/api/admin/events?days=500");
    assert_eq!(all["days"], json!(500), "the days asked for are given back as asked");
    assert_eq!(all["countries"].as_str().unwrap().len(), 10, "the day the table was put in place: {}", all["countries"]);
    assert_eq!(all["events"][0]["address"], json!("2a00::1"));
    assert_eq!(all["events"][0]["label"], json!("Sign-in failed"));
    assert_eq!(host.get("/api/admin/events?days=soon").0, 422);
}

#[test]
fn without_a_table_of_countries_nobody_is_refused_for_where_they_are() {
    let Some(data) = data() else { return };
    let state = folder("nowhere");
    let mut host = Host::start(&data, &state, &["--countries", state.join("none.csv.gz").to_str().unwrap()]);
    let david = owner(&mut host);
    let code = invitation(&mut host, &david, json!({}));
    host.cookie.clear();
    host.from = BELGIUM.into();
    assert_eq!(host.get(&format!("/api/invitations/{code}")), (200, json!({ "ok": true })));
    assert_eq!(host.login("david", GOOD).0, 200);
    let (_, events) = host.get("/api/admin/events");
    assert_eq!(events, json!({ "days": 30, "countries": null, "events": [] }));
}

#[test]
fn sign_ups_a_day_and_the_reasons_kept() {
    let Some(data) = data() else { return };
    let state = folder("signups");
    let table = countries(&state);
    let mut host = Host::start(&data, &state, &["--countries", table.to_str().unwrap()]);
    let david = owner(&mut host);
    // Closed until the owner sets an answer.
    host.cookie.clear();
    assert_eq!(host.get("/api/signup"), (200, json!({ "open": false, "question": "What street is the church on?", "trial": 10 })));
    let sign_up = |host: &mut Host, email: &str, answer: &str| {
        host.cookie.clear();
        host.post("/api/signup", json!({ "email": email, "name": "Some One", "password": GOOD, "answer": answer }))
    };
    host.from = HOME.into();
    assert_eq!(sign_up(&mut host, "a@example.org", "Main"), (400, json!({ "detail": "Sign-up isn't open. Ask for an invitation instead." })));
    host.cookie = david.clone();
    host.from.clear();
    assert_eq!(host.put("/api/admin/signup", json!({ "question": "Who  wrote Romans?", "answer": " Paul " })), (200, json!({ "question": "Who wrote Romans?", "answer": "Paul", "open": true })));
    assert_eq!(host.get("/api/admin/signup"), (200, json!({ "question": "Who wrote Romans?", "answer": "Paul", "open": true })));
    assert_eq!(host.put("/api/admin/settings", json!({ "limits": { "signups_per_address": 2, "signups_per_day": 3 } })).0, 200);
    host.cookie.clear();
    assert_eq!(host.get("/api/signup"), (200, json!({ "open": true, "question": "Who wrote Romans?", "trial": 10 })));

    // Two from one place; the third is refused (429) though its answer is right.
    host.from = HOME.into();
    let (status, a) = sign_up(&mut host, "A@Example.org", "paul");
    assert_eq!((status, &a["username"], &a["quota"]), (200, &json!("a@example.org"), &json!({ "kind": "trial", "used": 0, "limit": 10 })));
    assert_eq!(sign_up(&mut host, "b@example.org", "Paul").0, 200);
    let too_many = json!({ "detail": "Too many people have signed up today. Try again tomorrow, or ask the person who told you about Theo for an invitation." });
    assert_eq!(sign_up(&mut host, "c@example.org", "Paul"), (429, too_many.clone()));
    // A wrong answer is refused for being wrong, not for the limit.
    assert_eq!(sign_up(&mut host, "c@example.org", "Peter"), (400, json!({ "detail": "That isn't the answer to the question. Ask someone at church if you're not sure." })));
    // From elsewhere there is room for one more, and then none in all.
    host.from = "1.1.1.2".into();
    assert_eq!(sign_up(&mut host, "a@example.org", "Paul"), (400, json!({ "detail": "There's already an account with that email address. Sign in instead." })));
    assert_eq!(sign_up(&mut host, "c@example.org", "Paul").0, 200);
    host.from = "1.1.1.3".into();
    assert_eq!(sign_up(&mut host, "d@example.org", "Paul"), (429, too_many));
    // The reason for each, for the owner.
    host.from.clear();
    host.cookie = david;
    let kept: Vec<(String, String, String)> = host.events().into_iter().map(|(kind, who, detail, _)| (kind, who, detail)).collect();
    let row = |kind: &str, who: &str, detail: &str| (kind.to_string(), who.to_string(), detail.to_string());
    assert_eq!(kept, [
        row("signup_failed", "Some One <d@example.org>", "right answer, but 3 sign-ups in all in a day (Admin, Settings)"),
        row("signup", "Some One <c@example.org>", ""),
        row("signup_failed", "Some One <a@example.org>", "email already has an account"),
        row("signup_failed", "Some One <c@example.org>", "wrong answer: \u{201c}Peter\u{201d}"),
        row("signup_failed", "Some One <c@example.org>", "right answer, but 2 sign-ups from this address in a day (Admin, Settings)"),
        row("signup", "Some One <b@example.org>", ""),
        row("signup", "Some One <A@Example.org>", ""),
        row("signup_failed", "Some One <a@example.org>", "sign-up closed"),
    ]);
}

#[test]
fn the_owners_people_and_settings() {
    let Some(data) = data() else { return };
    let state = folder("people");
    let mut host = Host::start(&data, &state, &[]);
    let david = owner(&mut host);
    let code = invitation(&mut host, &david, json!({}));
    host.cookie.clear();
    assert_eq!(host.post(&format!("/api/invitations/{code}"), json!({ "username": "ann", "name": "Ann", "password": GOOD })).0, 200);
    let ann = host.cookie.clone();
    host.cookie = david.clone();
    let person = |host: &mut Host, name: &str| host.get("/api/admin/people").1["people"].as_array().unwrap().iter().find(|p| p["username"] == name).unwrap().clone();
    let (ann_id, me_id) = (person(&mut host, "ann")["id"].clone(), person(&mut host, "david")["id"].clone());

    // Each change, and several at once.
    assert_eq!(host.post(&format!("/api/admin/people/{ann_id}"), json!({ "approved": false, "limit": 3, "abroad": true })), (200, json!({ "ok": true })));
    let p = person(&mut host, "ann");
    assert_eq!((&p["status"], &p["daily_limit"], &p["abroad"], &p["disabled"]), (&json!("trial"), &json!(3), &json!(true), &json!(false)));
    assert_eq!(host.post(&format!("/api/admin/people/{ann_id}"), json!({ "approved": true, "default_limit": true, "limit": 7 })), (200, json!({ "ok": true })));
    let p = person(&mut host, "ann");
    assert_eq!((&p["status"], &p["daily_limit"]), (&json!("approved"), &Value::Null), "back to the default, whatever limit came with it");
    // A limit out of range changes nothing sent with it. (The original refuses it before
    // anything else, with a 422 and pydantic's list of problems; here with the part's sentence.)
    assert_eq!(host.post(&format!("/api/admin/people/{ann_id}"), json!({ "abroad": false, "limit": 1001 })), (400, json!({ "detail": "A daily limit is between 0 and 1000 questions." })));
    assert_eq!(person(&mut host, "ann")["abroad"], json!(true));
    // Not your own account; and nobody is nobody.
    assert_eq!(host.post(&format!("/api/admin/people/{me_id}"), json!({ "disabled": true })), (400, json!({ "detail": "You can't disable or demote your own account." })));
    assert_eq!(host.post(&format!("/api/admin/people/{me_id}"), json!({ "approved": false })), (400, json!({ "detail": "You can't disable or demote your own account." })));
    assert_eq!(host.post(&format!("/api/admin/people/{me_id}"), json!({ "abroad": true })), (200, json!({ "ok": true })));
    assert_eq!(host.post("/api/admin/people/99", json!({ "abroad": true })), (400, json!({ "detail": "No user 99" })));
    assert_eq!(host.post("/api/admin/people/99", json!({})), (200, json!({ "ok": true })));
    // Disabling signs the person out at once.
    assert_eq!(host.post(&format!("/api/admin/people/{ann_id}"), json!({ "disabled": true })), (200, json!({ "ok": true })));
    host.cookie = ann.clone();
    assert_eq!(host.get("/api/me").0, 401);
    host.cookie = david.clone();
    assert_eq!(host.post(&format!("/api/admin/people/{ann_id}"), json!({ "disabled": false })), (200, json!({ "ok": true })));
    // Only the owner.
    host.cookie.clear();
    assert_eq!(host.login("ann", GOOD).0, 200);
    assert_eq!(host.post(&format!("/api/admin/people/{ann_id}"), json!({ "approved": true })), (403, json!({ "detail": "Only the owner can do that." })));
    assert_eq!(host.post(&format!("/api/admin/people/{ann_id}/password"), json!({})).0, 403);
    assert_eq!(host.get("/api/admin/settings").0, 403);
    let ann = host.cookie.clone();

    // A new password, shown once: the old one no longer works, and every device is signed out.
    host.cookie = david.clone();
    let (status, reset) = host.post(&format!("/api/admin/people/{ann_id}/password"), json!({}));
    let password = reset["password"].as_str().unwrap().to_string();
    assert_eq!((status, password.len(), password.split('-').count()), (200, 19, 4), "{reset}");
    assert!(password.chars().all(|c| c == '-' || "23456789abcdefghjkmnpqrstuvwxyz".contains(c)));
    host.cookie = ann;
    assert_eq!(host.get("/api/me").0, 401);
    assert_eq!(host.login("ann", GOOD).0, 401);
    assert_eq!(host.login("ann", &password).0, 200);
    host.cookie = david;
    assert_eq!(host.post("/api/admin/people/99/password", json!({})), (400, json!({ "detail": "No user 99" })));

    // The settings: the original's eight limits, each with its words, in the original's order.
    let (status, settings) = host.get("/api/admin/settings");
    assert_eq!(status, 200);
    let keys: Vec<&str> = settings["limits"].as_array().unwrap().iter().map(|l| l["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["daily_questions", "trial_questions", "lookups_per_day", "explains_per_day", "summaries_per_day", "signups_per_address", "signups_per_day", "max_active"]);
    assert_eq!(settings["limits"][0], json!({ "key": "daily_questions", "label": "Questions a day", "help": "For each approved reader, unless set for them under People. You have no limit.", "value": 10, "default": 10, "min": 0, "max": 1000 }));
    assert_eq!(settings["limits"][2], json!({ "key": "lookups_per_day", "label": "Bible-reader lookups a day", "help": "Passages found from a description (\"the prodigal son\"), for each reader. Cheap, not free.", "value": 50, "default": 50, "min": 0, "max": 10000 }));
    assert_eq!(settings["limits"][3], json!({ "key": "explains_per_day", "label": "Quick explanations a day", "help": "Ask Theo on verses chosen in the Bible reader: a short explanation from the commentaries (a few cents each). Separate from the questions a day; ones already written for the same verses are free.", "value": 20, "default": 20, "min": 0, "max": 1000 }));
    assert_eq!(settings["limits"][4], json!({ "key": "summaries_per_day", "label": "New summaries a day", "help": "AI summaries of a chapter's commentaries each reader may have written (about 10–15 cents each). Ones already written are free for everyone to read.", "value": 10, "default": 10, "min": 0, "max": 1000 }));
    assert_eq!(settings["limits"][7], json!({ "key": "max_active", "label": "Answers at once", "help": "Answers written at the same moment; more get \"Theo is busy\". Each takes up to about 0.5 GB of memory: about 4 on a 4 GB server, 8 on 8 GB.", "value": 5, "default": 5, "min": 1, "max": 50 }));
    assert_eq!(settings["site_url"], json!(""));

    // Changed: each goes to the part that keeps it, and the reply is the settings as they now stand.
    let (status, changed) = host.call("PUT", "/api/admin/settings", Some(json!({ "limits": { "lookups_per_day": 7, "explains_per_day": 0, "summaries_per_day": 3, "max_active": 2 } })));
    let values: Vec<i64> = changed["limits"].as_array().unwrap().iter().map(|l| l["value"].as_i64().unwrap()).collect();
    assert_eq!((status, values), (200, vec![10, 10, 7, 0, 3, 3, 20, 2]), "{changed}");
    assert_eq!(host.get("/api/admin/settings").1, changed);
    // Refused in the original's words: out of range, and a limit there is not.
    assert_eq!(host.call("PUT", "/api/admin/settings", Some(json!({ "limits": { "summaries_per_day": 1001 } }))), (400, json!({ "detail": "New summaries a day must be between 0 and 1000." })));
    assert_eq!(host.call("PUT", "/api/admin/settings", Some(json!({ "limits": { "max_active": 0 } }))), (400, json!({ "detail": "Answers at once must be between 1 and 50." })));
    assert_eq!(host.call("PUT", "/api/admin/settings", Some(json!({ "limits": { "lookups_per_day": 5, "no_such": 1 } }))), (400, json!({ "detail": "There's no setting 'no_such'." })));
    assert_eq!(host.get("/api/admin/settings").1, changed, "nothing was changed by a refusal");
    // A reader may not see them.
    host.cookie.clear();
    assert_eq!(host.get("/api/admin/settings").0, 401);
}

#[test]
fn feedback_and_the_developers_file() {
    let Some(data) = data() else { return };
    let state = folder("feedback");
    let mut host = Host::start(&data, &state, &[]);
    owner(&mut host);
    assert_eq!(host.post("/api/feedback", json!({ "kind": "problem", "text": "The  map\nis blank." })), (200, json!({ "ok": true })));
    assert_eq!(host.post("/api/feedback", json!({ "kind": "nonsense", "text": "Thanks!", "context": { "question": "What is\ngrace?", "answer": "Grace is a gift.", "conversation": "conv-1" } })), (200, json!({ "ok": true })));
    // A note on an answer: what was kept comes back, tidied.
    let (status, note) = host.post("/api/answer-feedback", json!({ "question": "What  is grace?", "answer": "Grace is a gift.", "conversation": "conv-1", "rating": "4", "text": " Clear,\n thanks. " }));
    assert_eq!(status, 200);
    assert_eq!((&note["kind"], &note["rating"], &note["text"], &note["question"]), (&json!("answer"), &json!("4"), &json!("Clear, thanks."), &json!("What is grace?")), "{note}");
    assert!(note["id"].is_u64() && note["at"].is_string());
    // Only "1" to "5" is a rating; with no comment either, it is refused.
    assert_eq!(host.post("/api/answer-feedback", json!({ "question": "What is grace?", "rating": "05" })), (400, json!({ "detail": "Choose how useful it was, or write a comment." })));
    assert_eq!(host.post("/api/answer-feedback", json!({ "question": "What is grace?", "rating": "up" })).0, 400);
    let (_, plain) = host.post("/api/answer-feedback", json!({ "question": "What is grace?", "rating": "9", "text": "Odd." }));
    assert_eq!(plain["rating"], Value::Null);
    // What this reader said about one answer, oldest first, found by the question however spaced.
    let (status, on) = host.get("/api/answer-feedback?question=What%20is%0Agrace%3F&conversation=conv-1");
    assert_eq!(status, 200);
    let said: Vec<(&Value, &Value)> = on.as_array().unwrap().iter().map(|e| (&e["rating"], &e["text"])).collect();
    assert_eq!(said, [(&json!("4"), &json!("Clear, thanks."))], "the note without the conversation is another answer's");
    let (_, anywhere) = host.get("/api/answer-feedback?question=What%20is%20grace%3F");
    assert_eq!(anywhere.as_array().unwrap().len(), 2);
    // Everything this reader sent, newest first, in the original's fields.
    let (status, mine) = host.get("/api/my-feedback");
    assert_eq!(status, 200);
    let kinds: Vec<&str> = mine.as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["answer", "answer", "other", "problem"]);
    let mut keys: Vec<&String> = mine[0].as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["at", "id", "kind", "question", "rating", "text"]);
    assert_eq!((&mine[2]["text"], &mine[2]["question"], &mine[3]["text"], &mine[3]["question"]), (&json!("Thanks!"), &json!("What is grace?"), &json!("The map is blank."), &Value::Null));

    // The developer's file: each entry as the original writes it.
    let file = std::fs::read_to_string(state.join("feedback.md")).unwrap();
    let day = |line: &str| line.split(" \u{b7} ").next().unwrap().len() == "### 2026-12-16".len();
    let lines: Vec<&str> = file.lines().collect();
    assert_eq!(lines[0], "# Feedback from Theo");
    assert_eq!(lines[2], "Sent from the app's Feedback dialog and the row under each answer; triaged in dev mode alongside improvements/log.md.");
    let headings: Vec<&str> = lines.iter().filter(|l| l.starts_with("### ")).map(|l| { assert!(day(l), "{l}"); l.splitn(2, " \u{b7} ").nth(1).unwrap() }).collect();
    assert_eq!(headings, ["problem \u{b7} open", "other \u{b7} open", "answer \u{b7} open", "answer \u{b7} open"]);
    let entries: Vec<&str> = file.split("\n### ").skip(1).map(|e| e.split_once('\n').unwrap().1).collect();
    assert_eq!(entries[0], "**From:** David Smith (david)\n**Feedback:** The map is blank.\n");
    assert_eq!(entries[1], "**From:** David Smith (david)\n**Feedback:** Thanks!\n**Question:** What is grace?\n**Answer (start):** Grace is a gift.\n**Conversation:** conv-1\n");
    assert_eq!(entries[2], "**From:** David Smith (david)\n**Question:** What is grace?\n**Rating:** 4/5, useful\n**Comment:** Clear, thanks.\n**Answer (start):** Grace is a gift.\n**Conversation:** conv-1\n");
    assert_eq!(entries[3], "**From:** David Smith (david)\n**Question:** What is grace?\n**Comment:** Odd.\n");
    // Refused feedback is not written.
    assert_eq!(host.post("/api/feedback", json!({ "text": "" })).0, 400);
    assert_eq!(std::fs::read_to_string(state.join("feedback.md")).unwrap(), file);
}

#[test]
fn the_pages_files() {
    let Some(data) = data() else { return };
    let state = folder("pages");
    let web = state.join("web");
    std::fs::create_dir_all(web.join("assets")).unwrap();
    std::fs::write(web.join("index.html"), "<!doctype html><title>Theo</title>").unwrap();
    std::fs::write(web.join("favicon.svg"), "<svg/>").unwrap();
    std::fs::write(web.join("assets/index-abc123.js"), "console.log(1)").unwrap();
    let mut host = Host::start(&data, &state, &["--web", web.to_str().unwrap()]);
    // A built file of assets/ never changes: kept for a year.
    let js = host.send("GET", "/assets/index-abc123.js", None, "");
    assert_eq!((js.status, js.text.as_str()), (200, "console.log(1)"));
    assert_eq!(js.header("Cache-Control").as_deref(), Some("public, max-age=31536000, immutable"));
    assert_eq!(js.header("Content-Type").as_deref(), Some("text/javascript; charset=utf-8"));
    // One that is not there is not found, and is not the first page.
    let missing = host.send("GET", "/assets/gone.js", None, "");
    assert_eq!((missing.status, missing.body), (404, json!({ "detail": "Not Found" })));
    assert_eq!(host.send("GET", "/assets/../index.html", None, "").status, 404);
    // Everything else keeps its name across builds, so it is checked again each time.
    let icon = host.send("GET", "/favicon.svg", None, "");
    assert_eq!((icon.status, icon.text.as_str(), icon.header("Cache-Control").as_deref()), (200, "<svg/>", Some("no-cache")));
    for path in ["/", "/join/ABCD-EFGH", "/admin/people", "/favicon.svg/more"] {
        let page = host.send("GET", path, None, "");
        assert_eq!((page.status, page.text.as_str(), page.header("Cache-Control").as_deref()), (200, "<!doctype html><title>Theo</title>", Some("no-cache")), "{path}");
        assert_eq!(page.header("Content-Type").as_deref(), Some("text/html; charset=utf-8"));
    }
    // Only for reading.
    let posted = host.send("POST", "/admin/people", Some(json!({})), "");
    assert_eq!((posted.status, posted.body), (405, json!({ "detail": "Method Not Allowed" })));
}
