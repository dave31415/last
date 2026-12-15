#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use shared::{Answer, BrowseAnswer, BrowseLine, Library, LibraryLine, Reply, Sight, Work, WorksOp};

/// This part remembers nothing: every answer is read from the library afresh.
#[derive(Default)]
pub struct State;

/// Finding things is the library's job; deciding what this reader may be shown is done here.
/// Every lookup is made with the reader's own sight, and on top of that the text of a work
/// still in copyright goes to the owner alone, whatever the library handed back.
pub fn step(state: State, msg: In, library: &dyn Library) -> (State, Vec<Out>) {
    let In::Requests(request) = msg;
    let owner = request.reader.owner;
    let sight = Sight::of(owner);
    let result = match request.op {
        WorksOp::Shelves => Ok(lines(library.shelves())),
        WorksOp::Library => Ok(BrowseAnswer::Lines(by_shelf(library.shelves(), library.works(sight)))),
        WorksOp::Outline { work } => outline(library, &work, sight),
        WorksOp::Passage { place, part } => passage(library, &place, part, sight),
        WorksOp::GlossaryTerms => Ok(lines(library.glossary_terms(sight))),
        WorksOp::GlossaryEntry { term } => {
            let works = library.works(sight);
            let mut found = library.glossary_entry(&term, sight);
            found.retain(|definition| owner || !kept_from_others(&definition.place, &works));
            if found.is_empty() { Err(format!("No glossary term '{term}'")) } else { Ok(lines(found)) }
        }
    };
    (state, alloc::vec![Out::RequestsReply(Reply { id: request.id, result: result.map(Answer::Browse) })])
}

/// The outline of a work this reader may see. A work they may not see is the same to them as
/// one that does not exist.
fn outline(library: &dyn Library, work: &str, sight: Sight) -> Result<BrowseAnswer, String> {
    let found = library.outline(work, sight);
    if found.is_empty() && !library.works(sight).iter().any(|w| w.place == work) {
        return Err(no_such(work));
    }
    Ok(lines(found))
}

/// A passage for the side panel. A whole work is answered with its outline, as the original did.
fn passage(library: &dyn Library, place: &str, part: Option<u32>, sight: Sight) -> Result<BrowseAnswer, String> {
    let Some(found) = library.passage(place, part, sight) else {
        return outline(library, place, sight);
    };
    // In the original a work in copyright is not served to others at all: its passages do not
    // exist for them. So the refusal is the same sentence as for a passage that is not there.
    if !sight.owner && (found.in_copyright || kept_from_others(&found.place, &library.works(sight))) {
        return Err(no_such(place));
    }
    let mut text = format!("## {}\n*{}*\n\n{}", found.title, found.citation, found.text);
    if found.parts > 1 {
        text.push_str(&format!("\n\n*Part {} of {}*", found.part, found.parts));
    }
    Ok(BrowseAnswer::Text(text))
}

/// Is this place the text of a work still in copyright? A place inside a work begins with the
/// work's own place and a dot ("hodge.vol3.part3.ch17.s2" is in "hodge").
fn kept_from_others(place: &str, works: &[Work]) -> bool {
    works.iter().filter(|w| w.in_copyright).any(|w| {
        place == w.place || place.strip_prefix(w.place.as_str()).is_some_and(|rest| rest.starts_with('.'))
    })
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
        out.push(BrowseLine { place: shelf, title: name, detail: count });
        for work in on_it {
            let detail = match (work.author.is_empty(), work.covers.is_empty()) {
                (_, true) => work.author.clone(),
                (true, false) => work.covers.clone(),
                (false, false) => format!("{} — {}", work.author, work.covers),
            };
            out.push(BrowseLine { place: work.place.clone(), title: work.title.clone(), detail });
        }
    }
    out
}

fn lines(found: Vec<LibraryLine>) -> BrowseAnswer {
    BrowseAnswer::Lines(found.into_iter().map(|l| BrowseLine { place: l.place, title: l.title, detail: l.detail }).collect())
}

fn no_such(place: &str) -> String {
    format!("No such passage: {place}")
}
