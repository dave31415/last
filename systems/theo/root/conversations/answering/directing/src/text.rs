// Reading the agent's lookups as text: a plain label for each, which passages were read and
// cited, and the answer's Sources made into links. Pure functions.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The href a linked source opens with.
pub const PASSAGE_LINK: &str = "#node:";

/// The command as a shell would split it: words with their quotes removed, and runs of
/// `( ) ; < > | &` as words of their own.
fn words(command: &str) -> Vec<String> {
    let (mut out, mut word, mut quote, mut has) = (Vec::new(), String::new(), None::<char>, false);
    let mut end = |word: &mut String, has: &mut bool, out: &mut Vec<String>| {
        if *has {
            out.push(core::mem::take(word));
            *has = false;
        }
    };
    for c in command.chars() {
        let mark = "();<>|&".contains(c);
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '\'' || c == '"' => {
                if word.chars().all(|w| "();<>|&".contains(w)) && has { end(&mut word, &mut has, &mut out); }
                (quote, has) = (Some(c), true);
            }
            None if c.is_whitespace() => end(&mut word, &mut has, &mut out),
            None => {
                let in_marks = has && word.chars().next().is_some_and(|w| "();<>|&".contains(w));
                if has && in_marks != mark { end(&mut word, &mut has, &mut out); }
                word.push(c);
                has = true;
            }
        }
    }
    end(&mut word, &mut has, &mut out);
    out
}

fn is_marks(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| "();<>|&".contains(c))
}

/// A place in the library as the agent names it: "wcf.11.1", "calvin-inst.3.11.2".
fn is_place(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase()) && chars.all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)) && !word.ends_with('.')
}

/// What follows each `st <name>` in the command: the words up to the next mark.
fn after<'a>(all: &'a [String], name: &str) -> Vec<&'a [String]> {
    let mut found = Vec::new();
    for i in 0..all.len().saturating_sub(1) {
        if all[i] == "st" && all[i + 1] == name {
            let rest = &all[i + 2..];
            found.push(&rest[..rest.iter().position(|w| is_marks(w)).unwrap_or(rest.len())]);
        }
    }
    found
}

fn add(list: &mut Vec<String>, place: &str) {
    if !list.iter().any(|p| p == place) {
        list.push(place.to_string());
    }
}

/// The places given to `st sources`, in order, without repeats: what the answer cites.
pub fn cited(commands: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for command in commands {
        for args in after(&words(command), "sources") {
            args.iter().take_while(|a| is_place(a)).for_each(|a| add(&mut out, a));
        }
    }
    out
}

/// The passages an answer read, in order: the place of each `st read`, and those paragraphs
/// printed by `st find` that the answer went on to cite (as themselves, a section around them,
/// or a paragraph inside them). A find across a whole work is a search, not a reading; and a
/// lookup that came back as an error ("Error: No such node: ...") read nothing.
pub fn passages_read(commands: &[String], outputs: &[(String, String)]) -> Vec<String> {
    let (mut read, cited) = (Vec::new(), cited(commands));
    let failed = |command: &String| outputs.iter().any(|(c, output)| c == command && output.trim_start().starts_with("Error:"));
    for command in commands.iter().filter(|c| !failed(c)) {
        for args in after(&words(command), "read") {
            if let Some(place) = args.first().filter(|a| is_place(a)) { add(&mut read, place); }
        }
    }
    let related = |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|r| r.starts_with('.')) || b.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
    for (command, output) in outputs {
        if after(&words(command), "find").is_empty() { continue; }
        for line in output.lines() {
            let hit = line.strip_prefix("- `").and_then(|r| r.split_once("` — ")).map(|(place, _)| place);
            if let Some(place) = hit.filter(|p| is_place(p) && p.contains('.') && cited.iter().any(|c| related(p, c))) { add(&mut read, place); }
        }
    }
    read
}

// Options of a lookup that take a value, so the value is not mistaken for what is looked up.
const VALUED: [&str; 26] = ["-c", "--category", "-k", "--k", "-w", "--works", "--within", "-i", "-t", "--tag", "-m", "--max-words", "-d", "--depth", "--pool", "--threshold", "-v", "--versions", "--version", "--kind", "--what", "--suggestion", "--evidence", "-n", "--max", "--max-verses"];

/// What the reader is shown while the agent follows the original's skill for a thorough answer.
pub const SKILL_LABEL: &str = "Doing a thorough lookup across the library";

/// A short, plain line saying what one lookup is doing. `cite` turns a place into its citation.
pub fn label(command: &str, cite: &dyn Fn(&str) -> Option<String>) -> String {
    const VAGUE: &str = "Looking something up";
    // Drop redirections (`2>&1`, `>/dev/null`): their numbers and targets are not arguments.
    let (mut clean, mut skip): (Vec<String>, bool) = (Vec::new(), false);
    for word in words(command) {
        if skip { skip = false; continue; }
        if is_marks(&word) && (word.contains('<') || word.contains('>')) {
            if clean.last().is_some_and(|w| w.chars().all(|c| c.is_ascii_digit())) { clean.pop(); }
            skip = true;
            continue;
        }
        clean.push(word);
    }
    if clean.first().is_some_and(|w| w == "skill") { return SKILL_LABEL.to_string(); }
    // The first `st` lookup in a chain such as `st read X && st sources X`.
    let Some(at) = clean.iter().position(|w| w == "st") else { return VAGUE.to_string() };
    let rest = &clean[at + 1..];
    let rest = &rest[..rest.iter().position(|w| is_marks(w)).unwrap_or(rest.len())];
    let Some(lookup) = rest.first() else { return VAGUE.to_string() };
    let (mut args, mut value) = (Vec::new(), false);
    for a in &rest[1..] {
        if value { value = false; } else if a.starts_with('-') { value = VALUED.contains(&a.as_str()); } else { args.push(a.as_str()); }
    }
    let verb = match lookup.as_str() {
        "search" => "Searching",
        "read" => "Reading",
        "toc" => "Browsing the contents of",
        "verse" => "Looking up",
        "bible-search" => "Searching the Bible for",
        "sources" => "Listing the sources",
        "cite" => "Checking a citation",
        "topic" => "Looking up the topic",
        "works" => "Checking the library",
        "near" => "Looking near",
        "log-improvement" => "Noting something for the developers",
        // The original has no words of its own for the rest ("Looking something up"); these
        // are this Theo's.
        "find" => "Looking for words in",
        "commentary" => "Finding commentary on",
        "cited" => "Finding where the books cite",
        "proofs" => "Looking up the proof texts of",
        "intros" => "Finding introductions to",
        "term" => "Looking up the term",
        "bibles" => "Listing the Bibles",
        "places" => "Finding the places named in",
        "place" => "Looking up the place",
        "people" => "Finding the people named in",
        "person" => "Looking up the person",
        "events" => "Finding the events of",
        "event" => "Looking up the event",
        "xref" => "Finding cross-references for",
        "harmony" => "Comparing the confessions",
        _ => VAGUE,
    };
    let Some(first) = args.first() else {
        return match lookup.as_str() {
            "topic" => "Listing the topics".to_string(),
            "term" => "Listing the glossary".to_string(),
            _ => verb.trim_end_matches(|c: char| c == ' ').to_string(),
        };
    };
    match lookup.as_str() {
        "sources" | "works" | "log-improvement" | "cite" | "bibles" | "harmony" => verb.to_string(),
        "find" => format!("Looking for “{first}”"),
        "read" | "toc" | "near" | "proofs" => format!("{verb} {}", cite(first).unwrap_or_else(|| first.to_string())),
        "search" | "bible-search" | "topic" | "term" => format!("{verb} “{first}”"),
        _ => format!("{verb} {first}"),
    }
}

/// A source line for matching: the agent sometimes retypes a bullet instead of pasting it, with
/// straight quotes for curly ones, a hyphen for a dash, or the emphasis stars dropped.
fn key(line: &str) -> String {
    let plain: String = line.chars().filter(|c| !"*_".contains(*c)).map(|c| match c {
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{201c}' | '\u{201d}' => '"',
        '\u{2013}' | '\u{2014}' => '-',
        other => other,
    }).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Make each bullet of the answer that is one of these source lines a link to its passage.
/// `lines`: (place, its source line). A bullet that matches none is left as it is.
pub fn link_sources(answer: &str, lines: &[(String, String)]) -> String {
    let linked: Vec<String> = answer.split('\n').map(|line| {
        let body = line.trim_start();
        let Some(text) = body.strip_prefix("- ").or_else(|| body.strip_prefix("* ")) else { return line.to_string() };
        let Some((place, _)) = lines.iter().find(|(_, source)| key(source) == key(text)) else { return line.to_string() };
        let lead = &line[..line.len() - text.len()];
        format!("{lead}[{}]({PASSAGE_LINK}{place})", text.trim().replace('[', "\\[").replace(']', "\\]"))
    }).collect();
    linked.join("\n")
}

/// Milliseconds during which at least one span was running: lookups made together overlap, and
/// adding up their times would count the overlap twice.
pub fn covered(spans: &[(u64, u64)]) -> u64 {
    let mut sorted = spans.to_vec();
    sorted.sort();
    let (mut total, mut end) = (0, 0);
    for (a, b) in sorted {
        if b > end {
            total += b - a.max(end);
            end = b;
        }
    }
    total
}
