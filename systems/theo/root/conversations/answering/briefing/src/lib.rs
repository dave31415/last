#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub mod wording;
pub use ports::{In, Out};

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use shared::{Briefed, BriefingOp, BriefingReply, Library, Reader, Settings};
use wording::{Choice, Tradition};

/// The most of a lookup's text the agent is given, in characters; and of a field of a note.
const MOST_TEXT: usize = 30_000;
const MOST_FIELD: usize = 1000;
/// Notes for the developers taken in a day, from every chat together.
const NOTES_A_DAY: u32 = 40;

#[derive(Default)]
pub struct State {
    /// The day the notes are being counted for (days since 1970), and how many it has taken.
    day: u64,
    notes: u32,
}
shared::stored!(struct State { day, notes });

/// The works this reader's agent is not given: not shown to the reader, or not for AI models.
fn left_out(reader: &Reader, library: &dyn Library) -> Vec<String> {
    library.works().into_iter().filter(|w| !w.marks.for_agent_of(reader)).map(|w| w.place).collect()
}

// ---------------------------------------------------------------- what the agent is told

/// The choice a settings row names: by its id, or by its label on the Settings page.
fn chosen<'a>(settings: &'a Settings, names: &[&str]) -> &'a str {
    settings.0.iter().find(|(name, _)| names.contains(&name.as_str())).map(|(_, value)| value.trim()).unwrap_or("")
}

fn choice(all: &'static [Choice], said: &str, default: usize) -> &'static Choice {
    all.iter().find(|(id, label, _)| *id == said || *label == said).unwrap_or(&all[default])
}

/// "# The reader": who the reader is and what answers lean towards, or nothing when the
/// settings add nothing.
pub fn reader_section(settings: &Settings) -> String {
    let audience = choice(&wording::AUDIENCES, chosen(settings, &["About you"]), 0);
    let background = chosen(settings, &["Background", "Church background"]);
    let tradition: Option<&Tradition> = wording::TRADITIONS.iter().find(|t| t.id == background || t.label == background);
    let perspective = chosen(settings, &["Perspective", "Answers centre on"]);
    // The Settings page's own words for "my own tradition" go on to name it.
    let lens = wording::LENSES.iter().find(|(id, label, _)| *id == perspective || perspective.starts_with(label)).map_or("reformed", |l| l.0);
    let real = tradition.is_some_and(|t| !t.standards.is_empty() || t.reformed);
    let mut parts: Vec<String> = vec![audience.2.to_string()];
    let leaning = match (lens, tradition) {
        ("own", Some(t)) if !t.standards.is_empty() => {
            parts.push(wording::LENSES[2].2.replace("{name}", t.name).replace("{standards}", t.standards));
            "own"
        }
        ("balanced", _) => {
            parts.push(wording::LENSES[1].2.to_string());
            "balanced"
        }
        _ => "reformed",
    };
    if leaning != "balanced" {
        let inside = leaning == "own" || tradition.is_some_and(|t| t.id == "presbyterian");
        if tradition.is_some_and(|t| t.id == "non-christian") || audience.0 == "exploring" || (real && !inside) {
            parts.push(wording::VOICE_OUTSIDE.to_string());
        }
        if let Some(t) = tradition.filter(|_| real && !inside) {
            parts.push(wording::VOICE_BACKGROUND.replace("{name}", t.name));
        }
    }
    parts.push(choice(&wording::BIBLES, chosen(settings, &["Bible"]), 0).2.to_string());
    parts.retain(|p| !p.is_empty());
    if parts.is_empty() { String::new() } else { format!("# The reader\n\n{}", parts.join("\n\n")) }
}

/// "# The reader's preferences": the shelves the reader wants more of, each once.
pub fn preferences(settings: &Settings) -> String {
    let mut names: Vec<&str> = Vec::new();
    for said in chosen(settings, &["More attention to"]).split(';').map(str::trim) {
        if let Some((_, prompt)) = wording::SHELVES.iter().find(|(id, prompt)| *id == said || *prompt == said) {
            if !names.contains(prompt) { names.push(prompt); }
        }
    }
    if names.is_empty() { String::new() } else { format!("# The reader's preferences\n\n{}{}{}", wording::SHELVES_BEFORE, names.join("; "), wording::SHELVES_AFTER) }
}

/// For an agent that is not given some works: which texts stand in for them, and which works
/// are not here at all, so that it does not go looking.
pub fn stand_ins_note(hidden: &[String], library: &dyn Library) -> String {
    let all = library.stand_ins();
    let is_hidden = |w: &String| hidden.contains(w);
    let pairs: Vec<&(String, String)> = all.iter().filter(|(stand_in, of)| is_hidden(of) && !is_hidden(stand_in)).collect();
    // A work left out only as a second copy of one the agent is given is not missing.
    let second_copy = |w: &String| all.iter().any(|(stand_in, of)| stand_in == w && !is_hidden(of));
    let mut missing: Vec<&String> = hidden.iter().filter(|w| !pairs.iter().any(|(_, of)| of == *w) && !second_copy(w)).collect();
    missing.sort();
    let missing: Vec<String> = missing.into_iter().filter_map(|w| library.work_named(w)).collect();
    let mut out: Vec<String> = Vec::new();
    if let Some((stand_in, of)) = pairs.first() {
        let lines: Vec<String> = pairs.iter().map(|(b, a)| format!("- `{a}` → `{b}` ({})", library.work_named(b).unwrap_or_default())).collect();
        out.push(format!("{} (`{of}.11.1` → `{stand_in}.11.1`):\n{}", wording::STAND_INS_BEFORE, lines.join("\n")));
    }
    if !missing.is_empty() {
        out.push(format!("{}{}{}", wording::MISSING_BEFORE, missing.join("; "), wording::MISSING_AFTER));
    }
    if out.is_empty() { String::new() } else { format!("{}\n\n{}", wording::STAND_INS_HEAD, out.join("\n\n")) }
}

fn told(reader: &Reader, settings: &Settings, library: &dyn Library) -> String {
    let parts = [
        if reader.owner { String::new() } else { wording::READER.to_string() },
        stand_ins_note(&left_out(reader, library), library),
        reader_section(settings),
        preferences(settings),
    ];
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n")
}

// ---------------------------------------------------------------- lookups

/// The words of the first lookup in what the agent wrote, as a shell would split them, without
/// a leading `uv run st` or `st`. Anything after `|`, `;`, `&` or `>` is not part of it.
pub fn words(command: &str) -> Vec<String> {
    let (mut out, mut word, mut quote, mut has) = (Vec::new(), String::new(), None::<char>, false);
    for c in command.trim().chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '\'' || c == '"' => (quote, has) = (Some(c), true),
            None if "|;&<>".contains(c) => break,
            None if c.is_whitespace() => {
                if has { out.push(core::mem::take(&mut word)); }
                has = false;
            }
            None => {
                word.push(c);
                has = true;
            }
        }
    }
    if has { out.push(word); }
    let lead = ["uv", "run", "st"];
    let skip = if out.len() >= 3 && out[..3] == lead { 3 } else if out.first().is_some_and(|w| w == "st") { 1 } else { 0 };
    out.split_off(skip)
}

/// A field of a note on one line and of bounded length, so that what a chat writes cannot pass
/// for a heading, a second entry or a resolution.
fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MOST_FIELD { line } else { format!("{}…", line.chars().take(MOST_FIELD).collect::<String>().trim_end()) }
}

/// The date of a day counted from 1970, as 2026-12-16.
fn date(days: u64) -> String {
    let z = days as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

/// A note for the developers: what the agent is told of it, and the entry when it is taken.
fn note(state: &mut State, now: u64, reader: &Reader, words: &[String]) -> (String, Option<String>) {
    let (mut kind, mut what, mut suggestion, mut evidence) = (None::<&str>, None::<&str>, "", "");
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        let (name, value) = match word.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (word.as_str(), None),
        };
        if !["--kind", "-k", "--what", "--suggestion", "--evidence"].contains(&name) {
            return (format!("Usage: st log-improvement --kind KIND --what TEXT [--suggestion TEXT] [--evidence TEXT]\nError: Got unexpected extra argument ({word}). Put each text in quotes.\n"), None);
        }
        let Some(value) = value.or_else(|| rest.next().map(String::as_str)) else {
            return (format!("Error: Option '{name}' requires an argument.\n"), None);
        };
        match name {
            "--kind" | "-k" => kind = Some(value),
            "--what" => what = Some(value),
            "--suggestion" => suggestion = value,
            _ => evidence = value,
        }
    }
    let (Some(kind), Some(what)) = (kind, what) else {
        return (format!("Usage: st log-improvement --kind KIND --what TEXT [--suggestion TEXT] [--evidence TEXT]\nError: Missing option '{}'.\n", if kind.is_none() { "--kind" } else { "--what" }), None);
    };
    if !wording::NOTE_KINDS.contains(&kind) {
        return (format!("--kind must be one of: {}\n", wording::NOTE_KINDS.join(", ")), None);
    }
    let today = now / 86_400;
    if state.day != today {
        (state.day, state.notes) = (today, 0);
    }
    if state.notes >= NOTES_A_DAY {
        return ("Not logged: the log has taken its entries for today.\n".to_string(), None);
    }
    state.notes += 1;
    let mut entry = format!("\n### {} · {kind} · open{}\n**What happened:** {}\n", date(today), if reader.owner { "" } else { " · from a reader's chat" }, one_line(what));
    for (label, field) in [("Suggestion", suggestion), ("Evidence", evidence)] {
        if !field.is_empty() {
            entry.push_str(&format!("**{label}:** {}\n", one_line(field)));
        }
    }
    (format!("Logged ({kind}).\n"), Some(entry))
}

/// What a lookup is answered with: the library's text, if every work it drew on may be given.
fn lookup(reader: &Reader, words: &[String], library: &dyn Library) -> String {
    let found = library.agent_lookup(words, &left_out(reader, library));
    if found.works.iter().any(|(_, marks)| !marks.for_agent_of(reader)) {
        return "Error: Nothing in this library answers that lookup.\n".to_string();
    }
    if found.text.chars().count() <= MOST_TEXT {
        return found.text;
    }
    format!("{}\n\n[Cut short at {MOST_TEXT} characters. Ask for less at a time: a smaller division, fewer results, or `read` with -m.]\n", found.text.chars().take(MOST_TEXT).collect::<String>())
}

pub fn step(mut state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(request) = msg;
    let answer = match request.op {
        BriefingOp::Brief { settings } => Briefed::Told(told(&request.reader, &settings, library)),
        BriefingOp::Lookup { lookup: number, command } => {
            let words = words(&command);
            let (text, note) = match words.first().map(String::as_str) {
                Some("log-improvement") => note(&mut state, request.now, &request.reader, &words[1..]),
                _ => (lookup(&request.reader, &words, library), None),
            };
            Briefed::Found { lookup: number, text, note }
        }
    };
    (state, vec![Out::RequestsReply(BriefingReply { id: request.id, chat: request.chat, answer })])
}
