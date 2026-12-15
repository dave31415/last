// The books on the shelves: every work by shelf, the outline of a work, a passage of it, and the
// glossary of terms.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use shared::{BrowseAnswer, BrowseLine, Library, LibraryLine, Work, WorksOp};

use crate::{line, Seen};

pub(crate) fn answer(op: WorksOp, seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    let mine = || -> Vec<Work> { library.works().into_iter().filter(|w| seen.may_see(&w.marks, &w.place)).collect() };
    // A line that comes from a work (a definition, a section) is shown only if its work is.
    let lines = |found: Vec<LibraryLine>| BrowseAnswer::Lines(found.into_iter().filter(|l| seen.may_see(&l.marks, "")).map(|l| line(l.place, l.title, l.detail)).collect());
    match op {
        WorksOp::Shelves => Ok(lines(library.shelves())),
        WorksOp::Library => Ok(BrowseAnswer::Lines(by_shelf(library.shelves(), mine()))),
        // A work this reader may not see is the same to them as one that does not exist.
        WorksOp::Outline { work } if mine().iter().any(|w| w.place == work) => Ok(lines(library.outline(&work))),
        WorksOp::Outline { work } => Err(no_such(&work)),
        WorksOp::Passage { place, part } => match library.passage(&place, part) {
            Some(found) if seen.may_see(&found.marks, &found.work) => {
                let mut text = format!("## {}\n*{}*\n\n{}", found.title, found.citation, found.text);
                if found.parts > 1 {
                    text.push_str(&format!("\n\n*Part {} of {}*", found.part, found.parts));
                }
                Ok(BrowseAnswer::Text(text))
            }
            Some(_) => Err(no_such(&place)),
            // A whole work asked for as a passage is answered with its outline.
            None if mine().iter().any(|w| w.place == place) => Ok(lines(library.outline(&place))),
            None => Err(no_such(&place)),
        },
        WorksOp::GlossaryTerms => Ok(lines(library.glossary_terms())),
        WorksOp::GlossaryEntry { term } => match lines(library.glossary_entry(&term)) {
            BrowseAnswer::Lines(found) if !found.is_empty() => Ok(BrowseAnswer::Lines(found)),
            _ => Err(format!("No glossary term '{term}'")),
        },
    }
}

/// Every work under its shelf, the shelves in the library's order. A shelf with nothing on it
/// for this reader is left out; a work on a shelf the library does not list comes last, under
/// the shelf's own name.
fn by_shelf(shelves: Vec<LibraryLine>, works: Vec<Work>) -> Vec<BrowseLine> {
    let mut order: Vec<(String, String)> = shelves.into_iter().map(|s| (s.place, s.title)).collect();
    for work in &works {
        if !order.iter().any(|(shelf, _)| *shelf == work.shelf) {
            order.push((work.shelf.clone(), work.shelf.clone()));
        }
    }
    let mut out = Vec::new();
    for (shelf, name) in order {
        let on_it: Vec<&Work> = works.iter().filter(|w| w.shelf == shelf).collect();
        if on_it.is_empty() {
            continue;
        }
        let count = if on_it.len() == 1 { String::from("1 work") } else { format!("{} works", on_it.len()) };
        out.push(line(shelf, name, count));
        for work in on_it {
            let detail = match (work.author.is_empty(), work.covers.is_empty()) {
                (_, true) => work.author.clone(),
                (true, false) => work.covers.clone(),
                (false, false) => format!("{} — {}", work.author, work.covers),
            };
            out.push(line(work.place.clone(), work.title.clone(), detail));
        }
    }
    out
}

fn no_such(place: &str) -> String {
    format!("No such passage: {place}")
}
