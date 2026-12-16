//! The agent's lookups against the real library: what is left out stays out, and the tool says
//! plainly what it did where it differs from the original's. Skipped when the library's data is
//! not on this machine. How closely each command's text matches the original's is measured
//! apart, by `examples/st_run.rs` and `examples/st_expect.py`.

use shared::Library;
use std::path::{Path, PathBuf};
use theo_library::IndexLibrary;

fn library() -> Option<IndexLibrary> {
    let dir = std::env::var_os("THEO_DATA").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../data"));
    if !dir.join("theology.db").exists() {
        eprintln!("SKIPPED: no library data at {}", dir.display());
        return None;
    }
    Some(IndexLibrary::open(&dir).expect("the library"))
}

fn words(command: &[&str]) -> Vec<String> {
    command.iter().map(|w| w.to_string()).collect()
}

#[test]
fn a_work_left_out_is_not_there_for_any_command() {
    let Some(library) = library() else { return };
    let out = words(&["wcf"]);
    // With nothing left out the confession is read, and the lookup says which work it drew on.
    let found = library.agent_lookup(&words(&["read", "wcf.11.1"]), &[]);
    assert!(found.text.starts_with("# Chapter 11. Of Justification › 11.1\nCite as: WCF 11.1"), "{}", found.text);
    assert_eq!(found.works.iter().map(|(w, m)| (w.as_str(), m.owner_only)).collect::<Vec<_>>(), [("wcf", true)]);
    // Left out, it is as if the library never had it: by name, in a search, in a list, as a proof.
    for command in [&["read", "wcf.11.1"][..], &["toc", "wcf"], &["near", "wcf.11.1"], &["cite", "wcf.11.1"], &["sources", "wcf.11.1"], &["proofs", "wcf.11.1"], &["find", "justified", "-i", "wcf.11"]] {
        let found = library.agent_lookup(&words(command), &out);
        assert!(found.text.contains("No such node: wcf") && found.works.is_empty(), "{command:?}: {}", found.text);
    }
    for command in [&["search", "alone instrument of justification", "-c", "standards", "-k", "5"][..], &["works"], &["cited", "Rom 8:30", "-c", "standards", "-k", "20"], &["commentary", "Rom 8:30"], &["topic", "justification", "-c", "standards"], &["term", "justification"], &["event", "westminster-assembly"]] {
        let found = library.agent_lookup(&words(command), &out);
        assert!(!found.text.contains("`wcf.") && !found.text.contains("`wcf`") && !found.works.iter().any(|(w, _)| w == "wcf"), "{command:?}: {}", found.text);
        assert!(found.text.len() > 40, "{command:?} found something else: {}", found.text);
    }
    // The text that stands in for it is still there.
    assert!(library.agent_lookup(&words(&["read", "wcf1647.11.1"]), &out).text.contains("Those whom God effectually calleth"));
    // A name that could reach outside the list of works is refused, not run.
    assert!(library.agent_lookup(&words(&["works"]), &words(&["x') OR 1=1 --"])).text.starts_with("Error: "));
}

#[test]
fn the_tool_says_plainly_what_it_did() {
    let Some(library) = library() else { return };
    let say = |command: &[&str]| library.agent_lookup(&words(command), &[]).text;
    if library.meaning().is_some() {
        // With the vectors, a search is by words and meaning, as the original's, and says nothing.
        assert!(!say(&["search", "does God change his mind"]).contains("**Note"));
        assert!(say(&["search", "does God change his mind", "--rerank"]).starts_with("**Note: --rerank was not applied.** The judging service (Jev) has no key here; the search below is by words and meaning, not reranked."));
        let topic = say(&["topic", "justification", "-k", "1"]);
        assert!(topic.starts_with("# Justification") && topic.contains("**Note: these passages were found as the original finds its candidates") && topic.contains("· not judged"), "{topic}");
    } else {
        assert!(say(&["search", "does God change his mind"]).starts_with("**Note: this search was by words only.**"));
        let topic = say(&["topic", "justification", "-k", "1"]);
        assert!(topic.starts_with("# Justification") && topic.contains("**Note: these passages were found by the topic's name") && topic.contains("· found by words, not judged"), "{topic}");
    }
    // Asked for words, or given a Bible reference (found as the books write it), it adds no note.
    assert!(!say(&["search", "does God change his mind", "--keyword"]).contains("**Note"));
    assert!(!say(&["search", "Rom 5:12"]).contains("**Note"));
    assert!(say(&["topic"]).contains("- **justification**: Justification"));
    assert!(say(&["harmony", "wcf.11.1", "lbcf.11.1"]).starts_with("This index was built before the confession harmony"));
    assert!(say(&["xref", "Rom 8:28"]).starts_with("This index was built before the cross-references"));
    assert!(say(&["frobnicate"]).contains("No such command 'frobnicate'. The commands are: search, topic,"));
    assert!(say(&[]).contains("Missing command"));
    // Stand-ins are told as the catalog has them.
    assert!(library.stand_ins().contains(&("wcf1647".to_string(), "wcf".to_string())));
    assert!(library.work_named("wcf1647").is_some_and(|name| name.contains("Westminster Confession")));
}
