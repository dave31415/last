//! Run a list of the reader's searches through the library, as the search part asks for them, and
//! write what each finds, for comparing with the original's own search (`meaning_expect.py`
//! beside this file). Also: the query vectors alone (`--embed`), and the time each search took.
//!
//!     cargo run --release --example meaning_run -- <data folder> <cases.json> <out.json>
//!     cargo run --release --example meaning_run -- --embed <data folder> <queries.json> <out.json>
//!     cargo run --release --example meaning_run -- --time <data folder> <queries.json> [<the same without vectors>]
//!
//! A case is {"q", "shelf", "author", "work", "within", "k", "limit", "owner"}, as `/api/search`
//! takes them. The works the reader may not see are left out, and a reference typed alone is a
//! reference, as the search part does it (`root/browsing/search`).

use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};
use shared::{Library, Reader, SearchWithin};
use theo_library::IndexLibrary;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "--embed" {
        return embed(&args[1..]);
    }
    if args[0] == "--time" {
        return time(&args[1..]);
    }
    let began = Instant::now();
    let library = IndexLibrary::open(Path::new(&args[0])).expect("the library");
    let opened = began.elapsed();
    let began = Instant::now();
    let meaning = library.meaning().is_some();
    let loaded = began.elapsed();
    eprintln!("opened in {opened:?}; vectors and model read in {loaded:?} (search by meaning: {meaning}); {} MB", library.meaning().map_or(0, |m| m.size() / 1_000_000));
    let cases: Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).expect("the cases")).expect("a list of cases");
    let mut out = Vec::new();
    for c in cases.as_array().into_iter().flatten() {
        let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
        let reader = Reader { id: if c["owner"].as_bool().unwrap_or(false) { 1 } else { 2 }, owner: c["owner"].as_bool().unwrap_or(false) };
        let words: String = s("q").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
        let within = match (s("within"), s("work"), s("author"), s("shelf")) {
            (p, ..) if !p.is_empty() => SearchWithin::Place(p),
            (_, w, ..) if !w.is_empty() => SearchWithin::Work(w),
            (_, _, a, _) if !a.is_empty() => SearchWithin::Author(a),
            (_, _, _, sh) if !sh.is_empty() => SearchWithin::Shelf(sh),
            _ => SearchWithin::Everywhere,
        };
        let began = Instant::now();
        let may_go = !matches!(within, SearchWithin::Work(_) | SearchWithin::Place(_));
        let reference = (may_go && words.chars().any(|c| c.is_ascii_digit())).then(|| library.typed_reference(&words)).flatten();
        let found = match reference {
            Some((written, _)) => json!({ "kind": "reference", "ref": written }),
            None => {
                let hidden: Vec<String> = library.works().into_iter().filter(|w| !w.marks.shown_to(&reader)).map(|w| w.place).collect();
                let k = c["k"].as_u64().unwrap_or(3).clamp(1, 20) as u32;
                let most = c["limit"].as_u64().unwrap_or(25).clamp(1, 60) as u32;
                let (exact, mut hits) = library.search(&words, &within, &hidden, k, most);
                hits.retain(|h| !hidden.contains(&h.work));
                json!({ "kind": "library", "exact": exact, "hits": hits.iter().map(|h| json!({
                    "node_id": h.place, "chunk_id": h.piece, "cite": h.citation, "page": h.page, "path": h.path,
                    "snippet": h.excerpt, "marks": h.marks.iter().map(|(start, length)| json!([start, start + length])).collect::<Vec<_>>(), "anchor": h.anchor,
                })).collect::<Vec<_>>() })
            }
        };
        let mut found = found;
        found["ms"] = json!(began.elapsed().as_secs_f64() * 1000.0);
        out.push(found);
    }
    std::fs::write(&args[2], serde_json::to_string(&out).unwrap()).expect("the output file");
    println!("{} searches run", out.len());
}

/// Each query's tokens and vector, and the time the vector took.
fn embed(args: &[String]) {
    let library = IndexLibrary::open(Path::new(&args[0])).expect("the library");
    let meaning = library.meaning().expect("search by meaning");
    let resident = std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().filter(|l| l.starts_with("VmRSS") || l.starts_with("VmHWM")).collect::<Vec<_>>().join(", ");
    eprintln!("after reading the vectors and the model: {resident}");
    let queries: Vec<String> = serde_json::from_str(&std::fs::read_to_string(&args[1]).expect("the queries")).expect("a list of queries");
    let out: Vec<Value> = queries.iter().map(|q| {
        let began = Instant::now();
        let v = meaning.embedder().embed(q).expect("a vector");
        json!({ "q": q, "tokens": meaning.embedder().tokens(q), "vector": v, "ms": began.elapsed().as_secs_f64() * 1000.0 })
    }).collect();
    std::fs::write(&args[2], serde_json::to_string(&out).unwrap()).expect("the output file");
    println!("{} queries embedded", out.len());
}

/// How long each step of a search by meaning takes: embedding the query, finding the nearest
/// pieces in the whole library, and the reader's whole search (by words and meaning, excerpts cut).
fn time(args: &[String]) {
    let library = IndexLibrary::open(Path::new(&args[0])).expect("the library");
    let meaning = library.meaning().expect("search by meaning");
    let queries: Vec<String> = serde_json::from_str(&std::fs::read_to_string(&args[1]).expect("the queries")).expect("a list of queries");
    let by_words = args.get(2).map(|d| IndexLibrary::open(Path::new(d)).expect("the library without vectors"));
    let (mut embed, mut near, mut whole, mut words) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for q in &queries {
        let began = Instant::now();
        let v = meaning.embedder().embed(q).expect("a vector");
        embed.push(began.elapsed().as_secs_f64() * 1000.0);
        let began = Instant::now();
        meaning.nearest_to(&v, &theo_library::meaning::Only { works: None, within: None, body: true }, 30);
        near.push(began.elapsed().as_secs_f64() * 1000.0);
        let began = Instant::now();
        library.search(q, &SearchWithin::Everywhere, &[], 3, 25);
        whole.push(began.elapsed().as_secs_f64() * 1000.0);
        if let Some(lib) = &by_words {
            let began = Instant::now();
            lib.search(q, &SearchWithin::Everywhere, &[], 3, 25);
            words.push(began.elapsed().as_secs_f64() * 1000.0);
        }
    }
    for (what, mut t) in [("embed", embed), ("nearest", near), ("whole search", whole), ("whole search by words alone", words)] {
        if t.is_empty() {
            continue;
        }
        t.sort_by(f64::total_cmp);
        println!("{what}: median {:.0} ms, 90% {:.0} ms, max {:.0} ms", t[t.len() / 2], t[t.len() * 9 / 10], t[t.len() - 1]);
    }
}
