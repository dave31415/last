// Bible references: the books and their names, reading a reference as an author writes it, and
// reading one typed by a person forgivingly. Ported from the original's `st/bible.py`, rule for
// rule; the tests at the foot are that file's own examples.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::LazyLock;

use regex::Regex;

/// The books in canonical order, each with the abbreviations the authors use.
pub const BOOKS: [(&str, &[&str]); 66] = [
    ("Genesis", &["gen", "gn", "ge"]), ("Exodus", &["ex", "exod", "exo"]), ("Leviticus", &["lev", "lv"]),
    ("Numbers", &["num", "numb", "nu", "nm"]), ("Deuteronomy", &["deut", "dt", "deu"]),
    ("Joshua", &["josh", "jos"]), ("Judges", &["judg", "jdg", "jud"]), ("Ruth", &["ru", "rth"]),
    ("I Samuel", &["1 sam", "1 sa", "1 samuel"]), ("II Samuel", &["2 sam", "2 sa", "2 samuel"]),
    ("I Kings", &["1 kings", "1 kgs", "1 ki"]), ("II Kings", &["2 kings", "2 kgs", "2 ki"]),
    ("I Chronicles", &["1 chron", "1 chr", "1 ch"]), ("II Chronicles", &["2 chron", "2 chr", "2 ch"]),
    ("Ezra", &["ezr"]), ("Nehemiah", &["neh"]), ("Esther", &["esth", "est"]), ("Job", &["jb"]),
    ("Psalms", &["ps", "psa", "psalm", "pss"]), ("Proverbs", &["prov", "pr", "prv"]),
    ("Ecclesiastes", &["eccl", "eccles", "ecc", "qoh"]),
    ("Song of Solomon", &["song", "song of songs", "cant", "canticles", "sol", "ss"]),
    ("Isaiah", &["isa", "is"]), ("Jeremiah", &["jer", "je"]), ("Lamentations", &["lam"]),
    ("Ezekiel", &["ezek", "eze", "ezk"]), ("Daniel", &["dan", "dn"]), ("Hosea", &["hos"]),
    ("Joel", &["jl"]), ("Amos", &["am"]), ("Obadiah", &["obad", "ob"]), ("Jonah", &["jon"]),
    ("Micah", &["mic"]), ("Nahum", &["nah"]), ("Habakkuk", &["hab"]), ("Zephaniah", &["zeph", "zep"]),
    ("Haggai", &["hag"]), ("Zechariah", &["zech", "zec"]), ("Malachi", &["mal"]),
    ("Matthew", &["matt", "mt", "mat"]), ("Mark", &["mk", "mar", "mrk"]), ("Luke", &["lk", "luk"]),
    ("John", &["jn", "jno", "joh"]), ("Acts", &["ac", "act"]), ("Romans", &["rom", "ro", "rm"]),
    ("I Corinthians", &["1 cor", "1 co"]), ("II Corinthians", &["2 cor", "2 co"]),
    ("Galatians", &["gal", "ga"]), ("Ephesians", &["eph", "ephes"]), ("Philippians", &["phil", "php"]),
    ("Colossians", &["col"]), ("I Thessalonians", &["1 thess", "1 thes", "1 th"]),
    ("II Thessalonians", &["2 thess", "2 thes", "2 th"]), ("I Timothy", &["1 tim", "1 ti"]),
    ("II Timothy", &["2 tim", "2 ti"]), ("Titus", &["tit"]), ("Philemon", &["philem", "phm", "philemon"]),
    ("Hebrews", &["heb"]), ("James", &["jas", "jam", "jms"]), ("I Peter", &["1 pet", "1 pe", "1 pt"]),
    ("II Peter", &["2 pet", "2 pe", "2 pt"]), ("I John", &["1 john", "1 jn", "1 jno"]),
    ("II John", &["2 john", "2 jn"]), ("III John", &["3 john", "3 jn"]), ("Jude", &["jud"]),
    ("Revelation of John", &["rev", "revelation", "apoc", "re"]),
];

const ONE_CHAPTER: [&str; 5] = ["Obadiah", "Philemon", "II John", "III John", "Jude"];

/// The short name a book is shown by: "1 Corinthians", "Revelation", "Psalm".
pub fn display(book: &str) -> String {
    if book == "Psalms" {
        return "Psalm".to_string();
    }
    let named = match book.split_once(' ') {
        Some((n @ ("I" | "II" | "III"), rest)) => format!("{} {}", n.len(), rest),
        _ => book.to_string(),
    };
    named.replace(" of John", "")
}

/// A book's place in the canon, counted from 1.
pub fn ord(book: &str) -> Option<u32> {
    BOOKS.iter().position(|(name, _)| *name == book).map(|i| i as u32 + 1)
}

/// The book at a place in the canon.
pub fn book_at(ord: u32) -> Option<&'static str> {
    BOOKS.get((ord as usize).wrapping_sub(1)).map(|(name, _)| *name)
}

/// The book a shown name means ("1 Corinthians", "Psalm", "Revelation"), or the name itself.
pub fn from_display(shown: &str) -> Option<&'static str> {
    BOOKS.iter().map(|(name, _)| *name).find(|name| *name == shown || display(name) == shown)
}

fn key(s: &str) -> String {
    let s = s.to_lowercase().replace('.', " ");
    static LEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(iii|ii|i|first|second|third|1st|2nd|3rd)\s+").unwrap());
    let s = LEAD.replace(&s, |c: &regex::Captures| {
        let n = match &c[1] { "i" | "first" | "1st" => "1", "ii" | "second" | "2nd" => "2", _ => "3" };
        format!("{n} ")
    });
    static STUCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([123])([a-z])").unwrap());
    let s = STUCK.replace(&s, "$1 $2");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every name and abbreviation of a book, normalized, with the book it means.
static ALIASES: LazyLock<BTreeMap<String, &'static str>> = LazyLock::new(|| {
    let mut out = BTreeMap::new();
    for (name, abbrs) in BOOKS {
        out.insert(key(name), name);
        out.insert(key(&display(name)), name);
        for a in abbrs {
            out.insert(key(a), name);
        }
    }
    out.insert("jud".to_string(), "Judges"); // ambiguous with Jude; "Jude" itself still means Jude
    out
});

static FULL: LazyLock<BTreeMap<String, &'static str>> = LazyLock::new(|| {
    let mut out = BTreeMap::new();
    for (name, _) in BOOKS {
        out.insert(key(name), name);
        out.insert(key(&display(name)), name);
    }
    out.insert(key("Revelation"), "Revelation of John");
    out.insert(key("Song of Songs"), "Song of Solomon");
    out
});

/// Every way a book may be written, normalized ("1 cor", "romans"), with the book's shown name.
pub fn book_names() -> Vec<(String, String)> {
    ALIASES.iter().map(|(alias, book)| (alias.clone(), display(book))).collect()
}

pub fn book_name(s: &str) -> Option<&'static str> {
    let k = key(s);
    if let Some(book) = ALIASES.get(&k) {
        return Some(book);
    }
    if k.len() < 3 {
        return None;
    }
    // A unique beginning: "Philipp", "Deuteron".
    let mut hits: Vec<&'static str> = ALIASES.iter().filter(|(a, _)| a.starts_with(&k)).map(|(_, b)| *b).collect();
    hits.sort();
    hits.dedup();
    if hits.len() == 1 { Some(hits[0]) } else { None }
}

/// One passage: a book, from one chapter and verse to another. No verse means whole chapters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ref {
    pub book: &'static str,
    pub ch1: u32,
    pub v1: Option<u32>,
    pub ch2: u32,
    pub v2: Option<u32>,
}

impl Ref {
    /// The first and last verse it covers, as chapter*1000 + verse (a whole chapter is 0..999).
    pub fn span(&self) -> (u32, u32) {
        (self.ch1 * 1000 + self.v1.unwrap_or(0), self.ch2 * 1000 + self.v2.unwrap_or(999))
    }
}

impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let b = display(self.book);
        match (self.v1, self.v2) {
            (None, _) if self.ch2 != self.ch1 => write!(f, "{b} {}–{}", self.ch1, self.ch2),
            (None, _) => write!(f, "{b} {}", self.ch1),
            (Some(v1), v2) if self.ch2 != self.ch1 => write!(f, "{b} {}:{v1}–{}:{}", self.ch1, self.ch2, v2.unwrap_or(v1)),
            (Some(v1), Some(v2)) if v2 != v1 => write!(f, "{b} {}:{v1}–{v2}", self.ch1),
            (Some(v1), _) => write!(f, "{b} {}:{v1}", self.ch1),
        }
    }
}

static REF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*((?:[123]|i{1,3})?\s*\.?\s*[A-Za-z][A-Za-z .]*?)\s*\.?\s*(\d.*)$").unwrap());
static NEW_BOOK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:[123]|i{1,3})?\s*\.?\s*[A-Za-z]{2}").unwrap());
static PIECE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)(?::(\d+))?(?:\s*-\s*(\d+)(?::(\d+))?)?(?:\s*ff?:?)?$").unwrap());
static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[;,]\s*").unwrap());
static FF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^ff?\.?$").unwrap());

/// One piece of a reference ("5:12-21", "23", "18") in `book`, after chapter `ch`.
fn piece(piece: &str, book: &'static str, ch: Option<u32>, after_verse: bool) -> Option<(Ref, Option<u32>)> {
    let piece = piece.replace('.', ":");
    let piece = piece.trim_end_matches(['a', 'b']);
    let m = PIECE.captures(piece)?;
    let num = |i: usize| m.get(i).and_then(|x| x.as_str().parse::<u32>().ok());
    let a = num(1)?;
    let (b, c, d) = (num(2), num(3), num(4));
    if let (None, Some(ch), false, true) = (b, ch, piece.contains(':'), after_verse) {
        // "John 3:16, 18" is verse 18 of chapter 3.
        return Some((Ref { book, ch1: ch, v1: Some(a), ch2: ch, v2: Some(c.unwrap_or(a)) }, Some(ch)));
    }
    let Some(b) = b else {
        let last = c.unwrap_or(a);
        return Some((Ref { book, ch1: a, v1: None, ch2: last, v2: None }, Some(last)));
    };
    if let (Some(c), Some(d)) = (c, d) {
        return Some((Ref { book, ch1: a, v1: Some(b), ch2: c, v2: Some(d) }, Some(c)));
    }
    Some((Ref { book, ch1: a, v1: Some(b), ch2: a, v2: Some(c.unwrap_or(b)) }, Some(a)))
}

/// A reference as an author writes it: "Rom. 5:12-21", "1 Cor 13", "John 3:16, 18; 4:24",
/// "Gen 1:1-2:3", "Ps. 23.1", and lists that change book. None if it is not one.
pub fn parse(reference: &str) -> Option<Vec<Ref>> {
    parse_or_why(reference).ok()
}

/// The same, with the reason when it cannot be read, in the original's words.
pub fn parse_or_why(reference: &str) -> Result<Vec<Ref>, String> {
    let m = REF.captures(reference).ok_or_else(|| format!("Not a Bible reference: {}", shared::quoted(reference)))?;
    let mut book = book_name(&m[1]).ok_or_else(|| format!("Unknown book: {}", shared::quoted(&m[1])))?;
    let mut out: Vec<Ref> = Vec::new();
    let mut ch = None;
    let rest = m[2].replace(['–', '—'], "-");
    for part in BREAK.split(&rest) {
        if part.is_empty() {
            continue;
        }
        if NEW_BOOK.is_match(part) && !FF.is_match(part) {
            out.extend(parse_or_why(part)?);
            if let Some(last) = out.last() {
                book = last.book;
                ch = Some(last.ch2);
            }
            continue;
        }
        let after_verse = out.last().is_some_and(|r| r.v1.is_some());
        let cut = part.replace('.', ":");
        let (r, next) = piece(part, book, ch, after_verse).ok_or_else(|| format!("Can't read {} in {}", shared::quoted(cut.trim_end_matches(['a', 'b'])), shared::quoted(reference)))?;
        ch = next;
        out.push(r);
    }
    Ok(out)
}

/// Edit distance, counting two swapped letters as one edit ("jhon" -> "john").
fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            if i == 0 || j == 0 {
                d[i][j] = i + j;
                continue;
            }
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// The book a misspelled name most likely means; None when nothing is close or two books tie.
fn guess_book(s: &str) -> Option<&'static str> {
    let k = key(s);
    let len = k.chars().count();
    if len < 3 {
        return None;
    }
    let full_most = if len <= 5 { 1 } else if len <= 9 { 2 } else { 3 };
    for (names, most) in [(&*FULL, full_most), (&*ALIASES, 1usize)] {
        let mut best: BTreeMap<&'static str, usize> = BTreeMap::new();
        for (a, book) in names {
            if a.chars().count().abs_diff(len) <= most {
                let n = edits(&k, a);
                if n <= most {
                    let e = best.entry(book).or_insert(n);
                    *e = (*e).min(n);
                }
            }
        }
        if let Some(low) = best.values().min().copied() {
            let hits: Vec<_> = best.iter().filter(|(_, n)| **n == low).map(|(b, _)| *b).collect();
            return if hits.len() == 1 { Some(hits[0]) } else { None };
        }
    }
    None
}

/// "3 16" -> "3:16"; "chapter 3 verse 16", "3v16", "3 vs 16" -> "3:16".
fn tidy(rest: &str) -> String {
    static CHAPTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:chapter|chap|ch)\b\.?").unwrap());
    static VERSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(^|[^a-z])(?:verses?|vv?|vs|ver)\.?\s*(\d)").unwrap());
    static COLON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*:\s*").unwrap());
    static TWO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)\s+(\d+)").unwrap());
    let r = CHAPTER.replace_all(rest, " ");
    let r = VERSE.replace_all(&r, "$1:$2");
    let r = COLON.replace_all(r.trim(), ":");
    TWO.replace(&r, "$1:$2").into_owned()
}

/// "Jude 3" is verse 3 of Jude's only chapter, not chapter 3.
fn verses_of_one_chapter(refs: Vec<Ref>) -> Vec<Ref> {
    refs.into_iter().map(|r| {
        if ONE_CHAPTER.contains(&r.book) && r.v1.is_none() && r.ch2 > 1 {
            Ref { book: r.book, ch1: 1, v1: Some(r.ch1), ch2: 1, v2: Some(r.ch2) }
        } else {
            r
        }
    }).collect()
}

/// A reference typed by a person, read forgivingly: "john 3 16", "jn 3v16", "joihn 3 16",
/// "first corinthians 13 4", and a book alone ("romans": its first chapter).
pub fn resolve(text: &str) -> Option<Vec<Ref>> {
    resolve_typed(text).map(|(refs, _)| refs).filter(|refs| !refs.is_empty())
}

/// The same, with whether the book's name had to be guessed.
pub fn resolve_typed(text: &str) -> Option<(Vec<Ref>, bool)> {
    static CHAP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+\b(?:chapter|chap)\b\.?\s*").unwrap());
    static TYPED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*((?:[123]\s*)?[a-z][a-z .']*?)\s*(\d.*)?$").unwrap());
    let s = text.trim().trim_end_matches(['.', ';', ',']).split_whitespace().collect::<Vec<_>>().join(" ");
    let s = CHAP.replace_all(&s, " ").into_owned();
    if s.is_empty() {
        return None;
    }
    if let Some(refs) = parse(&s) {
        return Some((verses_of_one_chapter(refs), false));
    }
    let m = TYPED.captures(&s)?;
    let named = m[1].trim();
    let (book, guessed) = match book_name(named) {
        Some(book) => (book, false),
        None => (guess_book(named)?, true),
    };
    let rest = m.get(2).map_or("1".to_string(), |r| tidy(r.as_str()));
    parse(&format!("{} {}", display(book), rest)).map(|refs| (verses_of_one_chapter(refs), guessed))
}

/// Every way a book may be written in a reference, in lower case and in order: all names and
/// abbreviations, and the full names alone.
pub fn book_spellings() -> (Vec<String>, Vec<String>) {
    let mut full: Vec<String> = BOOKS.iter().flat_map(|(name, _)| [name.to_lowercase(), display(name).to_lowercase()]).collect();
    full.sort();
    full.dedup();
    (ALIASES.keys().cloned().collect(), full)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(typed: &str) -> String {
        resolve(typed).map(|refs| refs.iter().map(|r| r.to_string()).collect::<Vec<_>>().join("; ")).unwrap_or_default()
    }

    #[test]
    fn references_as_authors_write_them() {
        let read = |s: &str| parse(s).unwrap().iter().map(|r| r.to_string()).collect::<Vec<_>>().join("; ");
        assert_eq!(read("Rom. 5:12-21"), "Romans 5:12–21");
        assert_eq!(read("1 Cor 13"), "1 Corinthians 13");
        assert_eq!(read("John 3:16, 18; 4:24"), "John 3:16; John 3:18; John 4:24");
        assert_eq!(read("Gen 1:1-2:3"), "Genesis 1:1–2:3");
        assert_eq!(read("Ps. 23.1"), "Psalm 23:1");
        assert_eq!(read("John 15:5; 1 Cor. 6:17; Gal. 2:20"), "John 15:5; 1 Corinthians 6:17; Galatians 2:20");
        assert_eq!(read("Isa 52-53"), "Isaiah 52–53");
        assert!(parse("Chapter 8").is_none());
        assert!(parse("justification by faith").is_none());
    }

    #[test]
    fn references_as_people_type_them() {
        assert_eq!(written("john 3 16"), "John 3:16");
        assert_eq!(written("jn 3v16"), "John 3:16");
        assert_eq!(written("joihn 3 16"), "John 3:16");
        assert_eq!(written("first corinthians 13 4"), "1 Corinthians 13:4");
        assert_eq!(written("romans"), "Romans 1");
        assert_eq!(written("John chapter 3 verse 16"), "John 3:16");
        assert_eq!(written("Jude 3"), "Jude 1:3");
        assert_eq!(written("revelations 21"), "Revelation 21");
        assert_eq!(written("what is grace"), "");
    }
}
