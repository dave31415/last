// What the library has on a passage: the commentary and sermons on it, the works that cite it,
// the sections of the confessions that give it as a proof, and a section's proof texts.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use shared::{BrowseAnswer, CitedWork, Library, ProofNote, ProofText, ProofVerse, Reference};

use crate::Seen;

/// How many of the places where one work cites a passage are shown: never fewer, never more.
const FEWEST_PLACES: u32 = 1;
const MOST_PLACES: u32 = 50;
/// How many verses of one proof text are shown; a longer one is cut short.
const MOST_PROOF_VERSES: usize = 30;

/// Commentary and sermons from works this reader may see: where each is, never its text.
pub(crate) fn written_on(on: &[Reference], seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    Ok(BrowseAnswer::WrittenOn(library.listed_on(on).into_iter().filter(|w| seen.may_see(&w.marks, &w.work)).collect()))
}

/// The confessions' sections that give a verse of the passage as a proof. A text that stands
/// in for another is listed only for a reader who may not see that other, which is what its
/// marks already say.
pub(crate) fn standards(on: &[Reference], seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    Ok(BrowseAnswer::Standards(library.standards_citing(on).into_iter().filter(|s| seen.may_see(&s.marks, &s.work)).collect()))
}

pub(crate) fn cited_by(on: &Reference, kind: &str, shelves: &[String], per_work: u32, seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    let (proofs, prose) = match kind {
        "proof" => (true, false),
        "text" => (false, true),
        "all" => (true, true),
        _ => return Err("kind is proof, text or all".to_string()),
    };
    // A shelf asked for takes the shelves under it with it: "standards" has "standards/church_order".
    let on_shelf = |w: &CitedWork| shelves.is_empty() || shelves.iter().any(|s| w.shelf == *s || w.shelf.strip_prefix(s.as_str()).is_some_and(|rest| rest.starts_with('/')));
    let found = library.cited_by(on, proofs, prose, per_work.clamp(FEWEST_PLACES, MOST_PLACES)).into_iter();
    Ok(BrowseAnswer::Cited(found.filter(|w| seen.may_see(&w.marks, &w.work) && on_shelf(w)).collect()))
}

/// A section's proof texts, footnote by footnote, each passage with its verses.
pub(crate) fn proofs(place: &str, bible: &str, seen: &Seen, library: &dyn Library) -> Result<BrowseAnswer, String> {
    let no_such = || format!("No such node: {place}");
    let (work, footnotes) = library.proofs_under(place).ok_or_else(no_such)?;
    // A work this reader may not see is the same to them as one that does not exist.
    if !seen.may_see(&shared::Marks::default(), &work) {
        return Err(no_such());
    }
    let fills = library.fills_gaps_from(bible);
    let quoted = |text: &Reference| {
        let mut verses: Vec<ProofVerse> = library.verses(text, bible).into_iter().map(|v| ProofVerse { chapter: v.chapter, verse: v.verse, text: v.text, omitted: false }).collect();
        // A verse this Bible leaves out comes from the Bible that has it, marked as left out.
        for v in fills.iter().flat_map(|other| library.verses(text, other)) {
            if !verses.iter().any(|have| (have.chapter, have.verse) == (v.chapter, v.verse)) {
                verses.push(ProofVerse { chapter: v.chapter, verse: v.verse, text: v.text, omitted: true });
            }
        }
        verses.sort_by_key(|v| (v.chapter, v.verse));
        let more = verses.len().saturating_sub(MOST_PROOF_VERSES) as u32;
        verses.truncate(MOST_PROOF_VERSES);
        ProofText { reference: text.written.clone(), verses, more }
    };
    Ok(BrowseAnswer::Proofs(footnotes.into_iter().map(|f| ProofNote { place: f.place, marker: f.marker, clause: f.clause, texts: f.texts.iter().map(quoted).collect() }).collect()))
}
