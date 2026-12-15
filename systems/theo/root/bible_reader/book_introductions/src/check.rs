//! Checking an introduction: its parts, and that every verse range it gives in Structure and
//! Key passages is a real passage of the book. Also turning those ranges into links.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

fn line_starts(text: &str) -> impl Iterator<Item = usize> + '_ {
    core::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1))
}

/// The introduction's parts by label, lower case ("structure", "key passages"): where the text
/// after each label starts and ends. A label is bold or italic at the start of a line.
fn parts(text: &str) -> Vec<(String, usize, usize)> {
    let mut marks: Vec<(String, usize, usize)> = Vec::new();
    for at in line_starts(text) {
        if marks.last().is_some_and(|m| at < m.2) {
            continue;
        }
        let body = text[at..].trim_start();
        let open = if body.starts_with("**") { 2 } else if body.starts_with('*') { 1 } else { continue };
        let inner = &body[open..];
        let Some(n) = inner.find('*').filter(|&n| n > 0) else { continue };
        let label = &inner[..n];
        let label = label.strip_suffix(['.', ':']).filter(|l| !l.is_empty()).unwrap_or(label);
        let close = if inner[n..].starts_with("**") { 2 } else { 1 };
        marks.push((label.trim().to_lowercase(), at, text.len() - inner.len() + n + close));
    }
    (0..marks.len()).map(|i| (marks[i].0.clone(), marks[i].2, marks.get(i + 1).map_or(text.len(), |m| m.1))).collect()
}

fn part(parts: &[(String, usize, usize)], label: &str) -> Option<(usize, usize)> {
    parts.iter().rev().find(|p| p.0 == label).map(|p| (p.1, p.2))
}

/// How much of the start of `s` is a number or chapter:verse ("18", "3:20"); 0 if none.
fn number(s: &str) -> usize {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let n = digits(s);
    let m = if n > 0 && s[n..].starts_with(':') { digits(&s[n + 1..]) } else { 0 };
    if m > 0 { n + 1 + m } else { n }
}

/// How much of the start of `s` is a verse range as the introductions give them:
/// "1:18–3:20", "8:28–39", "1–11", "119". 0 if none.
fn range(s: &str) -> usize {
    let n = number(s);
    let rest = s[n..].trim_start();
    let dash = if rest.starts_with('–') { '–'.len_utf8() } else if rest.starts_with('-') { 1 } else { return n };
    let after = rest[dash..].trim_start();
    match number(after) {
        0 => n,
        m if n > 0 => s.len() - after.len() + m,
        _ => 0,
    }
}

/// Where the ranges of the Structure's list stand: "- 1:1–17 · Greeting", one per line.
fn structure_spans(text: &str, (from, to): (usize, usize)) -> Vec<(usize, usize)> {
    let body = &text[from..to];
    let mut out: Vec<(usize, usize)> = Vec::new();
    for at in line_starts(body) {
        let t = body[at..].trim_start();
        if out.last().is_some_and(|s| from + at < s.1) || !t.starts_with(['-', '*']) {
            continue;
        }
        let t = t[1..].trim_start();
        let n = range(t);
        if n > 0 && t[n..].trim_start().starts_with('·') {
            let start = to - t.len();
            out.push((start, start + n));
        }
    }
    out
}

/// Where the ranges of Key passages stand: "1:16–17 (the gospel) · 3:21–26 (…)".
fn key_spans(text: &str, (from, to): (usize, usize)) -> Vec<(usize, usize)> {
    let body = &text[from..to];
    let mut out = Vec::new();
    let mut i = 0;
    while i < body.len() {
        let rest = &body[i..];
        let skip = rest.chars().next().map_or(1, char::len_utf8);
        let t = if rest.starts_with('·') { &rest[skip..] } else { rest };
        if t.len() == rest.len() && i > 0 && body.as_bytes()[i - 1] != b'\n' {
            i += skip;
            continue;
        }
        let t = t.trim_start();
        let n = range(t);
        let gap = &t[n..];
        let next = gap.trim_start();
        if n > 0 && (next.is_empty() || next.starts_with(['(', '·']) || gap[..gap.len() - next.len()].contains('\n')) {
            out.push((to - t.len(), to - t.len() + n));
            i = body.len() - t.len() + n;
        } else {
            i += skip;
        }
    }
    out
}

fn spans(text: &str) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
    let parts = parts(text);
    (part(&parts, "structure").map_or(Vec::new(), |p| structure_spans(text, p)), part(&parts, "key passages").map_or(Vec::new(), |p| key_spans(text, p)))
}

/// The verse ranges given in Structure and Key passages, as written.
pub fn ranges(text: &str) -> Vec<&str> {
    let (structure, key) = spans(text);
    structure.into_iter().chain(key).map(|(a, b)| &text[a..b]).collect()
}

/// The range as a reference: "Romans 1:18–3:20". In a book of one chapter "5–16" is verses.
fn reference(rng: &str, title: &str, one_chapter: bool) -> String {
    if one_chapter && !rng.contains(':') { format!("{title} 1:{rng}") } else { format!("{title} {rng}") }
}

/// Whether "1:18–3:20" (or "1–11") is a passage of a book. `verses[i]`: the verses in chapter i+1.
pub fn in_book(rng: &str, verses: &[u32]) -> bool {
    let rng = if verses.len() == 1 && !rng.contains(':') { format!("1:{rng}") } else { rng.to_string() };
    let mut numbers = [None; 4]; // chapter or verse, verse, then the same after the dash
    for (i, half) in rng.split(['–', '-']).enumerate() {
        for (j, n) in half.split(':').enumerate() {
            match (n.trim().parse::<u32>(), i < 2 && j < 2) {
                (Ok(n), true) => numbers[i * 2 + j] = Some(n),
                _ => return false,
            }
        }
    }
    let [Some(a), b, c, d] = numbers else { return false };
    let or = |c: Option<u32>, other: u32| c.filter(|&c| c != 0).unwrap_or(other);
    let (ch1, v1, ch2, v2) = match (b, c, d) {
        (None, _, _) => (a, None, or(c, a), None), // whole chapters
        (Some(b), Some(c), Some(d)) => (a, Some(b), c, Some(d)),
        (Some(b), _, _) => (a, Some(b), a, Some(or(c, b))),
    };
    let within = |ch: u32, v: Option<u32>| v.is_none_or(|v| 1 <= v && v <= verses[ch as usize - 1]);
    1 <= ch1 && ch1 <= ch2 && ch2 as usize <= verses.len() && within(ch1, v1) && within(ch2, v2) && (ch1, v1.unwrap_or(0)) <= (ch2, v2.unwrap_or(999))
}

/// What is wrong with an introduction: a missing part, or a range not in the book. Empty if nothing.
pub fn check(text: &str, title: &str, verses: &[u32]) -> Vec<String> {
    let parts = parts(text);
    let mut problems: Vec<String> = ["structure", "key passages"].iter().filter(|p| part(&parts, p).is_none()).map(|p| format!("No {p} part.")).collect();
    if part(&parts, "structure").is_some() && spans(text).0.len() < 3 {
        problems.push("The Structure has fewer than three divisions with verses.".to_string());
    }
    problems.extend(ranges(text).into_iter().filter(|r| !in_book(r, verses)).map(|r| format!("{title} {r} isn't in the book.")));
    problems
}

/// The introduction with its Structure and Key passages ranges as links that open the reader
/// there: `[8:1–17](#read:Romans%208%3A1%E2%80%9317)`.
pub fn linked(text: &str, title: &str, one_chapter: bool) -> String {
    let (structure, key) = spans(text);
    let mut all: Vec<(usize, usize)> = structure.into_iter().chain(key).collect();
    all.sort();
    let mut out = text.to_string();
    for (a, b) in all.into_iter().rev() {
        let rng = &text[a..b];
        let place: String = reference(rng, title, one_chapter).bytes().map(|c| if c.is_ascii_alphanumeric() || b"_.-~/".contains(&c) { (c as char).to_string() } else { format!("%{c:02X}") }).collect();
        out.replace_range(a..b, &format!("[{rng}](#read:{place})"));
    }
    out
}
