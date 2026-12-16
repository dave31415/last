// One chapter of one Bible, whole, for the Bible reader's page.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use shared::{BibleChapter, ChapterVerse, Library, Reference};

/// The chapter a reference starts in, with the verses it names marked and the chapters before
/// and after it named.
pub(crate) fn chapter(written: &str, bible: &str, library: &dyn Library) -> Result<BibleChapter, String> {
    let named = library.references(written)?;
    let Some(first) = named.first() else { return Err(format!("Not a Bible reference: {}", shared::quoted(written))) };
    // The whole of the chapter the reference starts in, whatever verses it names.
    let chapter = first.from.0;
    let title = format!("{} {chapter}", first.book);
    let whole = Reference { book: first.book.clone(), from: (chapter, 0), to: (chapter, 0), written: title.clone() };
    let found = library.verses(&whole, bible);
    if found.is_empty() {
        return Err(format!("{title} isn't in this Bible"));
    }
    // The verses of every passage the reference names are marked; a whole chapter names none.
    let is_named = |verse: u32| named.iter().any(|r| r.from.1 != 0 && (r.from.0 * 1000 + r.from.1..=r.to.0 * 1000 + r.to.1).contains(&(chapter * 1000 + verse)));
    let mut verses: Vec<ChapterVerse> = found.into_iter().map(|v| ChapterVerse { number: v.verse, named: is_named(v.verse), text: v.text, from: None }).collect();
    // A verse this Bible leaves out is shown from the Bible that has it, and says so.
    if let Some(other) = library.fills_gaps_from(bible) {
        for v in library.verses(&whole, &other) {
            if !verses.iter().any(|have| have.number == v.verse) {
                verses.push(ChapterVerse { number: v.verse, named: is_named(v.verse), text: v.text, from: Some(other.clone()) });
            }
        }
        verses.sort_by_key(|v| v.number);
    }
    let (previous, next) = neighbours(library, bible, &whole.book, chapter);
    // One passage is written out properly; several are left as they were given.
    let reference = if named.len() == 1 { first.written.clone() } else { String::from(written) };
    Ok(BibleChapter { reference, book: whole.book, chapter, verses, previous, next })
}

/// The chapters before and after one: the chapter before it or the last of the book before,
/// the chapter after it or the first of the book after. None at either end, and none into a
/// book this Bible does not have.
fn neighbours(library: &dyn Library, bible: &str, book: &str, chapter: u32) -> (Option<String>, Option<String>) {
    // Each book this Bible has: its place among the sixty-six, its name, its last chapter.
    let books: Vec<(u32, String, u32)> = library.bible_outline(bible).into_iter().filter_map(|(name, chapters)| Some((library.book_number(&name)?, name, chapters.len() as u32))).collect();
    let Some(&(number, _, last)) = books.iter().find(|(_, name, _)| name == book) else { return (None, None) };
    let at = |number: u32| books.iter().find(|(n, _, _)| *n == number);
    let previous = if chapter > 1 { Some(format!("{book} {}", chapter - 1)) } else { number.checked_sub(1).and_then(at).map(|(_, name, last)| format!("{name} {last}")) };
    let next = if chapter < last { Some(format!("{book} {}", chapter + 1)) } else { at(number + 1).map(|(_, name, _)| format!("{name} 1")) };
    (previous, next)
}
