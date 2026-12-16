//! The door's addresses for people, places and events, the names in a chapter and what cites a
//! passage: the real program and the real library, asked as a browser asks. What is expected
//! here was read from the original Theo's answers on this same library (its Python run from a
//! scratch copy), so each line checks the original's behaviour and its JSON. Skipped when the
//! library's data is not on this machine.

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

#[test]
fn people_places_and_events_answer_as_the_original_does() {
    let Some(data) = data() else { return };
    let state = std::env::temp_dir().join(format!("theo-names-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let host = Host::start(&data, &state);

    // The owner, and a friend she invites: an ordinary reader.
    assert_eq!(host.get("", "/api/names?q=john").0, 401, "nothing for someone who has not signed in");
    let (status, _, owner) = host.call("", "POST", "/api/setup", Some(json!({ "username": "david", "name": "David", "password": "correct horse battery" })));
    assert_eq!(status, 200);
    let invitation = host.call(&owner, "POST", "/api/invitations", Some(json!({ "note": "" }))).1["path"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    let (status, _, ann) = host.call("", "POST", &format!("/api/invitations/{invitation}"), Some(json!({ "username": "ann", "name": "Ann", "password": "correct horse battery" })));
    assert_eq!(status, 200);
    let get = |path: &str| host.get(&ann, path);

    // ---- /api/names and /api/people
    assert_eq!(get("/api/names?q=jeru").1, json!({ "names": [
        { "kind": "person", "id": "gideon_1314", "name": "Gideon", "verses": 49 }, { "kind": "person", "id": "jerushah_882", "name": "Jerushah", "verses": 2 }, { "kind": "person", "id": "jerubbesheth_881", "name": "Jerubbesheth", "verses": 1 },
        { "kind": "place", "id": "jerusalem", "name": "Jerusalem", "verses": 955, "what": "settlement" }, { "kind": "place", "id": "jeruel", "name": "Jeruel", "verses": 1, "what": "region" },
    ] }));
    assert_eq!(get("/api/names?q="), (400, json!({ "detail": "Give q" })));
    let (_, people) = get("/api/people?q=joseph");
    assert_eq!(people["credit"], "People: Theographic Bible Metadata (CC BY-SA 4.0)");
    assert_eq!(each(&people["people"], "id")[..3], [json!("joseph_1710"), json!("joseph_1715"), json!("joseph_1716")]);
    assert_eq!((people["people"].as_array().unwrap().len(), keys(&people["people"][0])), (12, vec!["aka", "gender", "id", "name", "title", "verses"]));
    assert_eq!(get("/api/people").0, 400);

    // ---- /api/person/{want}: a family
    let (_, isaac) = get("/api/person/Isaac");
    assert_eq!(keys(&isaac), ["aka", "ancestors", "children", "credit", "descendants", "gender", "id", "name", "names", "parents", "siblings", "spouses", "title", "verses"]);
    assert_eq!((&isaac["id"], &isaac["ancestors"], &isaac["descendants"]), (&json!("isaac_616"), &json!(23), &json!(700)));
    assert_eq!(each(&isaac["parents"], "title"), [json!("Abraham"), json!("Sarah")]);
    assert_eq!(isaac["parents"][0]["link"], json!({ "refs": ["Genesis 17:18–19", "Genesis 17:21–22", "Genesis 21:3", "Genesis 21:4", "Genesis 21:5", "Genesis 21:8"], "given": false, "note": null }));
    assert_eq!((each(&isaac["children"], "title"), each(&isaac["children"], "with")), (vec![json!("Jacob (Israel)"), json!("Esau (Edom)")], vec![json!("rebekah_2401"), json!("rebekah_2401")]));
    assert_eq!((&isaac["siblings"][1]["title"], &isaac["siblings"][1]["half"], &isaac["siblings"][1]["via"]), (&json!("Ishmael (Son of Hagar)"), &json!(true), &json!(["abraham_58"])));
    assert_eq!(isaac["names"], json!({ "abraham_58": "Abraham", "rebekah_2401": "Rebekah" }));
    assert!(isaac["parents"][0].get("with").is_none() && isaac["children"][0].get("half").is_none(), "each kind of relative has its own fields only");
    assert_eq!(get("/api/person/Jacob").1["id"], "israel_682", "a name means whoever of that name is named most");
    assert_eq!(get("/api/person/Zzyzx"), (404, json!({ "detail": "No person 'Zzyzx'" })));

    // ---- /api/person/{id}/page
    let (_, paul) = get("/api/person/Paul/page?version=bsb");
    assert_eq!(keys(&paul), ["aka", "credit", "dictionary", "divine", "events", "events_credit", "family", "gender", "id", "meanings", "name", "namesakes", "places", "places_credit", "title", "verse_list", "verses"]);
    assert_eq!((&paul["id"], &paul["aka"], &paul["divine"], &paul["namesakes"], &paul["family"]), (&json!("paul_2479"), &json!(["Saul", "Mercurius"]), &json!(false), &json!(0), &json!(false)));
    assert_eq!(paul["dictionary"], json!([{ "id": "easton.p.paul", "work_id": "easton", "name": "Easton", "title": "Paul" }, { "id": "smith_dict.p.paul", "work_id": "smith_dict", "name": "Smith", "title": "Paul" }]));
    assert_eq!(paul["meanings"], json!([{ "id": "hitchcock.p.paul", "title": "Paul", "text": "small; little" }]));
    let verses = &paul["verse_list"];
    assert_eq!((&verses["count"], &verses["span"], &verses["listed"], &verses["groups"][0]["book"], &verses["groups"][0]["count"], &verses["groups"][0]["refs"][14]), (&json!(179), &json!("Acts 7 – 2 Peter 3"), &json!(true), &json!("Acts"), &json!(150), &json!("12:25–13:2")));
    assert_eq!(verses["shown"][0], json!({ "ref": "Acts 7:58", "book": "Acts", "text": "They dragged him out of the city and began to stone him. Meanwhile the witnesses laid their garments at the feet of a young man named Saul." }));
    assert_eq!((&paul["places"][0]["id"], &paul["places"][0]["certainty"], paul["places"][0]["together"].is_u64(), &paul["events"][0]["id"]), (&json!("jerusalem"), &json!("certain"), true, &json!("stephen-is-stoned")));
    let (_, god) = get("/api/person/god_1324/page");
    assert_eq!((&god["title"], &god["divine"], &god["verse_list"]["listed"], &god["verse_list"]["count"], &god["verse_list"]["groups"]), (&json!("God (Yahweh)"), &json!(true), &json!(false), &json!(8587), &json!([])));
    assert_eq!(get("/api/person/Paul/page?version=niv"), (400, json!({ "detail": "Unknown Bible: niv" })));
    assert_eq!(get("/api/person/Zzyzx/page").0, 404);

    // ---- /api/places: a map
    let (_, map) = get("/api/places?ids=philippi,Antioch,atlantis,philippi");
    assert_eq!((each(&map["places"], "id"), &map["missing"], &map["credit"]), (vec![json!("philippi"), json!("antioch-1")], &json!(["atlantis"]), &json!("Places: OpenBible.info (CC BY 4.0)")));
    assert_eq!(map["places"][0], json!({ "id": "philippi", "name": "Philippi", "kind": "settlement", "lon": 24.284576, "lat": 41.012072, "site": "Philippi", "score": 1000, "precision_m": 5, "alternatives": [], "verses": 4, "here": [], "certainty": "certain" }));
    let (_, journey) = get("/api/places?ref=Acts%2016:6-12");
    assert_eq!(each(&journey["places"], "name"), ["Asia", "Galatia", "Phrygia", "Bithynia", "Mysia", "Troas", "Greece", "Macedonia", "Neapolis", "Samothrace", "Philippi"].map(|n| json!(n)));
    assert_eq!(journey["places"][7]["here"], json!([[16, 9], [16, 10], [16, 12]]));
    assert_eq!(get("/api/places"), (400, json!({ "detail": "Give ids or ref" })));

    // ---- /api/place/{id} and its page
    let (_, philippi) = get("/api/place/philippi");
    assert_eq!(keys(&philippi), ["alternatives", "certainty", "credit", "dictionary", "id", "kind", "lat", "lon", "name", "precision_m", "refs", "score", "site", "verses"]);
    assert_eq!(philippi["refs"], json!(["Acts 16:12", "Acts 20:6", "Philippians 1:1", "1 Thessalonians 2:2"]));
    assert_eq!(philippi["dictionary"], json!([{ "id": "easton.p.philippi", "work_id": "easton", "name": "Easton" }, { "id": "hitchcock.p.philippi", "work_id": "hitchcock", "name": "Hitchcock" }, { "id": "smith_dict.p.philippi", "work_id": "smith_dict", "name": "Smith" }]));
    assert_eq!(get("/api/place/Antioch"), (404, json!({ "detail": "No place 'Antioch'" })), "in brief, by id only");
    let (_, page) = get("/api/place/Philippi/page");
    assert_eq!(keys(&page), ["alternatives", "certainty", "credit", "dictionary", "events", "events_credit", "id", "kind", "lat", "lon", "meanings", "name", "people", "people_credit", "precision_m", "score", "site", "verse_list", "verses"]);
    assert_eq!(page["people"][2], json!({ "id": "paul_2479", "title": "Paul", "verses": 179, "together": 1 }));
    assert_eq!((&page["meanings"][0]["text"], &page["events"][0]["id"], &page["verse_list"]["groups"][0]), (&json!("same as Philip, in the plural"), &json!("call-to-macedonia"), &json!({ "book": "Acts", "refs": ["16:12", "20:6"], "count": 2 })));
    assert_eq!(get("/api/place/atlantis/page").0, 404);

    // ---- /api/events: a timeline
    let (_, t) = get("/api/events?ids=exodus-from-egypt,creation-of-all-things,council-of-nicaea,ragnarok");
    assert_eq!(keys(&t), ["chronology", "credits", "events", "missing", "periods"]);
    assert_eq!((each(&t["events"], "id"), each(&t["periods"], "id"), &t["missing"]), (vec![json!("exodus-from-egypt"), json!("creation-of-all-things"), json!("council-of-nicaea")], vec![json!("israel-in-egypt"), json!("wilderness"), json!("imperial-church")], &json!(["ragnarok"])));
    assert_eq!(t["credits"], json!(["Events: Theographic Bible Metadata (CC BY-SA 4.0)", "Church history: Theo"]));
    assert_eq!(keys(&t["events"][0]), ["about", "date", "end_year", "hi", "id", "kind", "lo", "proposals", "seq", "title", "weight", "year"]);
    assert_eq!((&t["events"][0]["date"], &t["events"][0]["lo"], &t["events"][0]["hi"], &t["events"][2]["date"], &t["periods"][0]["period_of"]), (&json!("c. 1491 BC"), &json!(-1491), &json!(-1260), &json!("AD 325"), &json!("bible")));
    assert_eq!(t["events"][0]["proposals"][1], json!({ "year": -1446, "label": "early date", "basis": "1 Kings 6:1 (480 years before Solomon's fourth year, 966 BC by Thiele's reckoning)", "about": true }));
    assert!(t["chronology"].as_str().unwrap().starts_with("Theographic's biblical dates follow one chronology"));
    let (_, church) = get("/api/events?from=500&to=300&kind=church");
    assert_eq!((church["events"].as_array().unwrap().len(), each(&church["periods"], "id"), &church["credits"]), (13, vec![json!("early-church"), json!("imperial-church")], &json!(["Church history: Theo"])));
    let (_, abraham) = get("/api/events?q=Abraham");
    assert_eq!((abraham["events"].as_array().unwrap().len(), &abraham["events"][0]["id"], each(&abraham["periods"], "id")), (11, &json!("birth-of-abraham"), vec![json!("patriarchs")]));
    assert_eq!(get("/api/events?periods=patriarchs").1["periods"][0]["date"], "c. 1921–1635 BC");
    assert_eq!(get("/api/events"), (400, json!({ "detail": "Give ids, periods, ref, q, or from and to" })));
    assert_eq!(get("/api/events?q=x&kind=legend"), (400, json!({ "detail": "Unknown kind: legend" })));
    assert_eq!(get("/api/events?from=soon&to=later").0, 422);

    // ---- /api/event/{id}
    let (_, exodus) = get("/api/event/The%20Exodus%20from%20Egypt");
    assert_eq!(keys(&exodus), ["about", "chronology", "credit", "date", "end_year", "hi", "id", "kind", "lo", "note", "passage", "people", "places", "proposals", "seq", "sources", "title", "verse_count", "verses", "weight", "year"]);
    assert_eq!((&exodus["id"], &exodus["passage"], &exodus["verse_count"], &exodus["sources"], &exodus["note"]), (&json!("exodus-from-egypt"), &json!("Exodus 6:7–13:17"), &json!(223), &Value::Null, &Value::Null));
    assert_eq!((&exodus["verses"], &exodus["people"]), (&json!([{ "book": "Exodus", "refs": ["6:7–13:17"], "count": 223 }]), &json!([{ "id": "moses_2108", "title": "Moses" }, { "id": "aaron_1", "title": "Aaron" }])));
    assert_eq!(exodus["places"], json!([{ "id": "egypt", "name": "Egypt", "kind": "region", "lon": 31.3075, "lat": 30.129444, "certainty": "certain" }]));
    assert!(exodus["chronology"].is_string() && exodus["credit"] == "Events: Theographic Bible Metadata (CC BY-SA 4.0)");
    let (_, nicaea) = get("/api/event/council-of-nicaea");
    assert_eq!((&nicaea["credit"], &nicaea["chronology"], &nicaea["sources"][2]), (&json!("Church history: Theo"), &Value::Null, &json!({ "id": "schaff_creeds1.ch2.x3", "cite": "Schaff, Creeds I ch. 2 \"The Nicene Creed\", p. 23" })));
    assert_eq!(get("/api/event/ragnarok"), (404, json!({ "detail": "No event 'ragnarok'" })));

    // ---- /api/chapter-names
    let (_, names) = get("/api/chapter-names?ref=Acts%2016");
    assert_eq!(names["people"][1], json!({ "id": "paul_2479", "title": "Paul", "verses": 179, "here": 11 }));
    assert_eq!(names["places"][1], json!({ "id": "lystra", "name": "Lystra", "kind": "settlement", "located": true, "here": 2 }));
    assert_eq!(names["credits"], json!(["People: Theographic Bible Metadata (CC BY-SA 4.0)", "Places: OpenBible.info (CC BY 4.0)"]));
    assert_eq!(get("/api/chapter-names?ref=Hezekiah%203").0, 400);

    // ---- /api/cited: a reader is shown the free text of the Confession, the owner her own copy.
    let cited = |who: &str| host.get(who, "/api/cited?ref=Romans%208:28&kind=proof").1;
    assert_eq!(each(&cited(&ann), "work_id"), ["wcf1647", "savoy", "lbcf", "hc", "wlc1647"].map(|w| json!(w)));
    assert_eq!(each(&cited(&owner), "work_id"), ["wcf", "savoy", "lbcf", "hc", "wlc"].map(|w| json!(w)));
    let wcf = &cited(&owner)[0];
    assert_eq!(keys(wcf), ["author", "category", "more", "nodes", "work", "work_id", "year"]);
    assert_eq!((&wcf["more"], each(&wcf["nodes"], "cite")), (&json!(2), vec![json!("WCF 17.1"), json!("WCF 3.6"), json!("WCF 3.5")]));
    assert_eq!((&wcf["nodes"][0]["id"], &wcf["nodes"][0]["kind"], &wcf["nodes"][0]["marker"], &wcf["nodes"][0]["span"], &wcf["nodes"][0]["times"], &wcf["nodes"][0]["cites"]), (&json!("wcf.17.1"), &json!("proof"), &json!("17.1a"), &json!("Romans 8:28–30"), &json!(1), &json!(8)));
    let (_, all) = host.get(&owner, "/api/cited?ref=Romans%208:28&k=1&category=theology");
    let strong = all.as_array().unwrap().iter().find(|w| w["work_id"] == "strong").expect("Strong cites it");
    assert_eq!((&strong["nodes"][0]["kind"], &strong["nodes"][0]["marker"], &strong["nodes"][0]["times"]), (&json!("text"), &Value::Null, &json!(4)));
    assert!(all.as_array().unwrap().iter().all(|w| w["category"].as_str().unwrap().starts_with("theology/") && w["nodes"].as_array().unwrap().len() == 1));
    assert_eq!(get("/api/cited?ref=Romans%208:28&kind=footnotes"), (400, json!({ "detail": "kind is proof, text or all" })));

    drop(host);
    let _ = std::fs::remove_dir_all(&state);
}
