//! The door's addresses for the books and the Bible: the list of the library, a passage for the
//! side panel, the glossary, the reader's search, the Bible reader's chapter and pickers, and
//! what the library has on a passage. The real program and the real library, asked as a
//! browser asks. What is expected here was read from the original Theo's answers on this same
//! library (its Python run from a scratch copy), so each line checks the original's behaviour
//! and its JSON. Skipped when the library's data is not on this machine.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

fn data() -> Option<PathBuf> {
    let dir = std::env::var_os("THEO_DATA").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../data"));
    if dir.join("theology.db").exists() { Some(dir) } else { eprintln!("SKIPPED: no library data at {}", dir.display()); None }
}

struct Host {
    child: Child,
    port: u16,
}

impl Host {
    fn start(data: &Path, state: &Path) -> Host {
        std::fs::create_dir_all(state).unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let child = Command::new(env!("CARGO_BIN_EXE_theo"))
            .args(["serve", "--data"]).arg(data).arg("--state").arg(state).args(["--listen", &format!("127.0.0.1:{port}")])
            .env("THEO_CLAUDE", "/bin/false").stdout(Stdio::null()).spawn().unwrap();
        let host = Host { child, port };
        for _ in 0..200 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() { return host; }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the host did not start");
    }
    /// One request as one person (by their cookie); the status, the JSON, and any cookie set.
    fn call(&self, cookie: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value, String) {
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nCookie: {cookie}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let (head, text) = reply.split_once("\r\n\r\n").unwrap();
        let set = head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).map(|c| c.split(';').next().unwrap().to_string()).unwrap_or_default();
        // A long reply comes in pieces, each after its length.
        let mut whole = String::new();
        let text = if head.contains("Transfer-Encoding: chunked") {
            let mut rest = text;
            while let Some((length, after)) = rest.split_once("\r\n") {
                let length = usize::from_str_radix(length.trim(), 16).unwrap();
                if length == 0 { break; }
                whole.push_str(&after[..length]);
                rest = &after[length + 2..];
            }
            whole.as_str()
        } else { text };
        (head[9..12].parse().unwrap(), serde_json::from_str(text).unwrap_or(Value::Null), set)
    }
    fn get(&self, cookie: &str, path: &str) -> (u16, Value) {
        let (status, body, _) = self.call(cookie, "GET", path, None);
        (status, body)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The values of one field down a list: `each(&body["places"], "id")`.
fn each(list: &Value, field: &str) -> Vec<Value> {
    list.as_array().map(|l| l.iter().map(|v| v[field].clone()).collect()).unwrap_or_default()
}
fn keys(object: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = object.as_object().map(|o| o.keys().map(String::as_str).collect()).unwrap_or_default();
    keys.sort();
    keys
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}
/// Every work in a list of the library, gathered under an author or not.
fn listed(library: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    for shelf in library["shelves"].as_array().unwrap() {
        ids.extend(each(&shelf["works"], "id"));
        for group in shelf["groups"].as_array().unwrap() {
            ids.extend(each(&group["works"], "id"));
        }
    }
    ids.iter().map(|id| text(id).to_string()).collect()
}

#[test]
fn the_books_and_the_bible_answer_as_the_original_does() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-library-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let host = Host::start(&data, &state);

    // The owner, and a friend she invites: an ordinary reader.
    assert_eq!(host.get("", "/api/library").0, 401, "nothing for someone who has not signed in");
    let (status, _, owner) = host.call("", "POST", "/api/setup", Some(json!({ "username": "david", "name": "David", "password": "correct horse battery" })));
    assert_eq!(status, 200);
    let invitation = host.call(&owner, "POST", "/api/invitations", Some(json!({ "note": "" }))).1["path"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    let (status, _, ann) = host.call("", "POST", &format!("/api/invitations/{invitation}"), Some(json!({ "username": "ann", "name": "Ann", "password": "correct horse battery" })));
    assert_eq!(status, 200);
    let get = |path: &str| host.get(&ann, path);

    // ---- /api/shelves and /api/library
    let (_, shelves) = get("/api/shelves");
    assert_eq!(each(&shelves, "id")[..3], [json!("standards"), json!("theology"), json!("commentaries")]);
    assert_eq!(keys(&shelves[0]), ["id", "name"]);
    let (_, library) = get("/api/library");
    assert_eq!(each(&library["shelves"], "id")[..6], [json!("standards/confessions"), json!("standards/catechisms"), json!("standards/church_order"), json!("theology/systematic"), json!("theology/monographs"), json!("commentaries")]);
    assert_eq!(library["shelves"][0]["name"], "Confessions");
    assert_eq!(library["shelves"][0]["works"][0], json!({ "id": "creeds", "author": "", "title": "The Ecumenical Creeds", "year": 451, "tradition": "Ancient church", "words": 1604, "covers": null, "books": [], "sermons": null }));
    // An author's many works are one entry: Calvin's 45 volumes, with what they cover between them.
    let commentaries = &library["shelves"][5];
    assert_eq!(keys(commentaries), ["groups", "id", "name", "works"]);
    let calvin = &commentaries["groups"][0];
    assert_eq!((text(&calvin["author"]), calvin["works"].as_array().unwrap().len(), &calvin["words"], text(&calvin["covers"])), ("John Calvin", 45, &json!(8642548), "Genesis–Joshua, Psalms, Isaiah–1 John, Jude"));
    assert_eq!((text(&commentaries["groups"][1]["author"]), text(&commentaries["groups"][1]["covers"])), ("Matthew Henry", "Genesis–Revelation"));
    assert!(each(&commentaries["works"], "author").iter().all(|a| a != "John Calvin"), "and are no longer listed singly");
    assert_eq!(each(&library["bibles"], "id")[..3], [json!("kjv"), json!("asv"), json!("bsb")]);
    assert_eq!(keys(&library["bibles"][0]), ["id", "label", "note"]);
    // The reader has the 1647 texts that stand in for the owner's editions; the owner has the editions.
    let (hers, his) = (listed(&library), listed(&host.get(&owner, "/api/library").1));
    assert_eq!((hers.len(), his.len()), (134, 134));
    for (stand_in, edition) in [("wcf1647", "wcf"), ("wlc1647", "wlc"), ("wsc1647", "wsc")] {
        assert!(hers.contains(&stand_in.to_string()) && !hers.contains(&edition.to_string()), "{stand_in}");
        assert!(his.contains(&edition.to_string()) && !his.contains(&stand_in.to_string()), "{edition}");
    }

    // ---- /api/node
    let (_, q1) = get("/api/node/wsc1647.q1");
    assert_eq!(keys(&q1), ["children", "cite", "compare", "heading", "id", "markdown", "next", "path", "prev", "source", "words"]);
    assert_eq!((text(&q1["heading"]), text(&q1["cite"]), text(&q1["markdown"])), ("Q. 1. What is the chief end of man?", "WSC Q. 1", "Man's chief end is to glorify God, and to enjoy him for ever."));
    assert_eq!((&q1["path"][0]["id"], &q1["prev"], &q1["next"]["id"], &q1["words"]), (&json!("wsc1647"), &Value::Null, &json!("wsc1647.q2"), &json!(13)));
    // A whole work is its outline, with the size of each division, and has no neighbours.
    let (_, whole) = get("/api/node/wsc1647");
    assert_eq!(keys(&whole), ["children", "cite", "heading", "id", "markdown", "path", "source", "words"]);
    assert_eq!(whole["children"][0], json!({ "id": "wsc1647.q1", "heading": "Q. 1. What is the chief end of man?", "words": 13 }));
    assert!(text(&whole["markdown"]).contains("\n\n- `wsc1647.q1` Q. 1. What is the chief end of man? (13w)\n"), "{}", whole["markdown"]);
    // A long division is not shown whole.
    let (_, long) = get("/api/node/hodge.vol1");
    assert!(text(&long["markdown"]).contains("[281,091 words in all — too long to show whole. Read a child:]\n- `hodge.vol1.intro` Introduction (80,237w)"), "{}", long["markdown"]);
    // Opened from a search, a long passage is shown from what was found.
    let (_, partway) = get("/api/node/paley_evidences.pt2.ch2?chunk=156311");
    assert!(text(&partway["markdown"]).starts_with("[starts partway through, 9,702 words in, before the passage found]\n\n"), "{}", &text(&partway["markdown"])[..120]);
    assert_eq!(get("/api/node/nothing"), (404, json!({ "detail": "No such passage: nothing" })));
    // The owner's edition is refused to the reader in the same words, and the stand-in to the owner.
    assert_eq!(get("/api/node/wsc.q1"), (404, json!({ "detail": "No such passage: wsc.q1" })));
    assert_eq!(get("/api/node/wsc"), (404, json!({ "detail": "No such passage: wsc" })));
    assert_eq!(host.get(&owner, "/api/node/wsc.q1").0, 200);
    assert_eq!(host.get(&owner, "/api/node/wsc1647.q1"), (404, json!({ "detail": "No such passage: wsc1647.q1" })));

    let (_, glossary) = get("/api/glossary");
    let (_, glossary) = get("/api/glossary");
    assert_eq!(glossary["groups"], json!({ "theology": "Theology", "bible": "Bible", "church": "Church and worship", "latin": "Latin and Greek terms" }));
    let aseity = glossary["terms"].as_array().unwrap().iter().find(|t| t["id"] == "aseity").expect("aseity is a term");
    assert_eq!(keys(aseity), ["aka", "group", "id", "related", "short", "term", "underline"]);
    assert_eq!((&aseity["aka"], &aseity["underline"], &aseity["group"]), (&json!(["self-existence", "aseitas", "self-existent"]), &json!(true), &json!("theology")));
    assert_eq!(keys(&aseity["short"]), ["author", "cite", "node", "quote"]);
    let (_, term) = get("/api/glossary/aseity");
    assert_eq!(keys(&term), ["aka", "defs", "group", "group_name", "id", "related", "term", "underline"]);
    assert_eq!(term["related"], json!([{ "id": "attributes-of-god", "term": "Attributes of God" }, { "id": "immutability", "term": "Immutability" }]));
    assert_eq!(term["defs"][1], json!({ "node": "strong.part4.ch1.t5.divsecond.p1", "quote": "By self-existence we mean (a) That God is “causa sui,” having the ground of his existence in himself.", "cite": "Strong, ST Pt IV ch. I V Second division 1, p. 256", "author": "Augustus Hopkins Strong", "work": "Systematic Theology", "ord": 1 }));
    assert_eq!(get("/api/glossary/Aseity"), (404, json!({ "detail": "No glossary term 'Aseity'" })));
    // No definition quoted from a work kept to the owner reaches the reader, nor from a stand-in the owner.
    let quoted_from = |who: &str| -> Vec<String> { host.get(who, "/api/glossary").1["terms"].as_array().unwrap().iter().map(|t| text(&t["short"]["node"]).split('.').next().unwrap().to_string()).collect() };
    assert!(quoted_from(&ann).iter().all(|w| !["wcf", "wlc", "wsc"].contains(&w.as_str())));
    assert!(quoted_from(&owner).iter().all(|w| !w.ends_with("1647")));

    // ---- /api/bible/books, /api/bible/outline, /api/bible and /api/bible/find
    let (_, books) = get("/api/bible/books");
    assert_eq!(keys(&books), ["aliases", "full"]);
    assert!(books["aliases"].as_array().unwrap().contains(&json!("1 cor")) && books["full"].as_array().unwrap().contains(&json!("romans")));
    let (_, outline) = get("/api/bible/outline");
    assert_eq!(outline.as_array().unwrap().len(), 66);
    assert_eq!((&outline[0]["name"], &outline[0]["ord"], &outline[0]["testament"], &outline[0]["verses"][0], &outline[39]["testament"]), (&json!("Genesis"), &json!(1), &json!("ot"), &json!(31), &json!("nt")));
    assert_eq!(get("/api/bible/outline?version=niv"), (400, json!({ "detail": "Unknown version: niv" })));
    let (_, chapter) = get("/api/bible?ref=Acts+8:37&version=asv");
    assert_eq!(keys(&chapter), ["book", "chapter", "highlight", "next", "omitted", "prev", "ref", "verses", "version"]);
    assert_eq!((&chapter["ref"], &chapter["highlight"], &chapter["prev"], &chapter["next"], &chapter["omitted"][0]["n"]), (&json!("Acts 8:37"), &json!([37]), &json!("Acts 7"), &json!("Acts 9"), &json!(37)));
    assert!(text(&chapter["omitted"][0]["kjv"]).starts_with("And Philip said, If thou believest"));
    assert_eq!(get("/api/bible?ref=Hezekiah+3"), (400, json!({ "detail": "Unknown book: 'Hezekiah'" })));
    assert_eq!(get("/api/bible?ref=John+3&version=niv"), (400, json!({ "detail": "Unknown version: niv" })));
    assert_eq!(get("/api/bible?ref=John+99"), (404, json!({ "detail": "John 99 isn't in this Bible" })));
    assert_eq!(get("/api/bible/find?q=jhn+3+16").1, json!({ "ref": "John 3:16", "how": "corrected" }));
    assert_eq!(get("/api/bible/find?q=John+3:16").1, json!({ "ref": "John 3:16", "how": "exact" }));
    assert_eq!(get("/api/bible/find?q=++"), (400, json!({ "detail": "Type a reference, such as John 3:16" })));

    // ---- /api/commentary, /api/standards and /api/proofs
    let (_, on) = get("/api/commentary?ref=Romans+8:28");
    assert_eq!(on[0], json!({ "id": "calvin_romans.ch8.x9.v28", "work_id": "calvin_romans", "kind": "commentary", "author": "John Calvin", "work": on[0]["work"], "span": "Romans 8:28", "cite": "Calvin on Romans 8:28", "words": 1017 }));
    assert!(each(&on, "kind").contains(&json!("sermon")));
    assert_eq!(get("/api/commentary?ref=grace"), (400, json!({ "detail": "Not a Bible reference: 'grace'" })));
    let (_, standards) = get("/api/standards?ref=Romans+8:28");
    assert_eq!(keys(&standards[0]), ["cite", "clause", "group", "id", "marker", "span", "work_id"]);
    assert_eq!((&standards[0]["group"], &standards[0]["work_id"]), (&json!("Westminster Standards"), &json!("wcf1647")));
    assert_eq!(host.get(&owner, "/api/standards?ref=Romans+8:28").1[0]["work_id"], "wcf", "the owner has the edition itself");
    let section = text(&standards[0]["id"]).to_string();
    let (_, proofs) = get(&format!("/api/proofs/{section}"));
    assert_eq!(keys(&proofs[0]), ["clause", "marker", "node_id", "refs"]);
    assert_eq!(keys(&proofs[0]["refs"][0]), ["more", "ref", "verses"]);
    assert_eq!(keys(&proofs[0]["refs"][0]["verses"][0]), ["chapter", "omitted", "text", "verse"]);
    assert_eq!(host.get(&owner, &format!("/api/proofs/{section}")), (404, json!({ "detail": format!("No such node: {section}") })));
    assert_eq!(get("/api/proofs/wsc.q1"), (404, json!({ "detail": "No such node: wsc.q1" })));
    assert_eq!(get(&format!("/api/proofs/{section}?version=niv")), (400, json!({ "detail": "Unknown version: niv" })));

    // ---- /api/search
    let (_, found) = get("/api/search?q=%22chief+end+is+to+glorify%22&within=wsc1647");
    assert_eq!((&found["kind"], &found["query"], &found["exact"]), (&json!("library"), &json!("\"chief end is to glorify\""), &json!(true)));
    let hit = &found["hits"][0];
    assert_eq!(keys(hit), ["anchor", "author", "chunk_id", "cite", "node_id", "page", "path", "snippet", "title", "work_id", "year"]);
    assert_eq!((&hit["node_id"], &hit["author"], &hit["year"], &hit["path"], &hit["cite"]), (&json!("wsc1647.q1"), &json!("Westminster Assembly"), &json!(1647), &json!(["Q. 1. What is the chief end of man?"]), &json!("WSC Q. 1")));
    let (snippet, mark) = (text(&hit["snippet"]["text"]), &hit["snippet"]["marks"][0]);
    let marked: String = snippet.chars().skip(mark[0].as_u64().unwrap() as usize).take((mark[1].as_u64().unwrap() - mark[0].as_u64().unwrap()) as usize).collect();
    assert_eq!(marked, "chief end is to glorify");
    assert!(hit["chunk_id"].is_u64() && !text(&hit["anchor"]).is_empty());
    // Plain words; nothing from a work kept to the owner reaches the reader.
    let (_, plain) = get("/api/search?q=effectual+calling&shelf=standards&limit=60");
    assert_eq!(plain["exact"], false);
    let works: Vec<Value> = each(&plain["hits"], "work_id");
    assert!(works.contains(&json!("wsc1647")) && !works.iter().any(|w| w == "wsc" || w == "wlc" || w == "wcf"), "{works:?}");
    let his: Vec<Value> = each(&host.get(&owner, "/api/search?q=effectual+calling&shelf=standards&limit=60").1["hits"], "work_id");
    assert!(his.contains(&json!("wsc")) && !his.contains(&json!("wsc1647")), "{his:?}");
    // A reference alone is a place to go, unless the words themselves are asked for.
    assert_eq!(get("/api/search?q=jn+3+16").1, json!({ "kind": "reference", "query": "jn 3 16", "ref": "John 3:16" }));
    let (_, on_text) = get("/api/search?q=Romans+8:28&text=true");
    assert_eq!((&on_text["kind"], &on_text["hits"][0]["snippet"]["text"], &on_text["hits"][0]["chunk_id"]), (&json!("library"), &json!("commentary on: Romans 8:28"), &Value::Null));
    // The reader's Bible, by its words.
    let (_, verses) = get("/api/search?q=%22the+LORD+is+my+shepherd%22&shelf=bible");
    assert_eq!((&verses["kind"], &verses["version"], &verses["exact"], &verses["verses"][0]["ref"]), (&json!("bible"), &json!("kjv"), &json!(true), &json!("Psalm 23:1")));
    assert_eq!(keys(&verses["verses"][0]["snippet"]), ["marks", "text"]);
    assert_eq!(get("/api/search?q=shepherd&shelf=bible&version=niv"), (400, json!({ "detail": "No Bible 'niv'" })));
    assert_eq!(get("/api/search?q=+"), (400, json!({ "detail": "Type something to search for" })));
    // Too many searches in a minute are refused; the count is each reader's own.
    let refused = (0..70).map(|_| get("/api/search?q=grace&limit=1&k=1")).find(|(status, _)| *status != 200).expect("the limit is reached");
    assert_eq!(refused, (429, json!({ "detail": "That's a lot of searches in a minute. Wait a moment, then try again." })));
    assert_eq!(host.get(&owner, "/api/search?q=grace&limit=1&k=1").0, 200);

    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}
