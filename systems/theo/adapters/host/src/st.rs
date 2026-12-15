//! The agent's lookups in the library. The agent is given one tool, `st`, and each call is one
//! command, in the wording the original Theo's agent uses (`read wcf.11.1`, `search "..."`), which
//! Theo's `directing` part knows how to describe to the reader.
//!
//! The lookups run in a small server of their own that the Claude program starts for each
//! question (`theo st-server`), speaking the tool protocol (MCP) over its input and output.
//!
//! What the agent may be given is decided here, outside the diagram: a text marked as not for AI
//! models is never given, and a reader's agent is given only what that reader may see.

use serde_json::{Value, json};
use shared::{Library, Marks, NameKind, NameRecord, Reader, SearchWithin, Settings};
use std::io::{BufRead, Write};
use std::path::Path;
use theo_library::IndexLibrary;

/// The agent's standing orders.
pub fn instructions(settings: &Settings) -> String {
    if let Some(study) = STUDY.get().and_then(|s| s.as_ref()) {
        return with_settings(format!("{study}\n\n{BRIDGE}\n\n{READER}"), settings);
    }
    let text = String::from(
"You are Theo, a study assistant for a church's theological library: Bibles, confessions, theology books, commentaries and sermons. You answer a reader's question from that library.

The reader is a member of the church, not a developer. Answer in the terms of the library and its books only. Never mention commands, tools, places' identifiers, the index, or how you work inside. If the library has nothing on a question, say so plainly.

You have one tool, `st`. Each call takes one command:
- `search \"words\"` finds passages in the books by their words. Add `-w WORK` to search one work, `-c SHELF` for one shelf.
- `read PLACE` gives a passage in full. A PLACE is the identifier printed in backticks by other commands, such as `wcf.11.1`.
- `toc WORK` lists the parts of a work or of a place in it.
- `verse \"Romans 8:28-30\"` gives Bible verses. Add `-v asv` for another Bible than the KJV.
- `bible-search \"words\"` finds verses by their words.
- `works` lists the works in the library.
- `sources PLACE PLACE ...` prints the source line for each place you cite.

How to answer:
1. Look things up before you answer. Read the passages you rely on with `read`; do not answer from a search excerpt alone, and never from memory of what a book says.
2. Write the answer in plain prose, quoting the books briefly where their words matter, and naming author and work when you draw on them.
3. Before you finish, call `sources` once with every place you relied on, and end your answer with a section headed `## Sources` that holds the lines it printed, each as a bullet, unchanged.");
    with_settings(text, settings)
}

/// The original Theo's study instructions, when the host was started with `--instructions FILE`.
pub static STUDY: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Said after the original's instructions, which were written for an agent with a shell.
const BRIDGE: &str = "# How lookups are made here

You have no shell and no files. You have one tool, `st`. Wherever these instructions write `uv run st COMMAND ...`, call the tool `st` with the command `COMMAND ...` (without `uv run st`). One command a call.

This library has these commands: search, read, toc, verse, bible-search, works, sources, cite, commentary, intros, term, people, person, place, event. `search` finds by words, not by meaning: try the words a book would use, and other words if the first find little. Commands the instructions name that are not in that list (such as topic, near, cited, find, log-improvement) are not here: do without them, and never mention that to the reader. Skills, files and folders the instructions name are not here either.

End every answer with a section headed `## Sources`, holding the lines `sources` printed for the places you relied on, each as a bullet, unchanged.";

/// Who the agent is answering (the original says the same to every chat).
const READER: &str = "# Who you are answering

The reader is a member of the church using Theo, not a developer. Answer in the terms of the library and its books only: never mention commands, tools, node IDs, files, the index, Claude Code, or how Theo works inside. If something can't be found, say so plainly (\"the library has nothing on this\") rather than describing the search. Cite as usual.";

fn with_settings(mut text: String, settings: &Settings) -> String {
    if !settings.0.is_empty() {
        text.push_str("\n\nThe reader has asked for answers like this:\n");
        for (name, value) in &settings.0 {
            text.push_str(&format!("- {name}: {value}\n"));
        }
    }
    text
}

/// The words of a command; a quoted phrase is one word.
fn words(command: &str) -> Vec<String> {
    let (mut out, mut cur, mut quote, mut any) = (Vec::new(), String::new(), None::<char>, false);
    for ch in command.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => { quote = Some(ch); any = true; }
            None if ch.is_whitespace() => {
                if any || !cur.is_empty() { out.push(std::mem::take(&mut cur)); any = false; }
            }
            None => cur.push(ch),
        }
    }
    if any || !cur.is_empty() { out.push(cur); }
    out
}

/// Longest text handed to the agent from one lookup.
const MOST: usize = 24_000;

fn capped(mut text: String) -> String {
    if text.len() > MOST {
        let mut at = MOST;
        while !text.is_char_boundary(at) { at -= 1; }
        text.truncate(at);
        text.push_str("\n\n[This is long and has been cut here. Read a smaller part of it.]");
    }
    text
}

/// The commands this library has.
const COMMANDS: &str = "search, read, toc, verse, bible-search, works, sources, cite, commentary, intros, term, people, person, place, event";

/// The start of a text, on one line.
fn excerpt(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > most { format!("{}…", line.chars().take(most).collect::<String>()) } else { line }
}

fn kind(record: &NameRecord) -> &'static str {
    match record.kind { NameKind::Person => "person", NameKind::Place => "place", NameKind::Event => "event" }
}

/// A person, place or event: what Scripture itself gives, then what each work this agent may be
/// given says, then what it is tied to.
fn name(found: Option<NameRecord>, asked: &str, given: &dyn Fn(&Marks) -> bool) -> String {
    let Some(record) = found else { return format!("There is no `{asked}` here. `people NAME` finds people, places and events by name.") };
    let mut text = format!("# {} ({})\n\n{}", record.title, kind(&record), record.text);
    for entry in record.entries.iter().filter(|e| given(&e.marks)) {
        text.push_str(&format!("\n\n## {}\n{}", entry.work, entry.text));
    }
    if !record.related.is_empty() {
        text.push_str(&format!("\n\nRelated: {}", record.related.join(", ")));
    }
    text
}

/// Run one command for this reader's agent, and give what it prints.
pub fn run(library: &dyn Library, reader: &Reader, command: &str) -> String {
    let given = |marks: &Marks| marks.shown_to(reader) && !marks.not_for_models;
    let all = words(command);
    let all: Vec<&str> = all.iter().map(String::as_str).skip_while(|w| *w == "st").collect();
    let Some((verb, rest)) = all.split_first() else { return "Give a command, such as: search \"justification by faith\"".into() };
    // Options that take a value, and everything else in order.
    let (mut args, mut work, mut shelf, mut bible) = (Vec::new(), None, None, "kjv");
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match *a {
            "-w" | "--works" | "--within" => work = it.next().copied(),
            "-c" | "--category" => shelf = it.next().copied(),
            "-v" | "--version" | "--versions" => bible = it.next().copied().unwrap_or("kjv"),
            a if a.starts_with('-') => {}
            a => args.push(a),
        }
    }
    let first = args.first().copied().unwrap_or("");
    capped(match *verb {
        "search" | "find" => {
            let within = match (work, shelf) {
                (Some(w), _) => if w.contains('.') { SearchWithin::Place(w.into()) } else { SearchWithin::Work(w.into()) },
                (None, Some(s)) => SearchWithin::Shelf(s.into()),
                _ => SearchWithin::Everywhere,
            };
            // Works this agent may not be given are left out of the search, so that what comes back is all usable.
            let leave_out: Vec<String> = library.works().into_iter().filter(|w| !given(&w.marks)).map(|w| w.place).collect();
            let (_, hits) = library.search(&args.join(" "), &within, &leave_out, 3, 8);
            if hits.is_empty() { return "Nothing found. Try other words, or fewer.".into(); }
            hits.iter().map(|h| format!("- `{}` — {}\n  {}", h.place, h.citation, h.excerpt.replace('\n', " "))).collect::<Vec<_>>().join("\n")
        }
        "read" => match library.passage(first, args.get(1).and_then(|p| p.parse().ok())) {
            Some(p) if given(&p.marks) => {
                let more = if p.parts > 1 { format!("\n\n[Part {} of {}. For another: read {} N]", p.part, p.parts, p.place) } else { String::new() };
                format!("# {}\n{}\n\n{}{more}", p.title, p.citation, p.text)
            }
            _ => format!("There is no `{first}` here. Use a place printed by search or toc."),
        },
        "toc" => {
            let lines: Vec<String> = library.outline(first).into_iter().filter(|l| given(&l.marks)).map(|l| format!("- `{}` — {} ({})", l.place, l.title, l.detail)).collect();
            if lines.is_empty() { format!("There is no `{first}` here, or it has no parts. `works` lists the works.") } else { lines.join("\n") }
        }
        "verse" => match library.understand(&args.join(" ")) {
            Some(reference) => {
                let verses = library.verses(&reference, bible);
                if verses.is_empty() { format!("{} is not in that Bible.", reference.written) } else { verses.iter().map(|v| format!("{} {}", v.reference, v.text)).collect::<Vec<_>>().join("\n") }
            }
            None => "That is not a Bible reference I can read. Write it like: verse \"Romans 8:28-30\"".into(),
        },
        "bible-search" => {
            let verses = library.search_scripture(&args.join(" "), bible);
            if verses.is_empty() { "No verse found. Try other words.".into() } else { verses.iter().take(40).map(|v| format!("{} {}", v.reference, v.text)).collect::<Vec<_>>().join("\n") }
        }
        "works" => library.works().into_iter().filter(|w| given(&w.marks)).map(|w| format!("- `{}` — {}, {} ({}; {})", w.place, w.author, w.title, w.shelf, w.covers)).collect::<Vec<_>>().join("\n"),
        "sources" => args.iter().map(|place| match (library.passage(place, None), library.source_line(place)) {
            (Some(p), Some(line)) if given(&p.marks) => format!("- {line}"),
            _ => format!("(there is no `{place}` here)"),
        }).collect::<Vec<_>>().join("\n"),
        "cite" => args.iter().map(|place| match (library.passage(place, None), library.citation(place)) {
            (Some(p), Some(citation)) if given(&p.marks) => format!("`{place}` — {citation}"),
            _ => format!("(there is no `{place}` here)"),
        }).collect::<Vec<_>>().join("\n"),
        // What the commentaries and sermons say on a passage: where each is, and how it begins.
        "commentary" => match library.understand(&args.join(" ")) {
            Some(reference) => {
                let found: Vec<String> = library.written_on(&reference).into_iter().filter(|w| given(&w.marks))
                    .map(|w| format!("- `{}` — {} (on {})\n  {}", w.place, w.citation, w.on, excerpt(&w.text, 300))).collect();
                if found.is_empty() { format!("The library has no commentary or sermon on {}.", reference.written) } else { found.join("\n") }
            }
            None => "That is not a Bible reference I can read. Write it like: commentary \"Romans 8:28\"".into(),
        },
        "intros" => {
            let found: Vec<String> = library.introductions_to(&args.join(" ")).into_iter().filter(|w| given(&w.marks))
                .map(|w| format!("- `{}` — {}\n  {}", w.place, w.citation, excerpt(&w.text, 300))).collect();
            if found.is_empty() { "The library has no introduction to that book. Give a book of the Bible, such as: intros Romans".into() } else { found.join("\n") }
        }
        "term" => {
            let found: Vec<String> = library.glossary_entry(first).into_iter().filter(|l| given(&l.marks)).map(|l| format!("- `{}` — {}\n  {}", l.place, l.title, l.detail)).collect();
            if found.is_empty() {
                let known: Vec<String> = library.glossary_terms().into_iter().filter(|l| l.title.to_lowercase().contains(&args.join(" ").to_lowercase())).take(20).map(|l| format!("- `{}` — {}", l.place, l.title)).collect();
                if known.is_empty() { format!("The glossary has no term `{first}`.") } else { format!("No term `{first}`. Did you mean one of these?\n{}", known.join("\n")) }
            } else { found.join("\n") }
        }
        "people" | "places" | "events" | "names" => {
            let found: Vec<String> = library.find_names(&args.join(" ")).iter().map(|n| format!("- `{}` — {} ({})", n.name, n.title, kind(n))).collect();
            if found.is_empty() { "No person, place or event of that name was found.".into() } else { found.join("\n") }
        }
        "person" => name(library.person(first, bible), first, &given),
        "place" => name(library.place(first, bible), first, &given),
        "event" => name(library.event(first), first, &given),
        other => format!("There is no command `{other}` in this library. The commands are: {COMMANDS}."),
    })
}

/// Serve the `st` tool to the Claude program over this process's input and output, until the
/// input ends. One line in, one line out, as the tool protocol has it.
pub fn serve(data: &Path, owner: bool) -> Result<(), String> {
    let library = IndexLibrary::open(data)?;
    // Only whether the reader is the owner bears on what may be given.
    let reader = Reader { id: 0, owner };
    let (stdin, mut stdout) = (std::io::stdin(), std::io::stdout());
    for line in stdin.lock().lines().map_while(Result::ok) {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue }; // a notice, which wants no reply
        let result = match msg["method"].as_str().unwrap_or("") {
            "initialize" => json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2024-11-05"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "library", "version": "1" },
            }),
            "tools/list" => json!({ "tools": [{
                "name": "st",
                "description": "Look something up in the library. One command a call: search \"words\" | read PLACE | toc WORK | verse \"Romans 8:28\" | bible-search \"words\" | works | sources PLACE | cite PLACE | commentary \"Romans 8:28\" | intros BOOK | term TERM | people NAME | person ID | place ID | event ID...",
                "inputSchema": { "type": "object", "properties": { "command": { "type": "string", "description": "The command, without a leading `st`." } }, "required": ["command"] },
            }] }),
            "tools/call" => json!({ "content": [{ "type": "text", "text": run(&library, &reader, msg["params"]["arguments"]["command"].as_str().unwrap_or("")) }] }),
            "ping" => json!({}),
            _ => {
                let reply = json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "no such method" } });
                writeln!(stdout, "{reply}").and_then(|_| stdout.flush()).map_err(|e| e.to_string())?;
                continue;
            }
        };
        writeln!(stdout, "{}", json!({ "jsonrpc": "2.0", "id": id, "result": result })).and_then(|_| stdout.flush()).map_err(|e| e.to_string())?;
    }
    Ok(())
}
