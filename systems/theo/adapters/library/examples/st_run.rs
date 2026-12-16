//! Run a list of the agent's lookups and write what each prints, for comparing with the
//! original's own `st` (see `st_expect.py` beside this file).
//!
//!     cargo run --release --example st_run -- <data folder> <commands.json> <out.json>
//!
//! `commands.json` is a list of {"argv": [...], "hide": [...]}.

use shared::Library;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let library = theo_library::IndexLibrary::open(std::path::Path::new(&args[0])).expect("the library");
    let commands: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).expect("the commands")).expect("a list of commands");
    let list = |v: &serde_json::Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(String::from).collect() };
    let mut out = Vec::new();
    for c in commands.as_array().into_iter().flatten() {
        let began = std::time::Instant::now();
        let found = library.agent_lookup(&list(&c["argv"]), &list(&c["hide"]));
        out.push(serde_json::json!({ "argv": c["argv"], "hide": c["hide"], "text": found.text, "works": found.works.iter().map(|(w, _)| w.clone()).collect::<Vec<_>>(), "ms": began.elapsed().as_millis() as u64 }));
    }
    std::fs::write(&args[2], serde_json::to_string(&out).unwrap()).expect("the output file");
    println!("{} commands run", out.len());
}
