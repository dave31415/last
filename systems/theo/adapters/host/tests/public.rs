//! Public links as a browser and a visitor meet them: the real program, the real library and a
//! real state file, with a stand-in for the Claude program so that no AI model is called.
//! Skipped when the library's data is not on this machine.

mod times;

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Stands in for the Claude program. Its answer links into the library, writes some HTML of its
/// own, and draws a map and a timeline.
const STAND_IN: &str = r#"#!/bin/sh
cat > /dev/null
case " $* " in
  *" stream-json "*)
    printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"text","text":"Grace is **unmerited** favour; see [Hodge](#node:hodge.3.1).\n\n<script>alert(1)</script>\n\n```map\ntitle: The road\nplaces: jericho\n```\n\n```timeline\nExodus 12\n```\n"}]}}'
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
    fn start(data: &Path, state: &Path, web: &Path) -> Host {
        Host::start_with(data, state, web, STAND_IN)
    }
    /// With another stand-in for the Claude program.
    fn start_with(data: &Path, state: &Path, web: &Path, claude: &str) -> Host {
        let stand_in = state.join("claude-stand-in");
        std::fs::create_dir_all(state).unwrap();
        std::fs::write(&stand_in, claude).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&stand_in, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let child = Command::new(env!("CARGO_BIN_EXE_theo")).env("TYPESAFE_API_KEY", "").env("TYPESAFE_API_KEY_FILE", "/nonexistent/no-jev-key-in-tests")
            .args(["serve", "--data"]).arg(data).arg("--state").arg(state).arg("--web").arg(web).args(["--listen", &format!("127.0.0.1:{port}")])
            .env("THEO_CLAUDE", &stand_in).stdout(Stdio::null()).spawn().unwrap();
        let host = Host { child, port, cookie: String::new() };
        for _ in 0..200 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() { return host; }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the host did not start");
    }
    /// One request, with or without the reader's cookie: the status, the headers and the body.
    fn raw(&mut self, method: &str, path: &str, body: Option<Value>, signed_in: bool) -> (u16, String, String) {
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let cookie = if signed_in { self.cookie.clone() } else { String::new() };
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: theo.test\r\nConnection: close\r\nContent-Type: application/json\r\nCookie: {cookie}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let (head, text) = reply.split_once("\r\n\r\n").unwrap();
        if let Some(set) = head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")) {
            self.cookie = set.split(';').next().unwrap().to_string();
        }
        // An answer's stream comes in chunks; the tests here only need to know it ended.
        (head[9..12].parse().unwrap(), head.to_string(), text.to_string())
    }
    fn call(&mut self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let (status, _, text) = self.raw(method, path, body, true);
        let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        times::check(path, &reply);
        (status, reply)
    }
    fn get(&mut self, path: &str) -> (u16, Value) { self.call("GET", path, None) }
    fn post(&mut self, path: &str, body: Value) -> (u16, Value) { self.call("POST", path, Some(body)) }
    /// As a visitor: no cookie.
    fn visit(&mut self, path: &str) -> (u16, String, String) { self.raw("GET", path, None, false) }
    /// Ask in a chat and wait for the answer to be saved.
    fn ask(&mut self, chat: &str, text: &str) {
        let (status, _, stream) = self.raw("POST", &format!("/api/sessions/{chat}/messages"), Some(json!({ "text": text })), true);
        assert!(status == 200 && stream.contains("\"type\":\"done\""), "{stream}");
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn is_key(key: &str) -> bool {
    key.len() == 8 && key.chars().all(|c| "abcdefghjkmnpqrstuvwxyz23456789".contains(c))
}

#[test]
fn a_reader_publishes_an_answer_and_a_visitor_reads_it() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-public-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    // A built front end, as far as a public page needs one: its first page, and the list that
    // says where the pictures script and its styles are.
    let web = state.join("web");
    std::fs::create_dir_all(web.join(".vite")).unwrap();
    std::fs::write(web.join("index.html"), "<!DOCTYPE html><title>Theo</title>").unwrap();
    std::fs::write(web.join(".vite/manifest.json"), json!({
        "src/pictures.tsx": { "file": "assets/pictures-abc.js", "imports": ["_shared.js"], "css": ["assets/pictures.css"] },
        "_shared.js": { "file": "assets/shared.js", "css": ["assets/shared.css"] },
    }).to_string()).unwrap();
    let mut host = Host::start(&data, &state.join("state"), &web);

    // Before anyone signs in: the front page's examples (none yet), and the library as anyone may see it.
    assert_eq!(host.visit("/api/public/featured").0, 200);
    assert_eq!(serde_json::from_str::<Value>(&host.visit("/api/public/featured").2).unwrap(), json!({ "pages": [] }));
    let (status, _, public_library) = host.visit("/api/library/public");
    assert_eq!(status, 200);
    // Making, previewing and listing links are for readers.
    for path in ["/api/public/mine", "/api/public/preview?conversation=x&question=y"] {
        assert_eq!(host.visit(path).0, 401, "{path}");
    }
    assert_eq!(host.raw("POST", "/api/public", Some(json!({ "conversation": "x", "question": "y" })), false).0, 401);
    // A link that was never made: a page saying so, kept out of search engines.
    let (status, head, text) = host.visit("/pub/abcdefgh");
    assert!(status == 404 && head.contains("X-Robots-Tag: noindex") && text.contains("This page isn't here: the link may be mistyped, or it was taken down."), "{head}\n{text}");

    // The owner sets up, asks two questions in one chat, and they are saved.
    assert_eq!(host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" })).0, 200);
    let chat = host.post("/api/sessions", json!({ "prefs": {} })).1["id"].as_str().unwrap().to_string();
    host.ask(&chat, "What is grace?");
    host.ask(&chat, "And mercy?");
    let conversation = host.get("/api/conversations").1[0]["name"].as_str().unwrap().to_string();

    // The library a visitor is shown leaves out what is kept to the owner; the owner's own list has more.
    let ids = |library: &Value| -> Vec<String> { library["shelves"].as_array().unwrap().iter().flat_map(|s| s["works"].as_array().unwrap().iter().map(|w| w["id"].as_str().unwrap().to_string())).collect() };
    let (for_visitors, for_owner) = (ids(&serde_json::from_str(&public_library).unwrap()), ids(&host.get("/api/library").1));
    assert!(!for_visitors.is_empty());
    for kept_to_owner in ["wcf", "wsc", "wlc"] {
        assert!(for_owner.iter().any(|w| w == kept_to_owner) && !for_visitors.iter().any(|w| w == kept_to_owner), "{kept_to_owner}");
    }

    // What a link under the second answer would hold; a question never asked, and a conversation that is not there.
    let q = |text: &str| text.replace(' ', "+").replace('?', "%3F");
    assert_eq!(host.get(&format!("/api/public/preview?conversation={conversation}&question={}", q("And mercy?"))), (200, json!({ "questions": ["What is grace?", "And mercy?"] })));
    assert_eq!(host.get(&format!("/api/public/preview?conversation={conversation}&question={}", q("Never asked?"))), (409, json!({ "detail": "This answer can't be found in the conversation yet. Try again in a moment." })));
    assert_eq!(host.get(&format!("/api/public/preview?conversation=nosuch&question={}", q("And mercy?"))).0, 404);
    assert_eq!(host.post("/api/public", json!({ "conversation": "nosuch", "question": "And mercy?" })).0, 404);
    assert_eq!(host.post("/api/public", json!({ "question": "And mercy?" })).0, 422);

    // Make the link: its key is 8 easy characters, and its address is this server's.
    let (status, made) = host.post("/api/public", json!({ "conversation": conversation, "question": "And mercy?", "earlier": true, "extended": false }));
    let key = made["key"].as_str().unwrap().to_string();
    assert!(status == 200 && is_key(&key), "{made}");
    assert_eq!(made, json!({ "key": key, "path": format!("/pub/{key}"), "url": format!("http://theo.test/pub/{key}") }));
    // The same again is the same link; just the one answer is another.
    assert_eq!(host.post("/api/public", json!({ "conversation": conversation, "question": "And mercy?" })).1["key"], json!(key));
    let alone = host.post("/api/public", json!({ "conversation": conversation, "question": "And mercy?", "earlier": false })).1["key"].as_str().unwrap().to_string();
    assert!(is_key(&alone) && alone != key);

    // A visitor, with no cookie, opens the page.
    let (status, head, page) = host.visit(&format!("/pub/{key}"));
    assert!(status == 200 && head.contains("Content-Type: text/html; charset=utf-8") && head.contains("X-Robots-Tag: noindex") && head.contains("Cache-Control: public, max-age=300"), "{head}");
    assert!(page.contains("<title>What is grace? · Theo</title>") && page.contains("<h1>What is grace?</h1>") && page.contains("<h2 class=\"q\">And mercy?</h2>"), "{page}");
    assert!(page.contains(&format!("<meta property=\"og:url\" content=\"http://theo.test/pub/{key}\">")));
    assert!(page.contains("<p>Grace is <strong>unmerited</strong> favour; see Hodge.</p>"), "{page}");
    assert!(!page.contains("#node") && !page.contains("hodge.3.1"), "where a link into the library pointed is not on the page");
    assert!(page.contains("<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>") && !page.contains("<script>alert"), "the answer's own HTML is shown, not run");
    // Its four pictures (two in each answer) are frames, numbered across the page, with words for a browser without scripts.
    for (number, kind) in [(0, "map"), (1, "timeline"), (2, "map"), (3, "timeline")] {
        assert!(page.contains(&format!("<figure class=\"picture {kind}\"><iframe src=\"/pub/{key}/picture/{number}\"")), "{number}");
    }
    assert!(page.contains("<noscript><p><em>Map: The road (Jericho). Shown as a map in Theo.</em></p>") && page.contains("Timeline: Events in Exodus 12. Shown as a timeline in Theo."));
    // The timeline's events come from the real library, each with its date.
    assert!(page.contains("<li>") && page.contains(" BC</li>"), "{page}");
    assert!(page.contains("Answered by Theo on ") && page.contains("Theo is a study tool that answers questions") && page.contains("Theo © 2026 Dryfe Sands, LLC") && page.contains("Visit Theo"));
    assert!(!page.contains("David") && !page.contains("david"), "a page names no one");

    // One picture, for its frame: the script and styles of the built front end, and what the answer wrote.
    let (status, head, frame) = host.visit(&format!("/pub/{key}/picture/3"));
    assert!(status == 200 && head.contains("X-Robots-Tag: noindex"), "{head}");
    assert!(frame.contains("<script type=\"module\" src=\"/assets/pictures-abc.js\"></script>") && frame.contains("href=\"/assets/shared.css\"") && frame.contains("href=\"/assets/pictures.css\""));
    assert!(frame.contains(&format!("<div id=\"picture\" data-key=\"{key}\" data-kind=\"timeline\" data-source=\"Exodus 12\n\"></div>")), "{frame}");
    assert!(host.visit(&format!("/pub/{key}/picture/0")).2.contains("data-kind=\"map\" data-source=\"title: The road\nplaces: jericho\n\""));
    for missing in [format!("/pub/{key}/picture/4"), format!("/pub/{key}/picture/x"), "/pub/abcdefgh/picture/0".to_string()] {
        assert_eq!(host.visit(&missing).0, 404, "{missing}");
    }
    // The page with just the one answer has one question and two pictures.
    let (_, _, short) = host.visit(&format!("/pub/{alone}"));
    assert!(short.contains("<h1>And mercy?</h1>") && !short.contains("What is grace?") && short.contains(&format!("/pub/{alone}/picture/1")) && !short.contains(&format!("/pub/{alone}/picture/2")));

    // The reader's own links, newest first, with how often each was opened; and those of one conversation.
    let (_, mine) = host.get("/api/public/mine");
    let pages = mine["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2);
    assert_eq!((&pages[0]["key"], &pages[0]["question"], &pages[0]["questions"], &pages[0]["last"], &pages[0]["views"]), (&json!(alone), &json!("And mercy?"), &json!(1), &json!("And mercy?"), &json!(1)));
    let first = &pages[1];
    assert_eq!((&first["key"], &first["question"], &first["questions"], &first["last"], &first["views"]), (&json!(key), &json!("What is grace?"), &json!(2), &json!("And mercy?"), &json!(1)));
    assert_eq!((&first["url"], &first["conversation"], &first["name"], &first["featured"], &first["deleted"]), (&json!(format!("http://theo.test/pub/{key}")), &json!(conversation), &json!("David Smith"), &Value::Null, &Value::Null));
    assert!(first["created"].as_str().unwrap().ends_with("+00:00"));
    assert_eq!(host.get(&format!("/api/public/mine?conversation={conversation}")).1["pages"].as_array().unwrap().len(), 2);
    assert!(host.get("/api/public/mine?conversation=another").1["pages"].as_array().unwrap().is_empty());

    // What a picture on the page looks up, signed in or not, is what the page names.
    assert_eq!(host.get(&format!("/api/public/{key}/places?ids=jericho")).1["places"][0]["id"], json!("jericho-1"));
    assert_eq!(host.get(&format!("/api/public/{key}/places?ids=jerusalem")), (403, json!({ "detail": "Not shown on this page." })));

    // Across a stop and a start the links, and their counts, are still there.
    let cookie = host.cookie.clone();
    drop(host);
    let mut host = Host::start(&data, &state.join("state"), &web);
    host.cookie = cookie;
    assert_eq!(host.visit(&format!("/pub/{key}")).0, 200);
    assert_eq!(host.get("/api/public/mine").1["pages"][1]["views"], json!(2));

    // Taking one down: a visitor cannot, the reader can, and then the page is not there.
    assert_eq!(host.raw("DELETE", &format!("/api/public/{alone}"), None, false).0, 401);
    assert_eq!(host.call("DELETE", "/api/public/abcdefgh", None), (404, json!({ "detail": "No such public link." })));
    assert_eq!(host.call("DELETE", &format!("/api/public/{alone}"), None), (200, json!({ "ok": true })));
    assert_eq!(host.visit(&format!("/pub/{alone}")).0, 404);

    // Deleting the conversation empties the other page: it still opens, and says only that.
    assert_eq!(host.call("DELETE", &format!("/api/conversations/{conversation}"), None).0, 200);
    let (status, _, gone) = host.visit(&format!("/pub/{key}"));
    assert_eq!(status, 410);
    assert!(gone.contains("<h1>This conversation was deleted</h1>") && gone.contains("Deleted on ") && !gone.contains("grace") && !gone.contains("mercy"), "{gone}");
    assert_eq!(host.visit(&format!("/pub/{key}/picture/0")).0, 404);
    let (_, mine) = host.get("/api/public/mine");
    assert_eq!((&mine["pages"][0]["question"], &mine["pages"][0]["questions"]), (&json!(""), &json!(1)));
    assert!(mine["pages"][0]["deleted"].as_str().unwrap().ends_with("+00:00"));

    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}

/// Stands in for the Claude program: an answer that draws a map, a family tree and a timeline.
const PICTURES: &str = r#"#!/bin/sh
cat > /dev/null
case " $* " in
  *" stream-json "*)
    printf '%s\n' '{"type":"assistant","message":{"content":[{"type":"text","text":"The road.\n\n```map\ntitle: The road\nplaces: jericho\npassage: Acts 14\n```\n\nThe family.\n\n```family\nabraham_58\n```\n\nAnd when.\n\n```timeline\nevents: westminster-confession, exodus-from-egypt\nperiods: judges\n```\n"}]}}'
    echo '{"type":"result","is_error":false,"total_cost_usd":0.02,"duration_api_ms":5,"num_turns":1,"usage":{}}' ;;
  *) echo '{"type":"result","is_error":false,"result":"Short.","total_cost_usd":0.001}' ;;
esac
"#;

#[test]
fn a_visitors_picture_looks_up_only_what_the_page_names() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-public-pictures-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let web = state.join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<!DOCTYPE html><title>Theo</title>").unwrap();
    let mut host = Host::start_with(&data, &state.join("state"), &web, PICTURES);
    assert_eq!(host.post("/api/setup", json!({ "username": "david", "name": "David Smith", "password": "correct horse battery" })).0, 200);
    let chat = host.post("/api/sessions", json!({ "prefs": {} })).1["id"].as_str().unwrap().to_string();
    host.ask(&chat, "Where and when?");
    let conversation = host.get("/api/conversations").1[0]["name"].as_str().unwrap().to_string();
    let key = host.post("/api/public", json!({ "conversation": conversation, "question": "Where and when?" })).1["key"].as_str().unwrap().to_string();
    assert!(is_key(&key));

    // Everything below is asked as a visitor: no cookie.
    fn see(host: &mut Host, key: &str, rest: &str) -> (u16, Value) {
        let (status, _, text) = host.visit(&format!("/api/public/{key}/{rest}"));
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }
    let not_shown = (403, json!({ "detail": "Not shown on this page." }));
    let ids = |list: &Value| -> Vec<String> { list.as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect() };

    // The map: the place it names, and the places its passage names; the same answer a reader's own map gets.
    let (status, map) = see(&mut host, &key, "places?ids=jericho");
    assert_eq!((status, ids(&map["places"]), &map["missing"]), (200, vec!["jericho-1".to_string()], &json!([])));
    assert_eq!(map, host.get("/api/places?ids=jericho").1);
    let (status, map) = see(&mut host, &key, "places?ids=Jericho&ref=Acts+14");
    assert!(status == 200 && ids(&map["places"])[0] == "jericho-1" && ids(&map["places"]).contains(&"iconium".to_string()), "{map}");
    assert_eq!(see(&mut host, &key, "places?ids=iconium").0, 200);
    for refused in ["places?ids=jerusalem", "places?ids=jericho,jerusalem", "places?ref=Acts+16", "places?ids=jericho&ref=Acts+16"] {
        assert_eq!(see(&mut host, &key, refused), not_shown, "{refused}");
    }
    assert_eq!(see(&mut host, &key, "places"), (400, json!({ "detail": "Give ids or ref" })));

    // One place in full: one the map names, one where a timeline's event happened, and no other.
    let (status, place) = see(&mut host, &key, "place/jericho-1");
    assert!(status == 200 && place["id"] == json!("jericho-1") && place["refs"].as_array().is_some_and(|r| !r.is_empty()) && place["dictionary"].is_array() && place["credit"].is_string(), "{place}");
    assert_eq!(see(&mut host, &key, "place/egypt").1["id"], json!("egypt"));
    assert_eq!(see(&mut host, &key, "place/jerusalem"), not_shown);
    // The map wrote "jericho", so that may be asked for; but one place in full goes by the library's own name for it.
    assert_eq!(see(&mut host, &key, "place/jericho"), (404, json!({ "detail": "No place 'jericho'" })));

    // The family tree: the person it is about and each of their relatives, one step out.
    let (status, family) = see(&mut host, &key, "person/abraham_58");
    assert!(status == 200 && ids(&family["children"]).contains(&"isaac_616".to_string()) && family["credit"].is_string(), "{family}");
    assert_eq!(family, host.get("/api/person/abraham_58").1);
    assert_eq!(see(&mut host, &key, "person/isaac_616").1["id"], json!("isaac_616"));
    for refused in ["person/israel_682", "person/david_994", "person/Abraham", "person/Isaac"] {
        assert_eq!(see(&mut host, &key, refused), not_shown, "{refused}");
    }

    // The timeline: the events and the period it names.
    let (status, timeline) = see(&mut host, &key, "events?ids=exodus-from-egypt,westminster-confession&periods=judges");
    assert_eq!((status, ids(&timeline["events"]), ids(&timeline["periods"])), (200, vec!["exodus-from-egypt".to_string(), "westminster-confession".to_string()], vec!["judges".to_string()]));
    for refused in ["events?ids=council-of-nicaea", "events?ids=exodus-from-egypt&periods=patriarchs", "events?ref=Acts+14", "event/council-of-nicaea", "event/jericho"] {
        assert_eq!(see(&mut host, &key, refused), not_shown, "{refused}");
    }
    // A search or a span of years would look up anything: neither is heard.
    assert_eq!(see(&mut host, &key, "events?q=Jerusalem&from=-1000&to=-900"), (400, json!({ "detail": "Give ids, periods, ref, q, or from and to" })));

    // One event in full. The Westminster Confession is told from the Confession itself, which is
    // kept to the owner, and from Schaff: the owner is given both, a visitor only Schaff.
    let (status, event) = see(&mut host, &key, "event/westminster-confession");
    let owners = host.get("/api/event/westminster-confession").1;
    assert!(status == 200 && event["title"].is_string() && event["credit"].is_string(), "{event}");
    assert!(ids(&owners["sources"]).contains(&"wcf.1".to_string()), "{owners}");
    assert!(!ids(&event["sources"]).is_empty() && ids(&event["sources"]).iter().all(|s| !s.starts_with("wcf.")), "{event}");
    assert_eq!(ids(&event["sources"]), ids(&owners["sources"]).into_iter().filter(|s| !s.starts_with("wcf.")).collect::<Vec<_>>());
    assert_eq!(see(&mut host, &key, "event/exodus-from-egypt").1["places"][0]["id"], json!("egypt"));

    // A link that was never made answers nothing; nor does anything else under a real one.
    assert_eq!(see(&mut host, "abcdefgh", "places?ids=jericho"), (404, json!({ "detail": "No such page." })));
    assert_eq!(see(&mut host, "abcdefgh", "person/abraham_58"), (404, json!({ "detail": "No such page." })));
    assert_eq!(see(&mut host, &key, "person/abraham_58/page").0, 401);
    assert_eq!(host.raw("POST", &format!("/api/public/{key}/places?ids=jericho"), None, false).0, 401);

    // The conversation is deleted, which empties the page: its pictures answer nothing more.
    assert_eq!(host.call("DELETE", &format!("/api/conversations/{conversation}"), None).0, 200);
    for gone in ["places?ids=jericho", "place/jericho-1", "person/abraham_58", "events?ids=exodus-from-egypt", "event/exodus-from-egypt"] {
        assert_eq!(see(&mut host, &key, gone), (404, json!({ "detail": "No such page." })), "{gone}");
    }
    // And taken down, the same.
    assert_eq!(host.call("DELETE", &format!("/api/public/{key}"), None).0, 200);
    assert_eq!(see(&mut host, &key, "places?ids=jericho"), (404, json!({ "detail": "No such page." })));

    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}
