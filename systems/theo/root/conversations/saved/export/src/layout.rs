// Laying out the document: Markdown made only from a conversation the record gave.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use shared::{Conversation, PassageRead, Turn, DAY};

/// The settings line names only these: fixed choices, nothing about the reader.
const SHOWN: [&str; 2] = ["Answers centre on", "Bible"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// The blocks the app draws: what a fence is called, and what the document calls it.
const PICTURES: [(&str, &str); 3] = [("map", "Map"), ("family", "Family tree"), ("timeline", "Timeline")];

/// (year, month, day) of a time in seconds since 1970, UTC.
fn date(seconds: u64) -> (u64, u64, u64) {
    let z = seconds / DAY + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1)
}

fn squeeze(mut text: String) -> String {
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    text
}

/// A title from a question: on one line, cut at a word with "…" if longer than `limit`.
fn short_title(question: &str, limit: usize) -> String {
    let q = question.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = q.chars();
    let q: String = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
    if q.chars().count() <= limit {
        return q;
    }
    let cut: String = q.chars().take(limit + 1).collect();
    let mut words: Vec<&str> = cut.split(' ').collect();
    words.pop();
    let kept = if words.is_empty() { q.chars().take(limit).collect() } else { words.join(" ") };
    format!("{}…", kept.trim_end_matches([',', ';', ':', '.', '-', '—']))
}

/// `Theo - <title> - YYYY-MM-DD.<ext>`: the title cut to 60 characters, without characters a file
/// name can't have. No ending when `ext` is none.
pub fn filename(title: &str, now: u64, ext: Option<&str>) -> String {
    let clean: String = title.chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c)).collect();
    let mut t = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 60 {
        let head: String = t.chars().take(61).collect();
        t = match head.rsplit_once(' ') {
            Some((before, _)) => before.to_string(),
            None => head.chars().take(60).collect(),
        };
    }
    let t = t.trim_matches([' ', '.']);
    let (y, m, d) = date(now);
    let ext = ext.map_or(String::new(), |e| format!(".{e}"));
    format!("Theo - {} - {y:04}-{m:02}-{d:02}{ext}", if t.is_empty() { "Conversation" } else { t })
}

/// A Markdown link starting at `start`: its text, where it points, and where it ends.
fn link(c: &[char], start: usize) -> Option<(String, String, usize)> {
    let (mut text, mut href, mut i) = (String::new(), String::new(), start + 1);
    loop {
        match *c.get(i)? {
            ']' => break,
            '\\' => text.push(*c.get(i + 1)?),
            ch => text.push(ch),
        }
        i += if c[i] == '\\' { 2 } else { 1 };
    }
    if c.get(i + 1) != Some(&'(') {
        return None;
    }
    i += 2;
    while *c.get(i)? != ')' {
        if c[i].is_whitespace() {
            return None;
        }
        href.push(c[i]);
        i += 1;
    }
    Some((text, href, i + 1))
}

/// Links into the app as plain text, a passage keeping its short citation in brackets unless its
/// text already carries it. Links to other sites are kept.
fn plain_links(markdown: &str, read: &[PassageRead]) -> String {
    let c: Vec<char> = markdown.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < c.len() {
        let found = if c[i] == '[' { link(&c, i) } else { None };
        let Some((text, href, end)) = found else {
            out.push(c[i]);
            i += 1;
            continue;
        };
        if href.starts_with("http://") || href.starts_with("https://") {
            out.extend(&c[i..end]);
        } else {
            let place = href.strip_prefix("#node:").or_else(|| href.strip_prefix("#user-content-node:"));
            let cite = place.and_then(|p| read.iter().find(|r| r.place == p)).map(|r| r.citation.as_str());
            match cite {
                Some(cite) if !cite.is_empty() && Some(cite) != place && !text.contains(cite) => out.push_str(&format!("{text} [{cite}]")),
                _ => out.push_str(&text),
            }
        }
        i = end;
    }
    out
}

/// What follows two to four `#` at the start of a line.
fn after_hashes(line: &str) -> Option<&str> {
    let n = line.bytes().take_while(|b| *b == b'#').count();
    (2..=4).contains(&n).then(|| &line[n..])
}

fn bullet(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let numbered = t.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = t.strip_prefix(['-', '*']).or_else(|| numbered.strip_prefix('.').filter(|_| numbered.len() < t.len()))?;
    (rest.starts_with(char::is_whitespace) && !rest.trim().is_empty()).then(|| rest.trim())
}

/// The answer without its Sources section, and that section's bullets.
fn take_sources(answer: &str) -> (String, Vec<String>) {
    let (mut keep, mut sources): (Vec<&str>, Vec<String>) = (Vec::new(), Vec::new());
    let (mut in_sources, mut in_fence) = (false, false);
    for line in answer.split('\n') {
        in_fence ^= line.starts_with("```");
        let low = line.trim().to_lowercase();
        if !in_fence && (["**sources**", "**sources:**", "**sources**:", "**sources:**:"].contains(&low.as_str()) || after_hashes(&low) == Some(" sources")) {
            in_sources = true;
            continue;
        }
        let beyond = low.starts_with("**beyond your library") || after_hashes(&low).is_some_and(|r| r.starts_with(" beyond your library"));
        in_sources &= !(beyond || line.starts_with('#'));
        if !in_sources {
            keep.push(line);
        } else if let Some(b) = bullet(line) {
            sources.push(b.to_string());
        } else if let (false, Some(last)) = (line.trim().is_empty(), sources.last_mut()) {
            *last = format!("{last} {}", line.trim()); // a bullet's continuation line
        }
    }
    (squeeze(keep.join("\n")).trim().to_string(), sources)
}

/// How many `#` begin this heading line, if it is one.
fn heading(line: &str) -> Option<usize> {
    let n = line.bytes().take_while(|b| *b == b'#').count();
    ((1..=6).contains(&n) && line[n..].starts_with(' ')).then_some(n)
}

/// The answer's own headings below the document's: the highest becomes `top`.
fn demote(markdown: &str, top: usize) -> String {
    let mut fence = false;
    let outside = |line: &&str| {
        fence ^= line.starts_with("```");
        !fence && !line.starts_with("```")
    };
    let Some(by) = markdown.split('\n').filter(outside).filter_map(heading).min().filter(|m| *m < top).map(|m| top - m) else { return markdown.to_string() };
    let mut fence = false;
    let lines = markdown.split('\n').map(|line| {
        fence ^= line.starts_with("```");
        match heading(line).filter(|_| !fence && !line.starts_with("```")) {
            Some(n) => format!("{}{}", "#".repeat((n + by).min(6)), &line[n..]),
            None => line.to_string(),
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The maps, family trees and timelines the app draws, each as a line saying what it shows.
fn pictures_as_text(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let (mut out, mut i): (Vec<String>, usize) = (Vec::new(), 0);
    while i < lines.len() {
        let kind = PICTURES.iter().find(|(fence, _)| lines[i].trim_end().strip_prefix("```") == Some(*fence));
        let close = lines[i + 1..].iter().position(|l| l.trim_end() == "```");
        let (Some((_, label)), Some(n)) = (kind, close) else {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        };
        let titled = |l: &&str| l.split_once(':').filter(|(k, v)| k.trim().eq_ignore_ascii_case("title") && !v.trim().is_empty()).map(|(_, v)| format!(": {}", v.trim()));
        let title = lines[i + 1..i + 1 + n].iter().find_map(titled).unwrap_or_default();
        out.push(format!("*{label}{title}. Shown as a {} in Theo.*", label.to_lowercase()));
        i += n + 2;
    }
    squeeze(out.join("\n"))
}

fn question_heading(out: &mut Vec<String>, question: &str, level: &str) {
    let q = question.split_whitespace().collect::<Vec<_>>().join(" ");
    if question.trim().contains('\n') || q.chars().count() > 120 {
        out.push(format!("{level} {}\n\n> {}", short_title(question, 80), question.trim().replace('\n', "\n> ")));
    } else {
        out.push(format!("{level} {q}"));
    }
    out.push(String::new());
}

fn list(out: &mut Vec<String>, heading: &str, items: &[String], numbered: bool) {
    if !items.is_empty() {
        out.push(format!("## {heading}\n"));
        out.extend(items.iter().enumerate().map(|(i, s)| if numbered { format!("{}. {s}", i + 1) } else { format!("- {s}") }));
        out.push(String::new());
    }
}

/// (file name, Markdown) for the answer to `question` (its latest asking; the last answer if none
/// is named), or for the whole conversation it is in. None if that question has no answer here.
/// `extended`: that answer's go-deeper version, where it has one. `pictures`: keep the map, family
/// and timeline blocks for the page to draw.
pub fn export(c: &Conversation, question: Option<&str>, whole: bool, extended: bool, pictures: bool, now: u64, ext: Option<&str>, site: &str) -> Option<(String, String)> {
    let i = match question {
        Some(q) => c.turns.iter().rposition(|t| t.question == q.trim())?,
        None => c.turns.len().checked_sub(1)?,
    };
    let chosen: &[Turn] = if whole { &c.turns } else { core::slice::from_ref(&c.turns[i]) };
    let (first, last) = (chosen.first()?, chosen.last()?);
    let title = if !whole {
        short_title(&first.question, 80)
    } else if c.title.trim().is_empty() {
        short_title(&first.question, 50)
    } else {
        c.title.clone()
    };
    let setting = |name: &str| last.settings.0.iter().find(|(n, v)| n == name && !v.is_empty()).map(|(_, v)| v.as_str());
    let (y, m, d) = date(last.asked_at);
    // The site's address without its scheme, as the original writes it: "From Theo (theo.example), 10 December 2026."
    let host = site.strip_prefix("https://").or_else(|| site.strip_prefix("http://")).unwrap_or(site).trim_end_matches('/');
    let at = if host.is_empty() { String::new() } else { format!("({host}), ") };
    let mut line = format!("*From Theo {at}{d} {} {y}.", MONTHS[(m as usize - 1) % 12]);
    for name in SHOWN {
        if let Some(value) = setting(name) {
            line.push_str(&format!(" {name}: {value}."));
        }
    }
    let mut out: Vec<String> = Vec::new();
    if whole {
        out.push(format!("# {title}\n"));
    } else {
        question_heading(&mut out, &first.question, "#");
    }
    out.push(format!("{line}*\n"));
    let read: Vec<PassageRead> = chosen.iter().flat_map(|t| t.read.iter().cloned()).collect();
    let (mut sources, mut passages): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let (mut maps, mut families) = (false, false);
    for t in chosen {
        // Go deeper's version only of the answer asked for (any asking of its question), as the original.
        let this = t.question == c.turns[i].question;
        let answer = t.extended.as_ref().filter(|_| extended && this).unwrap_or(&t.answer);
        maps |= answer.contains("```map");
        families |= answer.contains("```family");
        let (mut body, cited) = take_sources(&plain_links(answer, &read));
        if !pictures {
            body = pictures_as_text(&body);
        }
        if whole {
            question_heading(&mut out, &t.question, "##");
        }
        out.push(format!("{}\n", demote(&body, if whole { 3 } else { 2 }).trim()));
        for s in cited {
            if !sources.contains(&s) {
                sources.push(s);
            }
        }
        for p in &t.read {
            if !p.citation.is_empty() && !passages.contains(&p.citation) {
                passages.push(p.citation.clone());
            }
        }
    }
    passages.retain(|p| !sources.contains(p)); // those cited are listed once, above
    list(&mut out, "Sources", &sources, whole);
    list(&mut out, if sources.is_empty() { "Passages read" } else { "Other passages read" }, &passages, whole);
    let mut notes = "Written by Theo, an AI study tool, from its library: check the sources before relying on it.".to_string();
    if let Some(bible) = setting("Bible") {
        notes.push_str(&format!(" Quotations of Scripture are from the {bible} unless marked otherwise."));
    }
    if maps {
        notes.push_str(" Maps: OpenBible.info (CC BY 4.0).");
    }
    if families {
        notes.push_str(" Family trees: Theographic Bible Metadata (CC BY-SA 4.0).");
    }
    out.push(format!("---\n\n{notes}\n"));
    Some((filename(&title, now, ext), out.join("\n")))
}
