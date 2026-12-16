// What a list of the library says: the shelves, every work with its year, tradition, size and
// what it covers, the Bibles, and the glossary. Ported from the original's `st/index/query.py`
// (`works`, `work_stats`), the library address of `theo/routes/library.py` and
// `st/index/glossary.py`. Nothing here knows who is asking: whatever comes from a work carries
// its marks.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::Connection;
use shared::{BibleListed, Definition, GlossaryTerm, RelatedTerm, Shelf, WorkFound, WorkListed};

use crate::catalog::Catalog;
use crate::index::{self, number, text};
use crate::{bible, cite};

/// The order the Bibles are offered in.
const BIBLES: [&str; 12] = ["kjv", "asv", "bsb", "svv", "tr", "wlc", "rv", "geneva", "web", "sblgnt", "lxx", "lxx_en"];
/// The glossary's groups, in order.
const GROUPS: [(&str, &str); 4] = [("theology", "Theology"), ("bible", "Bible"), ("church", "Church and worship"), ("latin", "Latin and Greek terms")];

pub fn shelves(catalog: &Catalog) -> Vec<Shelf> {
    catalog.shelves.iter().map(|(id, wording)| Shelf {
        id: id.clone(),
        // A catalog written before the wording was brought across has none: the shelf's own name then.
        wording: if wording.is_empty() { id.clone() } else { wording.clone() },
        sections: catalog.categories.iter().filter(|(_, _, shelf)| shelf == id).map(|(section, name, _)| (section.clone(), name.clone())).collect(),
    }).collect()
}

pub fn bibles(catalog: &Catalog) -> Vec<BibleListed> {
    BIBLES.iter().filter_map(|id| catalog.bibles.iter().find(|(have, _)| have == id)).map(|(id, label)| BibleListed { id: id.clone(), label: label.clone(), note: catalog.bible_notes.get(id).cloned() }).collect()
}

/// Books of the Bible by number, in words: [1,2,3,4,5,6,19] is "Genesis–Joshua, Psalms" (runs
/// of books in a row).
pub fn books_in_words(books: &[u32]) -> String {
    let name = |o: u32| bible::book_at(o).map(bible::display).unwrap_or_default();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for o in books.iter().copied().collect::<BTreeSet<u32>>() {
        match runs.last_mut() {
            Some(last) if o == last.1 + 1 => last.1 = o,
            _ => runs.push((o, o)),
        }
    }
    runs.iter().map(|&(a, b)| if a == b { name(a) } else { format!("{}–{}", name(a), name(b)) }).collect::<Vec<_>>().join(", ").replace("Psalm", "Psalms")
}

/// Every work, in the order of the shelves' sections and oldest first within one.
pub fn works_in_full(db: &Connection, catalog: &Catalog) -> Vec<WorkFound> {
    let words: BTreeMap<String, i64> = index::all(db, "SELECT parent_id, SUM(total_words) AS n FROM nodes WHERE parent_id IN (SELECT id FROM works) GROUP BY parent_id", [], |r| Ok((text(r, "parent_id")?, number(r, "n")?))).into_iter().collect();
    let mut covered: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for (work, book) in index::all(db, "SELECT DISTINCT work_id, book_ord FROM passages WHERE kind='commentary'", [], |r| Ok((text(r, "work_id")?, number(r, "book_ord")? as u32))) {
        covered.entry(work).or_default().insert(book);
    }
    let sermons: BTreeMap<String, i64> = index::all(db, "SELECT work_id, COUNT(*) AS n FROM nodes WHERE level='Sermon' GROUP BY work_id", [], |r| Ok((text(r, "work_id")?, number(r, "n")?))).into_iter().collect();
    let mut rows = index::works(db);
    rows.sort_by_key(|w| catalog.rank(&w.category)); // stable: by year within a section
    rows.into_iter().map(|w| {
        let books: Vec<u32> = covered.get(&w.id).map(|b| b.iter().copied().collect()).unwrap_or_default();
        WorkFound {
            marks: catalog.marks(&w.id),
            listed: WorkListed {
                words: words.get(&w.id).copied().unwrap_or(0).max(0) as u32,
                covers: covered.contains_key(&w.id).then(|| books_in_words(&books)),
                sermons: sermons.get(&w.id).map(|n| *n as u32),
                id: w.id, author: w.author, title: w.title, year: w.year_known, tradition: w.tradition, books,
            },
            section: w.category,
        }
    }).collect()
}

pub fn glossary_groups() -> Vec<(String, String)> {
    GROUPS.iter().map(|(id, name)| (id.to_string(), name.to_string())).collect()
}

/// Every term, A to Z, each with all its definitions and where each is from.
pub fn glossary(db: &Connection, catalog: &Catalog) -> Vec<GlossaryTerm> {
    let list = |json: String| serde_json::from_str::<Vec<String>>(&json).unwrap_or_default();
    let names: BTreeMap<String, String> = index::all(db, "SELECT id, term FROM glossary", [], |r| Ok((text(r, "id")?, text(r, "term")?))).into_iter().collect();
    let mut definitions: BTreeMap<String, Vec<Definition>> = BTreeMap::new();
    let sql = "SELECT d.term_id, d.node_id, d.quote, d.page, d.ord, n.work_id, w.author, w.title FROM glossary_defs d JOIN nodes n ON n.id = d.node_id JOIN works w ON w.id = n.work_id ORDER BY d.term_id, d.ord";
    for (term, definition) in index::all(db, sql, [], |r| {
        let (place, page, work) = (text(r, "node_id")?, text(r, "page")?, text(r, "work_id")?);
        Ok((text(r, "term_id")?, Definition { citation: cite::cite(db, catalog, &place, Some(&page)), marks: catalog.marks(&work), place, quote: text(r, "quote")?, author: text(r, "author")?, title: text(r, "title")?, number: number(r, "ord")? as u32, work }))
    }) {
        definitions.entry(term).or_default().push(definition);
    }
    index::all(db, "SELECT * FROM glossary ORDER BY lower(term)", [], |r| {
        let (id, group) = (text(r, "id")?, text(r, "grp")?);
        Ok(GlossaryTerm {
            term: text(r, "term")?,
            other_names: list(text(r, "aka")?),
            group_name: GROUPS.iter().find(|(g, _)| *g == group).map(|(_, name)| name.to_string()).unwrap_or_default(),
            underlined: number(r, "underline")? != 0,
            // Whether a related term can be shown depends on who is reading: the part that asked says.
            related: list(text(r, "related")?).into_iter().map(|id| RelatedTerm { term: names.get(&id).cloned(), shown: false, id }).collect(),
            definitions: definitions.remove(&id).unwrap_or_default(),
            short: number(r, "short")? as u32,
            id, group,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn books_are_named_in_runs() {
        assert_eq!(books_in_words(&[1, 2, 3, 4, 5, 6, 19]), "Genesis–Joshua, Psalms");
        assert_eq!(books_in_words(&[45]), "Romans");
        assert_eq!(books_in_words(&[]), "");
    }
}
