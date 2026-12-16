// A passage for the side panel: a division of a work with its text, the way down to it and
// what is before and after it; and a whole work as its outline. Ported from the original's
// `st/render.py` (the text) and the passage address of `theo/routes/library.py`.

use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;
use shared::{Division, PageFound, PassagePage, PlaceNamed};

use crate::catalog::Catalog;
use crate::index::{self, Node};
use crate::{cite, finding};

/// A passage of more words than this is not shown whole.
pub const MOST_WORDS: usize = 6000;

/// 12345 as "12,345".
pub fn thousands(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A text without its page markers, and without the gaps they leave.
fn clean(text: &str) -> String {
    index::strip_markers(text).replace("\n\n\n\n", "\n\n")
}

/// A division as Markdown: everything under it if that fits in `most` words; otherwise its own
/// text and the list of the divisions under it. `at` is text that must be shown (the start of
/// what a search found): when it lies beyond the first `most` words of a long text, the text
/// shown starts a little before it.
pub fn markdown(db: &Connection, n: &Node, most: usize, at: Option<&str>) -> String {
    let mut out: Vec<String> = Vec::new();
    if n.words as usize <= most {
        for r in index::all(db, "SELECT * FROM nodes WHERE (id = ?1 OR (id > ?2 AND id < ?3)) ORDER BY seq", [n.id.clone(), format!("{}.", n.id), format!("{}/", n.id)], Node::read) {
            if r.id != n.id {
                let depth = (r.depth - n.depth + 1).clamp(0, 5) as usize;
                out.push(format!("\n{} {}  (`{}`)\n", "#".repeat(depth + 1), r.heading, r.id));
            }
            if !r.text.is_empty() {
                out.push(clean(&r.text).trim().to_string());
            }
        }
        return out.join("\n");
    }
    out.extend(own_text(&n.text, most, at));
    let kids = index::children(db, &n.id);
    if !kids.is_empty() {
        out.push(format!("\n[{} words in all — too long to show whole. Read a child:]", thousands(n.words)));
        out.extend(kids.iter().map(|c| format!("- `{}` {} ({}w)", c.id, c.heading, thousands(c.words))));
    }
    out.join("\n")
}

/// A division's own text, cut to `most` words.
fn own_text(own: &str, most: usize, at: Option<&str>) -> Vec<String> {
    let words: Vec<&str> = own.split_whitespace().collect();
    let continues = format!("\n[own text continues: {} words in all; use --max-words to read more]", thousands(words.len() as i64));
    match at {
        Some(at) if !at.is_empty() && words.len() > most => own_text_at(own, at, most, continues),
        _ if words.len() > most => vec![format!("{} …", clean(&words[..most].join(" "))), continues],
        _ if own.is_empty() => Vec::new(),
        _ => vec![clean(own).trim().to_string()],
    }
}

/// `most` words of a long text, with its paragraphs, so that `at` is shown.
fn own_text_at(own: &str, at: &str, most: usize, continues: String) -> Vec<String> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S+").unwrap());
    let plain = clean(own);
    let spans: Vec<(usize, usize)> = WORD.find_iter(&plain).map(|m| (m.start(), m.end())).collect();
    if spans.is_empty() {
        return vec![continues];
    }
    // The word to start from: the first, when `at` falls in the first `most` words; else a little before it.
    let sought: String = at.chars().take(80).collect();
    let start = match plain.find(sought.trim()) {
        None => 0,
        Some(i) => {
            let (w, before) = (plain[..i].split_whitespace().count(), 150.min(most / 4));
            if w + before < most { 0 } else { w.saturating_sub(before) }
        }
    }.min(spans.len() - 1);
    let end = spans.len().min(start + most);
    let mut out = Vec::new();
    if start > 0 {
        out.push(format!("[starts partway through, {} words in, before the passage found]\n", thousands(start as i64)));
    }
    // From the start of its paragraph.
    let paragraph = if start > 0 { plain[..spans[start].0].rfind("\n\n") } else { None };
    let begin = paragraph.map_or(spans[start].0, |at| at + 2);
    out.push(format!("{}{} …", if start > 0 && paragraph.is_none() { "… " } else { "" }, plain[begin..spans[end - 1].1].trim()));
    out.push(continues);
    out
}

fn named(n: &Node) -> PlaceNamed {
    PlaceNamed { id: n.id.clone(), heading: n.heading.clone() }
}

fn divisions(kids: &[Node]) -> Vec<Division> {
    kids.iter().map(|c| Division { id: c.id.clone(), heading: c.heading.clone(), words: c.words.max(0) as u32 }).collect()
}

/// A division of a work for the side panel, or a whole work as its outline.
pub fn page(db: &Connection, catalog: &Catalog, place: &str, piece: Option<u32>) -> Option<PageFound> {
    let Some(n) = index::node(db, place) else { return whole_work(db, catalog, place) };
    let mut path: Vec<PlaceNamed> = index::ancestors(db, place).iter().map(named).collect();
    let w = index::work(db, &n.work);
    if let Some(w) = w.as_ref().filter(|w| path.first().is_some_and(|top| top.id != w.id)) {
        path.insert(0, PlaceNamed { id: w.id.clone(), heading: w.title.clone() }); // the work itself, whose page lists its contents
    }
    let siblings = index::children(db, &n.parent);
    let i = siblings.iter().position(|s| s.id == place);
    let at = piece.and_then(|p| finding::piece_start(db, place, p));
    Some(PageFound {
        page: PassagePage {
            id: place.to_string(),
            heading: n.heading.clone(),
            path,
            citation: cite::cite(db, catalog, place, None),
            source: cite::source_line(db, catalog, place).unwrap_or_default(),
            words: n.words.max(0) as u32,
            markdown: markdown(db, &n, MOST_WORDS, at.as_deref()),
            children: divisions(&index::children(db, place)),
            previous: i.filter(|i| *i > 0).map(|i| named(&siblings[i - 1])),
            next: i.and_then(|i| siblings.get(i + 1)).map(named),
            whole_work: false,
        },
        marks: catalog.marks(&n.work),
        work: n.work,
    })
}

/// A whole work: its outline.
fn whole_work(db: &Connection, catalog: &Catalog, place: &str) -> Option<PageFound> {
    let w = index::work(db, place)?;
    let kids = index::children(db, place);
    let lines: Vec<String> = kids.iter().map(|c| format!("- `{}` {} ({}w)", c.id, c.heading, thousands(c.words))).collect();
    Some(PageFound {
        page: PassagePage {
            id: place.to_string(),
            heading: w.title.clone(),
            path: vec![PlaceNamed { id: place.to_string(), heading: w.title.clone() }],
            citation: format!("{}, {} ({})", w.author, w.title, w.year_known.map_or("None".to_string(), |y| y.to_string())),
            source: w.title.clone(),
            words: kids.iter().map(|c| c.words.max(0) as u32).sum(),
            markdown: format!("*{}*\n\n{}", w.tradition, lines.join("\n")),
            children: divisions(&kids),
            previous: None,
            next: None,
            whole_work: true,
        },
        marks: catalog.marks(&w.id),
        work: w.id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_shown_from_a_little_before_what_was_found() {
        let own = format!("{}\n\nHere the sought words begin. {}", "first ".repeat(500), "after ".repeat(500));
        let shown = own_text(&own, 100, Some("Here the sought words begin."));
        assert!(shown[0].starts_with("[starts partway through, 475 words in"), "{}", shown[0]);
        assert!(shown[1].starts_with("… first first") && shown[1].contains("Here the sought words begin.") && shown[1].ends_with(" …"), "{}", shown[1]);
        assert_eq!(shown[2], "\n[own text continues: 1,005 words in all; use --max-words to read more]");
        let cut = own_text(&own, 100, None);
        assert!(cut[0].ends_with("first …") && cut.len() == 2);
        assert_eq!(own_text("A short text.\n", 100, Some("x")), ["A short text."]);
        assert_eq!(thousands(1234567), "1,234,567");
    }
}
