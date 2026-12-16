// The glossary: terms defined in the words of the library's own authors.

use alloc::vec::Vec;

use shared::{GlossaryTerm, Library};

use crate::Seen;

/// Every term this reader can see a definition of, A to Z as the library gives them. Each has
/// only the definitions the reader may see; its short one is the one chosen for it, or the
/// first when that one is withheld; and its related terms say which of them can be shown.
pub(crate) fn terms(seen: &Seen, library: &dyn Library) -> Vec<GlossaryTerm> {
    let mut shown: Vec<GlossaryTerm> = library.glossary().into_iter().filter_map(|mut term| {
        term.definitions.retain(|d| seen.may_see(&d.marks, &d.work));
        let first = term.definitions.first()?.number;
        if !term.definitions.iter().any(|d| d.number == term.short) {
            term.short = first;
        }
        Some(term)
    }).collect();
    let ids: Vec<alloc::string::String> = shown.iter().map(|t| t.id.clone()).collect();
    for term in &mut shown {
        for related in &mut term.related {
            related.shown = related.term.is_some() && ids.contains(&related.id);
        }
    }
    shown
}
