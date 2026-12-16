// The list of the library: every work this reader may see, by section of the shelves, an
// author's many works gathered into one entry; and the Bibles.

use alloc::string::String;
use alloc::vec::Vec;

use shared::{AuthorGroup, Library, LibraryListing, ShelfListed, WorkListed};

use crate::Seen;

/// An author with at least this many works in one section is one entry.
const GATHERED_FROM: usize = 3;
/// Where a work with no section is listed.
const NO_SECTION: &str = "other";

pub(crate) fn listing(seen: &Seen, library: &dyn Library) -> LibraryListing {
    let names: Vec<(String, String)> = library.shelves().into_iter().flat_map(|s| s.sections).collect();
    // The works come in the order of the sections, so the sections are met in that order too;
    // one with nothing on it for this reader is never met.
    let mut shelves: Vec<ShelfListed> = Vec::new();
    for found in library.works_in_full().into_iter().filter(|w| seen.may_see(&w.marks, &w.listed.id)) {
        let id = if found.section.is_empty() { String::from(NO_SECTION) } else { found.section };
        let at = shelves.iter().position(|s| s.id == id).unwrap_or_else(|| {
            let name = names.iter().find(|(section, _)| *section == id).map(|(_, name)| name.clone()).unwrap_or_else(|| capitals(&id));
            shelves.push(ShelfListed { id, name, works: Vec::new(), groups: Vec::new() });
            shelves.len() - 1
        });
        shelves[at].works.push(found.listed);
    }
    for shelf in &mut shelves {
        gather(shelf, library);
    }
    LibraryListing { shelves, bibles: library.bibles() }
}

/// An author with several works on a shelf (Calvin's 45 volumes) becomes one entry holding
/// them. Works with no author (creeds) stay as they are.
fn gather(shelf: &mut ShelfListed, library: &dyn Library) {
    let mut by_author: Vec<(String, Vec<WorkListed>)> = Vec::new();
    for work in &shelf.works {
        match by_author.iter_mut().find(|(author, _)| *author == work.author) {
            Some((_, theirs)) => theirs.push(work.clone()),
            None => by_author.push((work.author.clone(), alloc::vec![work.clone()])),
        }
    }
    shelf.groups = by_author.into_iter().filter(|(author, works)| !author.is_empty() && works.len() >= GATHERED_FROM).map(|(author, works)| {
        let books: Vec<u32> = works.iter().flat_map(|w| w.books.iter().copied()).collect();
        AuthorGroup { author, words: works.iter().map(|w| w.words).sum(), covers: (!books.is_empty()).then(|| library.books_in_words(&books)), works }
    }).collect();
    let groups = &shelf.groups;
    shelf.works.retain(|w| !groups.iter().any(|g| g.author == w.author));
}

/// A section the library has no name for is named by its id, each word with a capital.
fn capitals(id: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in id.chars() {
        if c.is_alphabetic() {
            out.extend(if inside { c.to_lowercase().collect::<Vec<_>>() } else { c.to_uppercase().collect::<Vec<_>>() });
            inside = true;
        } else {
            out.push(c);
            inside = false;
        }
    }
    out
}
