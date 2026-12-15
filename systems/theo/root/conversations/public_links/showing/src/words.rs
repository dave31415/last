// The words of a public page: links into the app made plain, each picture as a line saying what
// it shows, the page's short description, and dates written out.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use shared::{pictures_and_words, Library, PictureKind, TimelineEvent, DAY};

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// "15 December 2026" for a time in seconds since 1970, UTC.
pub fn long_date(seconds: u64) -> String {
    let z = seconds / DAY + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{} {} {}", doy - (153 * mp + 2) / 5 + 1, MONTHS[month as usize - 1], yoe + era * 400 + u64::from(month <= 2))
}

/// Links into the app's side panel, `[words](#place)`, become their words: a visitor cannot open the library.
pub fn plain_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('[') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match inner_link(&rest[1..]) {
            Some((label, len)) => {
                out.push_str(&label);
                rest = &rest[1 + len..];
            }
            None => {
                out.push('[');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// If `after` (what follows a `[`) is the rest of a link into the app: its words, and how long it is.
fn inner_link(after: &str) -> Option<(String, usize)> {
    let mut label = String::new();
    let mut chars = after.char_indices();
    let close = loop {
        match chars.next()? {
            (_, '\\') => label.push(chars.next()?.1),
            (i, ']') => break i,
            (_, c) => label.push(c),
        }
    };
    let target = after[close + 1..].strip_prefix("(#")?;
    Some((label, close + 3 + target.find(')')? + 1))
}

/// A line "key: value": the key trimmed and in lower case, and the value as written. A line with
/// no colon is all key.
fn keyed(line: &str) -> (String, &str) {
    let (key, value) = line.split_once(':').unwrap_or((line, ""));
    (key.trim().to_lowercase(), value)
}

fn listed(value: &str) -> Vec<String> {
    value.replace("->", ",").replace('→', ",").split(',').map(str::trim).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// Each word with a capital first letter and the rest small.
fn titled(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for c in text.chars() {
        if c.is_alphabetic() {
            if inside { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
        } else {
            out.push(c);
        }
        inside = c.is_alphabetic();
    }
    out
}

/// A name without the number the library ends it with: "antioch-1" is "antioch", "abraham_58" is "abraham".
fn unnumbered(name: &str, before: char) -> &str {
    match name.rsplit_once(before) {
        Some((head, digits)) if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) => head,
        _ => name,
    }
}

/// "antioch-1" is "Antioch", "red-sea" is "Red Sea": the library's names for places are their names.
fn place_name(name: &str) -> String {
    let words: Vec<String> = unnumbered(name.trim(), '-').split('-').map(|w| {
        let mut letters = w.chars();
        letters.next().map(|first| first.to_uppercase().chain(letters.flat_map(char::to_lowercase)).collect()).unwrap_or_default()
    }).collect();
    words.join(" ")
}

fn map_in_words(text: &str) -> String {
    let (mut title, mut lines) = (String::new(), Vec::new());
    for line in text.lines() {
        let (key, value) = keyed(line);
        let marker = ["star", "square", "triangle", "diamond"].iter().any(|m| key.strip_prefix(m).is_some_and(|rest| !rest.strip_prefix('s').unwrap_or(rest).starts_with(|c: char| c.is_alphanumeric() || c == '_')));
        if key == "title" {
            title = value.trim().to_string();
        } else if ["route", "places", "place"].contains(&key.as_str()) || marker {
            let names: Vec<String> = listed(value).iter().map(|n| place_name(n)).collect();
            lines.push(names.join(if key == "route" { " → " } else { ", " }));
        } else if key == "passage" {
            lines.push(format!("places named in {}", value.trim()));
        }
    }
    lines.retain(|l| !l.is_empty());
    let (what, colon) = (lines.join("; "), if title.is_empty() { "" } else { ": " });
    let what = if what.is_empty() { what } else { format!(" ({what})") };
    format!("*Map{colon}{title}{what}. Shown as a map in Theo.*\n")
}

fn family_in_words(text: &str) -> String {
    let value = |wanted: &str| text.lines().map(keyed).filter(|(key, _)| key == wanted).map(|(_, v)| v.trim()).last().filter(|v| !v.is_empty());
    let root = value("root").unwrap_or(text.trim());
    let title = match value("title") {
        Some(title) => title.to_string(),
        None => format!("{}'s family", titled(&unnumbered(root, '_').replace(['_', '-'], " "))),
    };
    format!("*Family tree: {title}. Shown as a family tree in Theo.*\n")
}

/// -1491 is "1491 BC"; 30 is "30", or "AD 30" with `era`; "c. " first when `about`.
fn year(year: i32, about: bool, era: bool) -> String {
    let c = if about { "c. " } else { "" };
    if year < 0 { format!("{c}{} BC", -year) } else if era { format!("{c}AD {year}") } else { format!("{c}{year}") }
}

/// An event's date in words: "c. 1491 BC", "1055–1015 BC", "4 BC – AD 30", "AD 70", "1643–1653".
fn date(e: &TimelineEvent, y: i32) -> String {
    let era = e.end_year.unwrap_or(y) < 1000 && y > 0;
    let c = if e.about { "c. " } else { "" };
    match e.end_year {
        None => year(y, e.about, era),
        Some(z) if y < 0 && z < 0 => format!("{c}{}–{} BC", -y, -z),
        Some(z) if y < 0 => format!("{} – {}", year(y, e.about, false), year(z, false, true)),
        Some(z) => format!("{c}{}{y}–{z}", if era { "AD " } else { "" }),
    }
}

/// A timeline as a line naming it and, when the library is at hand, a list of its events with their dates.
fn timeline_in_words(text: &str, library: Option<&dyn Library>) -> String {
    const KEYS: [&str; 8] = ["title", "event", "events", "period", "periods", "range", "years", "passage"];
    let keys: Vec<(String, &str)> = text.lines().map(|l| keyed(l.trim())).filter(|(key, _)| KEYS.contains(&key.as_str())).collect();
    let value = |wanted: &str| keys.iter().filter(|(key, _)| key.trim_end_matches('s') == wanted).map(|(_, v)| v.trim()).last().filter(|v| !v.is_empty());
    let passage = value("passage").unwrap_or(if keys.is_empty() { text.trim() } else { "" });
    let title = match value("title") {
        Some(title) => title.to_string(),
        None if !passage.is_empty() => format!("Events in {passage}"),
        None => String::new(),
    };
    let head = format!("*Timeline{}{title}. Shown as a timeline in Theo.*\n", if title.is_empty() { "" } else { ": " });
    let found = match library {
        None => Vec::new(),
        Some(library) if !passage.is_empty() => library.understand(passage).map(|r| library.timeline(&[], &[], Some(&r), "")).unwrap_or_default(),
        Some(library) => {
            let named: Vec<String> = value("event").unwrap_or("").split(',').map(str::trim).filter(|n| !n.is_empty()).map(str::to_string).collect();
            if named.is_empty() { Vec::new() } else { library.timeline(&named, &[], None, "") }
        }
    };
    // As drawn: in the order of history, and only what has a date.
    let mut dated: Vec<(i32, &TimelineEvent)> = found.iter().filter_map(|e| e.year.map(|y| (y, e))).collect();
    dated.sort_by_key(|(y, _)| *y);
    if dated.is_empty() {
        return head;
    }
    let list: String = dated.iter().map(|(y, e)| format!("- {}, {}\n", e.title, date(e, *y))).collect();
    format!("{head}\n{list}")
}

/// A map, family tree or timeline, which the app draws, as a line saying what it shows.
pub fn picture_in_words(kind: PictureKind, text: &str, library: Option<&dyn Library>) -> String {
    match kind {
        PictureKind::Map => map_in_words(text),
        PictureKind::Family => family_in_words(text),
        PictureKind::Timeline => timeline_in_words(text, library),
    }
}

/// The start of an answer in plain words, for a link preview: at most 200 characters, cut at a word.
pub fn description(answer: &str) -> String {
    let plain: String = pictures_and_words(&plain_links(answer)).into_iter().map(|part| match part {
        Err(words) => words,
        Ok((kind, text)) => picture_in_words(kind, &text, None),
    }).collect();
    // Without the marks of Markdown, and without where a link into the app pointed.
    let mut bare = String::with_capacity(plain.len());
    let mut rest = plain.as_str();
    while let Some(c) = rest.chars().next() {
        match rest.strip_prefix("(#").and_then(|inside| inside.find(')').map(|end| &inside[end + 1..])) {
            Some(after) => rest = after,
            None => {
                if !"#*_`>[]".contains(c) {
                    bare.push(c);
                }
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    let text = bare.split_whitespace().collect::<Vec<&str>>().join(" ");
    if text.chars().count() <= 200 {
        return text;
    }
    let cut: String = text.chars().take(200).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head))
}
