//! The agent's lookups of the people and places the Bible names and of events: places, place,
//! people, person, events, event. Ported from the original's `st/cli/gazetteer.py` and the
//! lookups under it (`st/index/{people,places,events,verselist}.py`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::types::Value as Sql;
use rusqlite::Row;
use serde_json::Value;

use crate::bible::{self, Ref};
use crate::index::{number, text};
use crate::st::{quoted, thousands, Args, St, Stop};
use crate::st_scripture::{parse, BIBLES};

const PLACES_CREDIT: &str = "Places: OpenBible.info (CC BY 4.0)";
const PEOPLE_CREDIT: &str = "People: Theographic Bible Metadata (CC BY-SA 4.0)";
const EVENTS_CREDIT: &str = "Events: Theographic Bible Metadata (CC BY-SA 4.0)";
const CHURCH_CREDIT: &str = "Church history: Theo";
const CHRONOLOGY: &str = "Theographic's biblical dates follow one chronology, Ussher's as revised by Floyd Nolen Jones (creation in 4004 BC, the Exodus in 1491 BC, Solomon's death in 975 BC); others date many events differently, and the disputed ones show each proposal.";
/// The dictionary of what names mean: a page shows it apart.
const NAME_MEANINGS: &str = "hitchcock";
/// Verses shown in full on a page; events `events` lists before the minor ones are left out.
const SHOWN: usize = 30;
const EVENTS_SHOWN: usize = 60;
/// Named by most of the Bible: (name, title on the page, titles in the dictionaries).
const DIVINE: [(&str, &str, &[&str]); 3] = [
    ("god_1324", "God (Yahweh)", &["God", "Jehovah", "Jah", "Lord"]),
    ("jesus_905", "Jesus Christ", &["Jesus", "Jesus Christ", "Christ", "Messiah", "Son of God"]),
    ("holy_spirit_7400", "Holy Spirit", &["Holy Spirit", "Holy Ghost", "Spirit", "Comforter"]),
];

type Verse = (i64, i64, i64);

fn opt<T: rusqlite::types::FromSql>(row: &Row, column: &str) -> Option<T> {
    row.get::<_, Option<T>>(column).ok().flatten()
}

#[derive(Clone)]
struct Place {
    id: String,
    name: String,
    kind: String,
    lon: Option<f64>,
    lat: Option<f64>,
    site: Option<String>,
    score: Option<i64>,
    precision_m: Option<i64>,
    alternatives: Vec<Value>,
    verses: i64,
    here: Vec<(u32, i64)>,
}

fn place(row: &Row) -> rusqlite::Result<Place> {
    Ok(Place {
        id: text(row, "id")?, name: text(row, "name")?, kind: text(row, "kind")?, lon: opt(row, "lon"), lat: opt(row, "lat"), site: opt(row, "site"), score: opt(row, "score"), precision_m: opt(row, "precision_m"),
        alternatives: opt::<String>(row, "alternatives").and_then(|a| serde_json::from_str(&a).ok()).unwrap_or_default(), verses: opt(row, "verses").unwrap_or(0), here: Vec::new(),
    })
}

#[derive(Clone, Default)]
struct Person {
    id: String,
    name: String,
    title: String,
    aka: String,
    gender: String,
    verses: i64,
    here: Vec<(u32, i64)>,
}

fn person(row: &Row) -> rusqlite::Result<Person> {
    Ok(Person { id: text(row, "id")?, name: text(row, "name")?, title: text(row, "title")?, aka: text(row, "aka")?, gender: text(row, "gender")?, verses: opt(row, "verses").unwrap_or(0), here: Vec::new() })
}

/// A relative, and what the link stands on.
struct Relative {
    who: Person,
    refs: Vec<String>,
    given: bool,
    note: Option<String>,
    with: Option<String>,
    half: Option<bool>,
    via: Vec<String>,
}

#[derive(Clone)]
struct Event {
    id: String,
    title: String,
    kind: String,
    year: Option<i64>,
    end_year: Option<i64>,
    proposals: Vec<Value>,
    weight: i64,
    seq: i64,
    sources: Option<Vec<String>>,
    note: Option<String>,
    period_of: String,
    date: String,
}

fn event(row: &Row) -> rusqlite::Result<Event> {
    let (kind, note): (String, Option<String>) = (text(row, "kind")?, opt(row, "note"));
    let (year, end_year, about): (Option<i64>, Option<i64>, bool) = (opt(row, "year"), opt(row, "end_year"), opt::<i64>(row, "about").unwrap_or(0) != 0);
    let period = kind == "period";
    Ok(Event {
        id: text(row, "id")?, title: text(row, "title")?, year, end_year,
        proposals: opt::<String>(row, "proposals").filter(|p| !p.is_empty()).and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_default(),
        weight: opt(row, "weight").unwrap_or(0), seq: opt(row, "seq").unwrap_or(0),
        sources: opt::<String>(row, "sources").map(|s| serde_json::from_str::<Vec<String>>(&s).unwrap_or_default()),
        period_of: if period { note.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "bible".to_string()) } else { String::new() },
        note: if period { None } else { note },
        date: year.map(|y| date_text(y, end_year, about)).unwrap_or_default(),
        kind,
    })
}

/// -1491 → "1491 BC"; 30 → "30", or "AD 30" with `era`; "c. " first when `about`.
fn year_text(year: i64, about: bool, era: bool) -> String {
    let c = if about { "c. " } else { "" };
    if year < 0 { format!("{c}{} BC", -year) } else if era { format!("{c}AD {year}") } else { format!("{c}{year}") }
}

/// A date in words: "c. 1491 BC", "1055–1015 BC", "4 BC – AD 30", "AD 70", "1643–1653".
fn date_text(y: i64, z: Option<i64>, about: bool) -> String {
    let era = z.unwrap_or(y) < 1000 && y > 0;
    let c = if about { "c. " } else { "" };
    match z {
        None => year_text(y, about, era),
        Some(z) if y < 0 && z < 0 => format!("{c}{}–{} BC", -y, -z),
        Some(z) if y < 0 => format!("{} – {}", year_text(y, about, false), year_text(z, false, true)),
        Some(z) => format!("{c}{}{y}–{z}", if era { "AD " } else { "" }),
    }
}

/// OpenBible's confidence in words.
fn certainty(score: Option<i64>) -> &'static str {
    match score {
        None => "not located",
        Some(s) if s >= 900 => "certain",
        Some(s) if s >= 500 => "probable",
        Some(s) if s >= 200 => "possible",
        Some(_) => "uncertain",
    }
}

fn where_is(p: &Place) -> String {
    let (Some(lon), Some(lat)) = (p.lon, p.lat) else { return "not located".to_string() };
    let site = p.site.as_deref().filter(|s| !s.is_empty() && *s != p.name).map(|s| format!(" at {s}")).unwrap_or_default();
    format!("{}{site} ({lat:.3}, {lon:.3})", certainty(p.score))
}

/// A value of the index's own lists, written as the original prints it.
fn shown(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".to_string(),
        other => other.to_string(),
    }
}

fn who(p: &Person) -> String {
    let aka: Vec<&str> = p.aka.split(',').map(str::trim).filter(|a| !a.is_empty()).take(4).collect();
    format!("`{}` {}{}, {} verses", p.id, p.title, if aka.is_empty() { String::new() } else { format!(" (also {})", aka.join(", ")) }, p.verses)
}

/// Every name a person goes by, in lower case.
fn names_of(p: &Person) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = [p.name.to_lowercase(), p.title.to_lowercase(), p.title.split(" (").next().unwrap_or("").to_lowercase()].into();
    out.extend(p.aka.split(',').map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()));
    out
}

/// The chapters a reference covers, each with its first and last verse.
fn chapters(r: &Ref) -> Vec<(u32, u32, u32)> {
    let (v1, v2) = (r.v1.filter(|v| *v != 0), r.v2.filter(|v| *v != 0));
    (r.ch1..=r.ch2).map(|ch| {
        let lo = if ch == r.ch1 { v1.unwrap_or(0) } else { 0 };
        let mut hi = if ch == r.ch2 { v2.unwrap_or(999) } else { 999 };
        if let (Some(v), None, true) = (v1, v2, r.ch1 == r.ch2) { hi = v; }
        (ch, lo, hi)
    }).collect()
}

/// A book's name as a heading: "Psalms", not "Psalm".
fn book_name(ord: i64) -> String {
    match bible::book_at(ord as u32) {
        Some("Psalms") => "Psalms".to_string(),
        Some(book) => bible::display(book),
        None => String::new(),
    }
}

fn ref_text(v: Verse) -> String {
    format!("{} {}:{}", bible::book_at(v.0 as u32).map(bible::display).unwrap_or_default(), v.1, v.2)
}

/// Runs of verses in a row. A chapter's last verse runs on into the first of the next.
fn runs(verses: &[Verse], lengths: &BTreeMap<(i64, i64), i64>) -> Vec<(Verse, Verse)> {
    let sorted: BTreeSet<Verse> = verses.iter().copied().collect();
    let mut out: Vec<(Verse, Verse)> = Vec::new();
    for v in sorted {
        if let Some((_, last)) = out.last_mut() {
            let (b, c, n) = *last;
            if v == (b, c, n + 1) || (v == (b, c + 1, 1) && lengths.get(&(b, c)) == Some(&n)) {
                *last = v;
                continue;
            }
        }
        out.push((v, v));
    }
    out
}

fn run_text(first: Verse, last: Verse) -> String {
    if first == last { format!("{}:{}", first.1, first.2) } else if first.1 == last.1 { format!("{}:{}–{}", first.1, first.2, last.2) } else { format!("{}:{}–{}:{}", first.1, first.2, last.1, last.2) }
}

/// (book, its runs of verses) in the Bible's order.
fn by_book(verses: &[Verse], lengths: &BTreeMap<(i64, i64), i64>) -> Vec<(String, Vec<String>)> {
    let mut books: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    for (first, last) in runs(verses, lengths) {
        books.entry(first.0).or_default().push(run_text(first, last));
    }
    books.into_iter().map(|(b, refs)| (book_name(b), refs)).collect()
}

fn span(verses: &[Verse]) -> String {
    let (Some(a), Some(z)) = (verses.iter().min(), verses.iter().max()) else { return String::new() };
    if a.0 == z.0 {
        format!("{} {}{}", book_name(a.0), a.1, if z.1 != a.1 { format!("–{}", z.1) } else { String::new() })
    } else {
        format!("{} {} – {} {}", book_name(a.0), a.1, book_name(z.0), z.1)
    }
}

/// "Construction of Solomon's Temple" → "construction-of-solomons-temple".
fn slug(title: &str) -> String {
    static OTHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9]+").unwrap());
    OTHER.replace_all(&title.to_lowercase().replace(['\'', '’'], ""), "-").trim_matches('-').to_string()
}

/// "-1050..-580", "1500..1650", "1050 BC..580 BC", "1050..580 BC", "4 BC..AD 70" → (from, to).
fn years(said: &str) -> Option<(i64, i64)> {
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*(?:\.\.|–|—|\bto\b)\s*").unwrap());
    static SIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:(AD|BC)\s*)?(-?\d+)\s*(AD|BC)?$").unwrap());
    let sides: Vec<&str> = BETWEEN.split(said.trim()).collect();
    if sides.len() != 2 { return None; }
    let mut eras: Vec<(String, i64)> = Vec::new();
    for side in sides {
        let m = SIDE.captures(side.trim())?;
        eras.push((m.get(1).or(m.get(3)).map(|e| e.as_str().to_uppercase()).unwrap_or_default(), m[2].parse().ok()?));
    }
    if eras[1].0 == "BC" && eras[0].0.is_empty() {
        eras[0].0 = "BC".to_string();
    }
    let at = |(era, n): &(String, i64)| if era == "BC" { -n.abs() } else { *n };
    let (a, b) = (at(&eras[0]), at(&eras[1]));
    Some(if a <= b { (a, b) } else { (b, a) })
}

fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// A page's verses: how many, their span, every verse by book, and the first few in full.
struct Listing {
    count: usize,
    span: String,
    listed: bool,
    groups: Vec<(String, Vec<String>)>,
    shown: Vec<(String, String)>,
}

/// A dictionary's entry under a name.
struct Entry {
    id: String,
    work: String,
    title: String,
    name: String,
    text: String,
}

impl<'a> St<'a> {
    fn place(&self, id: &str) -> Option<Place> {
        self.rows("SELECT * FROM places WHERE id=?", vec![Sql::Text(id.to_string())], place).into_iter().next()
    }

    fn place_verses(&self, id: &str) -> Vec<Verse> {
        self.rows("SELECT book_ord, chapter, verse FROM place_verses WHERE place_id=? ORDER BY book_ord, chapter, verse", vec![Sql::Text(id.to_string())], |r| Ok((number(r, "book_ord")?, number(r, "chapter")?, number(r, "verse")?)))
    }

    /// The places with these names, in the order given. A name that is no place's own may be
    /// what a place is called ("Antioch"): then the one of that name the Bible names most.
    fn places_by(&self, names: &[String]) -> Vec<Place> {
        let mut found: Vec<Place> = Vec::new();
        for want in names {
            let p = self.place(want).or_else(|| self.rows("SELECT * FROM places WHERE lower(name)=lower(?) ORDER BY verses DESC LIMIT 1", vec![Sql::Text(want.replace('-', " "))], place).into_iter().next());
            if let Some(p) = p {
                if !found.iter().any(|f| f.id == p.id) { found.push(p); }
            }
        }
        found
    }

    /// The Bible dictionaries' entries under any of these titles, by dictionary, then in the
    /// order the titles are given.
    fn entries(&self, titles: &[String]) -> Vec<Entry> {
        let mut want: Vec<String> = Vec::new();
        for t in titles.iter().filter(|t| !t.trim().is_empty()).map(|t| t.to_lowercase()) {
            if !want.contains(&t) { want.push(t); }
        }
        if want.is_empty() { return Vec::new(); }
        let sql = format!("SELECT n.id, n.work_id, n.title, n.text, w.author FROM nodes n JOIN works w ON w.id = n.work_id WHERE w.category='reference' AND n.level='Entry' AND lower(n.title) IN ({})", vec!["?"; want.len()].join(","));
        let mut rows = self.rows(&sql, want.iter().map(|t| Sql::Text(t.clone())).collect(), |r| Ok(Entry { id: text(r, "id")?, work: text(r, "work_id")?, title: text(r, "title")?, name: text(r, "author")?.split_whitespace().last().unwrap_or("").to_string(), text: text(r, "text")? }));
        rows.sort_by_key(|e| (e.work.clone(), want.iter().position(|t| *t == e.title.to_lowercase()).unwrap_or(usize::MAX), e.id.clone()));
        for e in &rows {
            self.work(&e.work);
        }
        rows
    }

    fn listing(&self, verses: &[Verse], bible: &str, listed: bool) -> Listing {
        let verses: Vec<Verse> = verses.iter().copied().collect::<BTreeSet<_>>().into_iter().collect();
        let mut out = Listing { count: verses.len(), span: span(&verses), listed, groups: Vec::new(), shown: Vec::new() };
        if listed {
            out.groups = by_book(&verses, &self.lengths(verses.iter().map(|v| v.0).collect()));
            for v in verses.iter().take(SHOWN) {
                let r = Ref { book: bible::book_at(v.0 as u32).unwrap_or(""), ch1: v.1 as u32, v1: Some(v.2 as u32), ch2: v.1 as u32, v2: Some(v.2 as u32) };
                let said = self.verses_of(&r, bible).into_iter().next().map(|x| x.text).unwrap_or_default();
                out.shown.push((format!("{} {}:{}", book_name(v.0), v.1, v.2).replace("Psalms ", "Psalm "), said));
            }
        }
        out
    }

    /// Each chapter's last verse, for these books.
    fn lengths(&self, books: BTreeSet<i64>) -> BTreeMap<(i64, i64), i64> {
        let mut out = BTreeMap::new();
        for b in books {
            out.extend(self.rows("SELECT chapter, MAX(verse) AS last FROM verses WHERE version=? AND book_ord=? GROUP BY chapter", vec![Sql::Text("kjv".to_string()), Sql::Integer(b)], |r| Ok(((b, number(r, "chapter")?), number(r, "last")?))));
        }
        out
    }

    fn print_verses(&self, vl: &Listing) {
        if !vl.listed { return; }
        self.echo("\nVerses:");
        for (book, refs) in &vl.groups {
            self.echo(&format!("- {book} {}", refs.join("; ")));
        }
        if !vl.shown.is_empty() {
            self.echo(&if vl.count > vl.shown.len() { format!("\nThe first {} in full:", vl.shown.len()) } else { "\nIn full:".to_string() });
            for (r, said) in &vl.shown {
                self.echo(&format!("- {r}: {}", if said.is_empty() { "(not in this Bible)" } else { said }));
            }
        }
    }

    fn print_events(&self, found: &[Event]) {
        if !found.is_empty() {
            self.echo("\nEvents (`st event ID`):");
            for e in found {
                self.echo(&format!("- `{}` {} — {}", e.id, e.title, e.date));
            }
        }
    }

    fn bible_for_page(&self, a: &Args) -> Result<String, Stop> {
        let v = a.get("--version").unwrap_or("kjv");
        if BIBLES.contains(&v) { Ok(v.to_string()) } else { Err(format!("Unknown version {}; choose from {}\n", quoted(v), BIBLES.join(", "))) }
    }

    pub(crate) fn cmd_places(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("places", words, &[], &[])?;
        let reference = a.one("places", "REF")?;
        let mut seen: Vec<Place> = Vec::new();
        for r in parse(reference)? {
            let Some(ord) = bible::ord(r.book) else { continue };
            for (ch, lo, hi) in chapters(&r) {
                let sql = "SELECT p.*, group_concat(v.verse) AS here, min(v.verse) AS first FROM place_verses v JOIN places p ON p.id = v.place_id WHERE v.book_ord=? AND v.chapter=? AND v.verse BETWEEN ? AND ? GROUP BY p.id ORDER BY first, p.name";
                let rows = self.rows(sql, vec![Sql::Integer(ord as i64), Sql::Integer(ch as i64), Sql::Integer(lo as i64), Sql::Integer(hi as i64)], |row| Ok((place(row)?, text(row, "here")?)));
                for (mut p, here) in rows {
                    let verses: BTreeSet<i64> = here.split(',').filter_map(|v| v.parse().ok()).collect();
                    let here = verses.into_iter().map(|v| (ch, v));
                    match seen.iter_mut().find(|x| x.id == p.id) {
                        Some(x) => x.here.extend(here),
                        None => { p.here = here.collect(); seen.push(p); }
                    }
                }
            }
        }
        if seen.is_empty() {
            self.echo(&format!("No places are named in {reference}."));
            return Ok(());
        }
        for p in &seen {
            let vs: Vec<String> = p.here.iter().take(6).map(|(c, v)| format!("{c}:{v}")).collect();
            self.echo(&format!("- `{}` {} ({}) — {} · v. {}{}", p.id, p.name, p.kind, where_is(p), vs.join(", "), if p.here.len() > 6 { " …" } else { "" }));
        }
        self.echo(&format!("\n{PLACES_CREDIT}"));
        Ok(())
    }

    fn place_head(&self, p: &Place) {
        self.echo(&format!("# {} (`{}`, {})\n", p.name, p.id, p.kind));
        self.echo(&format!("Location: {}{}", where_is(p), p.precision_m.filter(|m| *m != 0).map(|m| format!(", to about {} m", thousands(m))).unwrap_or_default()));
        for alt in &p.alternatives {
            let at = |k: &str| alt[k].as_f64().unwrap_or(0.0);
            self.echo(&format!("- also proposed: {} ({}; {:.3}, {:.3})", shown(&alt["site"]), certainty(alt["score"].as_i64()), at("lat"), at("lon")));
        }
    }

    pub(crate) fn cmd_place(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("place", words, &[&["--version", "-v"]], &[&["--page"]])?;
        let name = a.one("place", "NAME")?;
        let p = match self.place(name) {
            Some(p) => p,
            None => {
                let found = self.rows("SELECT * FROM places WHERE name LIKE ? ORDER BY lower(name)=lower(?) DESC, verses DESC LIMIT ?", vec![Sql::Text(format!("%{name}%")), Sql::Text(name.to_string()), Sql::Integer(10)], place);
                let same = |p: &Place| p.name.to_lowercase() == name.to_lowercase();
                let one = found.len() == 1 || (found.first().is_some_and(same) && !found.get(1).is_some_and(same));
                if !one {
                    if found.is_empty() {
                        return Err(format!("No place called {}.\n", quoted(name)));
                    }
                    self.echo(&format!("Several places match {}:", quoted(name)));
                    for f in &found {
                        self.echo(&format!("- `{}` {} ({}, {} verses) — {}", f.id, f.name, f.kind, f.verses, where_is(f)));
                    }
                    return Ok(());
                }
                found.into_iter().next().unwrap()
            }
        };
        let refs = self.place_verses(&p.id);
        let entries = self.entries(&[p.name.clone()]);
        if a.flag("--page") {
            let bible = self.bible_for_page(&a)?;
            self.place_head(&p);
            let vl = self.listing(&refs, &bible, true);
            self.echo(&format!("Named in {} verse{}{}", vl.count, s(vl.count), if vl.span.is_empty() { String::new() } else { format!(", {}", vl.span) }));
            for m in entries.iter().filter(|e| e.work == NAME_MEANINGS) {
                self.echo(&format!("Hitchcock's meaning of the name (1869): “{}”", m.text));
            }
            let others: Vec<String> = entries.iter().filter(|e| e.work != NAME_MEANINGS).map(|d| format!("{} `{}`", d.name, d.id)).collect();
            if !others.is_empty() {
                self.echo(&format!("\nDictionaries: {}", others.join("; ")));
            }
            let sql = "SELECT p.id, p.title, p.verses, count(*) AS together FROM place_verses v JOIN person_verses pv ON pv.book_ord = v.book_ord AND pv.chapter = v.chapter AND pv.verse = v.verse \
                       JOIN people p ON p.id = pv.person_id WHERE v.place_id=? GROUP BY p.id ORDER BY together DESC, p.verses DESC, p.title LIMIT ?";
            let people = self.rows(sql, vec![Sql::Text(p.id.clone()), Sql::Integer(40)], |r| Ok((text(r, "id")?, text(r, "title")?, number(r, "together")?)));
            if !people.is_empty() {
                self.echo("\nPeople named here (in the same verses: not a claim that they were there):");
                for (id, title, together) in &people {
                    self.echo(&format!("- `{id}` {title}, {together} verse{}", s(*together as usize)));
                }
            }
            let there = if self.has_events() { self.events_of("event_places", "place_id", &p.id, None) } else { Vec::new() };
            self.print_events(&there);
            self.print_verses(&vl);
            self.echo(&format!("\n{PLACES_CREDIT}{}{}", if people.is_empty() { String::new() } else { format!("\n{PEOPLE_CREDIT}") }, if there.is_empty() { String::new() } else { format!("\n{EVENTS_CREDIT}") }));
            return Ok(());
        }
        self.place_head(&p);
        let named: Vec<String> = refs.iter().map(|v| ref_text(*v)).collect();
        self.echo(&format!("\nNamed in {} verse{}: {}{}", named.len(), s(named.len()), named.iter().take(40).cloned().collect::<Vec<_>>().join("; "), if named.len() > 40 { format!("; … ({} more)", named.len() - 40) } else { String::new() }));
        if !entries.is_empty() {
            self.echo(&format!("\nDictionary entries: {}", entries.iter().map(|d| format!("`{}`", d.id)).collect::<Vec<_>>().join(", ")));
        }
        self.echo(&format!("\n{PLACES_CREDIT}"));
        Ok(())
    }

    fn person(&self, id: &str) -> Option<Person> {
        self.rows("SELECT * FROM people WHERE id=?", vec![Sql::Text(id.to_string())], person).into_iter().next()
    }

    /// People whose name, title or other names match: exact names first, then the most named.
    fn people_like(&self, name: &str, limit: i64) -> Vec<Person> {
        let like = Sql::Text(format!("%{name}%"));
        let sql = "SELECT * FROM people WHERE name LIKE ? OR title LIKE ? OR aka LIKE ? ORDER BY (lower(name)=lower(?) OR lower(title)=lower(?) OR ','||lower(aka)||',' LIKE ?) DESC, verses DESC LIMIT ?";
        self.rows(sql, vec![like.clone(), like.clone(), like, Sql::Text(name.to_string()), Sql::Text(name.to_string()), Sql::Text(format!("%,{},%", name.to_lowercase())), Sql::Integer(limit)], person)
    }

    pub(crate) fn cmd_people(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("people", words, &[], &[])?;
        let reference = a.one("people", "REF")?;
        let mut seen: Vec<Person> = Vec::new();
        for r in parse(reference)? {
            let Some(ord) = bible::ord(r.book) else { continue };
            for (ch, lo, hi) in chapters(&r) {
                let sql = "SELECT p.*, v.verse FROM person_verses v JOIN people p ON p.id = v.person_id WHERE v.book_ord=? AND v.chapter=? AND v.verse BETWEEN ? AND ? ORDER BY v.verse";
                for (p, verse) in self.rows(sql, vec![Sql::Integer(ord as i64), Sql::Integer(ch as i64), Sql::Integer(lo as i64), Sql::Integer(hi as i64)], |row| Ok((person(row)?, number(row, "verse")?))) {
                    match seen.iter_mut().find(|x| x.id == p.id) {
                        Some(x) => x.here.push((ch, verse)),
                        None => { seen.push(Person { here: vec![(ch, verse)], ..p }); }
                    }
                }
            }
        }
        if seen.is_empty() {
            self.echo(&format!("No people are named in {reference}."));
            return Ok(());
        }
        for p in &seen {
            let vs: Vec<String> = p.here.iter().take(6).map(|(c, v)| format!("{c}:{v}")).collect();
            self.echo(&format!("- {} · v. {}{}", who(p), vs.join(", "), if p.here.len() > 6 { " …" } else { "" }));
        }
        self.echo(&format!("\n{PEOPLE_CREDIT}"));
        Ok(())
    }

    fn parents(&self, x: &str) -> Vec<String> {
        self.rows("SELECT a FROM person_links WHERE kind='parent' AND b=?", vec![Sql::Text(x.to_string())], |r| text(r, "a"))
    }

    /// The person, or a stand-in carrying the name for one the people table lacks.
    fn who_is(&self, x: &str) -> Person {
        self.person(x).unwrap_or_else(|| Person { id: x.to_string(), name: x.to_string(), title: x.to_string(), ..Person::default() })
    }

    /// A person's immediate family, each relative with what the link stands on: parents,
    /// spouses, children (with their other parent), and siblings, full, half or unknown.
    fn family(&self, pid: &str) -> [Vec<Relative>; 4] {
        struct Link { kind: String, a: String, b: String, half: Option<i64>, refs: Vec<String>, given: bool, note: Option<String> }
        let links = self.rows("SELECT * FROM person_links WHERE a=? OR b=?", vec![Sql::Text(pid.to_string()), Sql::Text(pid.to_string())], |r| Ok(Link {
            kind: text(r, "kind")?, a: text(r, "a")?, b: text(r, "b")?, half: opt(r, "half"), refs: opt::<String>(r, "refs").and_then(|x| serde_json::from_str(&x).ok()).unwrap_or_default(), given: opt::<i64>(r, "given").unwrap_or(0) != 0, note: opt::<String>(r, "note").filter(|n| !n.is_empty()),
        }));
        let (mut parents, mut spouses, mut children, mut siblings): (Vec<Relative>, Vec<Relative>, Vec<Relative>, Vec<Relative>) = Default::default();
        let mut stated: BTreeMap<String, Link> = BTreeMap::new();
        for l in links {
            let other = if l.a == pid { l.b.clone() } else { l.a.clone() };
            if l.kind == "sibling" {
                stated.insert(other, l);
                continue;
            }
            let group = if l.kind == "spouse" { &mut spouses } else if l.b == pid { &mut parents } else { &mut children };
            group.push(Relative { who: self.who_is(&other), refs: l.refs, given: l.given, note: l.note, with: None, half: None, via: Vec::new() });
        }
        for c in &mut children {
            c.with = self.parents(&c.who.id).into_iter().find(|p| p != pid);
        }
        let mine: BTreeSet<String> = self.parents(pid).into_iter().collect();
        let mut may: BTreeSet<String> = stated.keys().cloned().collect();
        for p in &mine {
            may.extend(self.rows("SELECT b FROM person_links WHERE kind='parent' AND a=?", vec![Sql::Text(p.clone())], |r| text(r, "b")));
        }
        may.remove(pid);
        for x in may {
            let theirs: BTreeSet<String> = self.parents(&x).into_iter().collect();
            let shared: Vec<String> = mine.intersection(&theirs).cloned().collect();
            let link = stated.remove(&x);
            let half = match link.as_ref().and_then(|l| l.half) {
                Some(h) => Some(h != 0),
                None if shared.len() >= 2 => Some(false),
                None if !shared.is_empty() && mine.len() >= 2 && theirs.len() >= 2 => Some(true),
                None => None,
            };
            let (refs, given, note) = link.map(|l| (l.refs, l.given, l.note)).unwrap_or_default();
            siblings.push(Relative { who: self.who_is(&x), refs, given, note, with: None, half, via: shared });
        }
        let mut out = [parents, spouses, children, siblings];
        for group in &mut out {
            group.sort_by_key(|r| (-r.who.verses, r.who.title.clone()));
        }
        out
    }

    pub(crate) fn cmd_person(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("person", words, &[&["--version", "-v"]], &[&["--page"]])?;
        let name = a.one("person", "NAME")?;
        let p = match self.person(name) {
            Some(p) => p,
            None => {
                let want = name.trim().to_lowercase();
                let mut found: Vec<Person> = self.people_like(name, 20).into_iter().filter(|x| names_of(x).contains(&want)).collect();
                if found.is_empty() {
                    found = self.people_like(name, 12);
                }
                found.sort_by_key(|x| -x.verses);
                if found.is_empty() {
                    return Err(format!("No person called {}.\n", quoted(name)));
                }
                if found.len() > 1 {
                    self.echo(&format!("Several people match {} (most named first):", quoted(name)));
                    for f in &found {
                        self.echo(&format!("- {}", who(f)));
                    }
                    return Ok(());
                }
                found.remove(0)
            }
        };
        let [parents, spouses, children, siblings] = self.family(&p.id);
        if a.flag("--page") {
            let bible = self.bible_for_page(&a)?;
            let divine = DIVINE.iter().find(|(id, _, _)| *id == p.id);
            self.echo(&format!("# {} (`{}`)\n", divine.map_or(p.title.as_str(), |d| d.1), p.id));
            let mut seen: Vec<String> = vec![p.name.to_lowercase()];
            let mut aka: Vec<&str> = Vec::new();
            for x in p.aka.split(',').map(str::trim).filter(|x| !x.is_empty()) {
                if !seen.contains(&x.to_lowercase()) {
                    seen.push(x.to_lowercase());
                    aka.push(x);
                }
            }
            if !aka.is_empty() {
                self.echo(&format!("Also called: {}", aka.join(", ")));
            }
            let verses = self.rows("SELECT book_ord, chapter, verse FROM person_verses WHERE person_id=? ORDER BY book_ord, chapter, verse", vec![Sql::Text(p.id.clone())], |r| Ok((number(r, "book_ord")?, number(r, "chapter")?, number(r, "verse")?)));
            let vl = self.listing(&verses, &bible, divine.is_none());
            self.echo(&format!("Named in {} verse{}{}", thousands(vl.count as i64), s(vl.count), if vl.span.is_empty() { String::new() } else { format!(", {}", vl.span) }));
            let titles: Vec<String> = match divine {
                Some(d) => d.2.iter().map(|t| t.to_string()).collect(),
                None => vec![p.name.clone(), p.title.split(" (").next().unwrap_or("").to_string()],
            };
            let entries = self.entries(&titles);
            for m in entries.iter().filter(|e| e.work == NAME_MEANINGS) {
                self.echo(&format!("Hitchcock's meaning of the name (1869): {}, “{}”", m.title, m.text));
            }
            let others: Vec<String> = entries.iter().filter(|e| e.work != NAME_MEANINGS).map(|d| format!("{} `{}`", d.name, d.id)).collect();
            if !others.is_empty() {
                self.echo(&format!("\nDictionaries: {}", others.join("; ")));
                let n = if divine.is_some() { 0 } else { self.rows("SELECT count(*) AS n FROM people WHERE lower(name)=lower(?) AND id<>?", vec![Sql::Text(p.name.clone()), Sql::Text(p.id.clone())], |r| number(r, "n")).into_iter().next().unwrap_or(0) };
                if n > 0 {
                    self.echo(&format!("({n} other{} called {}: an entry may be about {}.)", s(n as usize), p.name, if n != 1 { "one of them" } else { "the other" }));
                }
            }
            if !(parents.is_empty() && spouses.is_empty() && children.is_empty() && siblings.is_empty()) {
                self.echo(&format!("\nFamily: `st person {}`", p.id));
            }
            let sql = "SELECT p.*, count(*) AS together FROM person_verses v JOIN place_verses pv ON pv.book_ord = v.book_ord AND pv.chapter = v.chapter AND pv.verse = v.verse \
                       JOIN places p ON p.id = pv.place_id WHERE v.person_id=? AND p.lon IS NOT NULL GROUP BY p.id ORDER BY together DESC, p.verses DESC, p.name LIMIT ?";
            let places = self.rows(sql, vec![Sql::Text(p.id.clone()), Sql::Integer(25)], |r| Ok((text(r, "id")?, text(r, "name")?, number(r, "together")?)));
            if !places.is_empty() {
                let (him, he) = match p.gender.as_str() { "Male" => ("him", "he was"), "Female" => ("her", "she was"), _ => ("them", "they were") };
                self.echo(&format!("\nPlaces named alongside {him} (in the same verses: not a claim that {he} there):"));
                for (id, name, together) in &places {
                    self.echo(&format!("- `{id}` {name}, {together} verse{}", s(*together as usize)));
                }
            }
            let took_part = if self.has_events() { self.events_of("event_people", "person_id", &p.id, None) } else { Vec::new() };
            self.print_events(&took_part);
            self.print_verses(&vl);
            self.echo(&format!("\n{PEOPLE_CREDIT}{}", if places.is_empty() { String::new() } else { format!("\n{PLACES_CREDIT}") }));
            return Ok(());
        }
        self.echo(&format!("# {}\n", who(&p)));
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        for x in children.iter().filter_map(|c| c.with.clone()).chain(siblings.iter().flat_map(|sib| sib.via.clone())) {
            let title = self.who_is(&x).title;
            names.insert(x, title);
        }
        let line = |r: &Relative, extra: String| {
            let refs = r.refs.iter().take(4).cloned().collect::<Vec<_>>().join("; ");
            let src = if refs.is_empty() { String::new() } else if r.given { format!(" — {refs}") } else { format!(" — both named in {refs}") };
            format!("- `{}` {}{extra}{src}{}", r.who.id, r.who.title, r.note.as_ref().map(|n| format!("\n  Note: {n}")).unwrap_or_default())
        };
        for (group, label) in [(&parents, "Parents"), (&spouses, "Spouses")] {
            if !group.is_empty() {
                self.echo(&format!("{label}:\n{}", group.iter().map(|r| line(r, String::new())).collect::<Vec<_>>().join("\n")));
            }
        }
        if !children.is_empty() {
            self.echo(&format!("Children:\n{}", children.iter().map(|r| line(r, r.with.as_ref().map(|w| format!(" (by {})", names[w])).unwrap_or_default())).collect::<Vec<_>>().join("\n")));
        }
        if !siblings.is_empty() {
            let extra = |r: &Relative| format!("{}{}", match r.half { Some(true) => " (half)", Some(false) => " (full)", None => "" },
                if !r.via.is_empty() && r.refs.is_empty() { format!(" (through {})", r.via.iter().map(|v| names[v].clone()).collect::<Vec<_>>().join(", ")) } else { String::new() });
            self.echo(&format!("Siblings:\n{}", siblings.iter().map(|r| line(r, extra(r))).collect::<Vec<_>>().join("\n")));
        }
        self.echo(&format!("\n{PEOPLE_CREDIT}"));
        Ok(())
    }

    // ---------------------------------------------------------------- events

    fn has_events(&self) -> bool {
        !self.rows("SELECT 1 AS yes FROM sqlite_master WHERE name='events'", Vec::new(), |r| number(r, "yes")).is_empty()
    }

    fn event(&self, id: &str) -> Option<Event> {
        self.rows("SELECT * FROM events WHERE id=?", vec![Sql::Text(id.trim().to_string())], event).into_iter().next()
    }

    /// The event with this name, or with this title ("The Exodus from Egypt").
    fn event_called(&self, want: &str) -> Option<Event> {
        static THE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^the\s+").unwrap());
        self.event(want).or_else(|| self.event(&slug(want))).or_else(|| self.event(&slug(&THE.replace(want, ""))))
    }

    /// Of a kind when one is asked for; otherwise everything but the periods.
    fn of_kind(found: Vec<Event>, kind: Option<&str>) -> Vec<Event> {
        found.into_iter().filter(|e| match kind { Some(k) => e.kind == k, None => e.kind != "period" }).collect()
    }

    /// The events a person takes part in or that happen at a place, in date order.
    fn events_of(&self, table: &str, column: &str, id: &str, kind: Option<&str>) -> Vec<Event> {
        Self::of_kind(self.rows(&format!("SELECT e.* FROM {table} p JOIN events e ON e.id = p.event_id WHERE p.{column}=? ORDER BY e.seq"), vec![Sql::Text(id.to_string())], event), kind)
    }

    fn events_between(&self, lo: i64, hi: i64, kind: Option<&str>) -> Vec<Event> {
        Self::of_kind(self.rows("SELECT * FROM events WHERE year IS NOT NULL AND lo <= ? AND coalesce(end_year, hi) >= ? ORDER BY seq", vec![Sql::Integer(hi), Sql::Integer(lo)], event), kind)
    }

    /// Events whose title has these words, the more important first, then by date.
    fn events_titled(&self, q: &str, kind: Option<&str>, limit: usize) -> Vec<Event> {
        static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\w']+").unwrap());
        let lower = q.to_lowercase();
        let words: Vec<&str> = WORD.find_iter(&lower).map(|m| m.as_str()).filter(|w| !["the", "of", "a"].contains(w)).collect();
        if words.is_empty() { return Vec::new(); }
        let sql = format!("SELECT * FROM events WHERE {} ORDER BY weight DESC, seq", vec!["lower(title) LIKE ?"; words.len()].join(" AND "));
        let mut found = Self::of_kind(self.rows(&sql, words.iter().map(|w| Sql::Text(format!("%{w}%"))).collect(), event), kind);
        found.truncate(limit);
        found
    }

    /// What `events` answers: the events a range of years, a passage, a person, a place or a
    /// title names, tried in that order; with what was found, in words.
    fn events_for(&self, query: &str, kind: Option<&str>) -> (String, Vec<Event>) {
        let q = query.trim();
        if let Some((lo, hi)) = years(query) {
            return (date_text(lo, Some(hi), false), self.events_between(lo, hi, kind));
        }
        if let Some(refs) = bible::parse(query).filter(|r| !r.is_empty()) {
            let mut ids: Vec<String> = Vec::new();
            for r in &refs {
                let Some(ord) = bible::ord(r.book) else { continue };
                for (ch, lo, hi) in chapters(r) {
                    for id in self.rows("SELECT DISTINCT event_id FROM event_verses WHERE book_ord=? AND chapter=? AND verse BETWEEN ? AND ?", vec![Sql::Integer(ord as i64), Sql::Integer(ch as i64), Sql::Integer(lo as i64), Sql::Integer(hi as i64)], |row| text(row, "event_id")) {
                        if !ids.contains(&id) { ids.push(id); }
                    }
                }
            }
            let mut found: Vec<Event> = Vec::new();
            for id in &ids {
                if let Some(e) = self.event_called(id) {
                    if !found.iter().any(|f| f.id == e.id) && kind.is_none_or(|k| e.kind == k) { found.push(e); }
                }
            }
            found.sort_by_key(|e| e.seq);
            return (refs.iter().map(Ref::to_string).collect::<Vec<_>>().join(", "), found);
        }
        if let Some(p) = self.person(q) {
            return (p.title, self.events_of("event_people", "person_id", &p.id, kind));
        }
        let place = self.places_by(&[q.to_string()]).into_iter().next();
        if let Some(p) = place.as_ref().filter(|p| p.id == q) {
            return (p.name.clone(), self.events_of("event_places", "place_id", &p.id, kind));
        }
        // A name: of the people who go by it, the one the Bible names most.
        let name = q.replace('_', " ").to_lowercase();
        let mut named: Option<Person> = None;
        for p in self.people_like(&name, 100).into_iter().filter(|p| names_of(p).contains(&name)) {
            if named.as_ref().is_none_or(|best| p.verses > best.verses) { named = Some(p); }
        }
        if let Some(p) = named {
            let found = self.events_of("event_people", "person_id", &p.id, kind);
            if !found.is_empty() { return (p.title, found); }
        }
        let titled = self.events_titled(query, kind, 30);
        if !titled.is_empty() {
            return (format!("titles with “{q}”"), titled);
        }
        if let Some(p) = place {
            return (p.name.clone(), self.events_of("event_places", "place_id", &p.id, kind));
        }
        (q.to_string(), Vec::new())
    }

    fn credits(found: &[Event]) -> String {
        let has = |k: &str| found.iter().any(|e| if e.kind == "period" { e.period_of == k } else { e.kind == k });
        [("bible", EVENTS_CREDIT), ("church", CHURCH_CREDIT)].iter().filter(|(k, _)| has(k)).map(|(_, c)| *c).collect::<Vec<_>>().join("\n")
    }

    pub(crate) fn cmd_events(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("events", words, &[&["--kind", "-k"]], &[])?;
        let query = a.one("events", "QUERY")?;
        let kind = a.get("--kind").filter(|k| !k.is_empty());
        if let Some(k) = kind.filter(|k| !["bible", "church", "period"].contains(k)) {
            return Err(format!("Unknown kind {}; choose from bible, church, period\n", quoted(k)));
        }
        if !self.has_events() {
            return Err("This index has no events yet. Run: st index\n".to_string());
        }
        let (what, mut found) = self.events_for(query, kind);
        if found.is_empty() {
            self.echo(&format!("No events found for {what}."));
            return Ok(());
        }
        let mut left_out = 0;
        if found.len() > EVENTS_SHOWN {
            let mut ranked: Vec<&Event> = found.iter().collect();
            ranked.sort_by_key(|e| (-e.weight, e.seq));
            let keep: BTreeSet<String> = ranked.into_iter().take(EVENTS_SHOWN).map(|e| e.id.clone()).collect();
            left_out = found.len() - keep.len();
            found.retain(|e| keep.contains(&e.id));
        }
        self.echo(&format!("Events for {what}:\n"));
        for e in &found {
            let when = if e.proposals.is_empty() { e.date.clone() } else {
                let props: Vec<String> = e.proposals.iter().map(|p| { let y = p["year"].as_i64().unwrap_or(0); format!("{}, {}", year_text(y, truthy(&p["about"]), 0 < y && y < 1000), shown(&p["label"])) }).collect();
                format!("{} (disputed: {})", e.date, props.join("; "))
            };
            self.echo(&format!("- `{}` {} — {when}", e.id, e.title));
        }
        if left_out > 0 {
            self.echo(&format!("\n({left_out} minor events left out: births, deaths and parts of larger events. Narrow the range, or give a passage or person, to see them.)"));
        }
        let dated: Vec<i64> = found.iter().filter_map(|e| e.year).collect();
        if let (Some(lo), Some(hi), true) = (dated.iter().min(), dated.iter().max(), kind != Some("period")) {
            let spans: Vec<String> = self.events_between(*lo, *hi, Some("period")).into_iter().filter(|p| dated.iter().any(|y| p.year.is_some_and(|a| a <= *y) && p.end_year.is_some_and(|z| *y <= z))).map(|p| format!("`{}` {} ({})", p.id, p.title, p.date)).collect();
            if !spans.is_empty() {
                self.echo(&format!("\nPeriods: {}", spans.join("; ")));
            }
        }
        if found.iter().any(|e| e.kind == "bible") {
            self.echo(&format!("\n{CHRONOLOGY}"));
        }
        self.echo(&format!("\n{}", Self::credits(&found)));
        Ok(())
    }

    pub(crate) fn cmd_event(&self, words: &[String]) -> Result<(), Stop> {
        let a = Args::read("event", words, &[], &[])?;
        let eid = a.one("event", "EID")?;
        if !self.has_events() {
            return Err("This index has no events yet. Run: st index\n".to_string());
        }
        let Some(e) = self.event_called(eid) else {
            let like = self.events_titled(eid, None, 10);
            if like.is_empty() {
                return Err(format!("No event {}.\n", quoted(eid)));
            }
            self.echo(&format!("No event {}. Did you mean:", quoted(eid)));
            for x in like {
                self.echo(&format!("- `{}` {} — {}", x.id, x.title, x.date));
            }
            return Ok(());
        };
        self.echo(&format!("# {} (`{}`){}\n", e.title, e.id, match e.kind.as_str() { "church" => " (church history)", "period" => " (a period)", _ => "" }));
        self.echo(&format!("Date: {}{}", e.date, if e.kind == "bible" { ", by Ussher and Jones's chronology" } else { "" }));
        if !e.proposals.is_empty() {
            self.echo("Disputed; the proposals:");
            for p in &e.proposals {
                let y = p["year"].as_i64().unwrap_or(0);
                let when = year_text(y, truthy(&p["about"]), 0 < y && y < 1000);
                self.echo(&if truthy(&p["basis"]) { format!("- {when} — {}: {}", shown(&p["label"]), shown(&p["basis"])) } else { format!("- {when} — {}", shown(&p["label"])) });
            }
        }
        if let Some(note) = e.note.as_ref().filter(|n| !n.is_empty()) {
            self.echo(&format!("\n{note}"));
        }
        let id = Sql::Text(e.id.clone());
        let verses: Vec<Verse> = self.rows("SELECT book_ord, chapter, verse FROM event_verses WHERE event_id=? ORDER BY book_ord, chapter, verse", vec![id.clone()], |r| Ok((number(r, "book_ord")?, number(r, "chapter")?, number(r, "verse")?)));
        if !verses.is_empty() {
            self.echo(&format!("\nVerses ({}):", verses.len()));
            for (book, refs) in by_book(&verses, &self.lengths(verses.iter().map(|v| v.0).collect())) {
                self.echo(&format!("- {book} {}{}", refs.iter().take(12).cloned().collect::<Vec<_>>().join("; "), if refs.len() > 12 { " …" } else { "" }));
            }
        }
        let people: Vec<String> = self.rows("SELECT person_id FROM event_people WHERE event_id=?", vec![id.clone()], |r| text(r, "person_id")).iter().filter_map(|x| self.person(x)).map(|p| format!("`{}` {}", p.id, p.title)).collect();
        if !people.is_empty() {
            self.echo(&format!("\nPeople: {}", people.join("; ")));
        }
        let places: Vec<String> = self.places_by(&self.rows("SELECT place_id FROM event_places WHERE event_id=?", vec![id], |r| text(r, "place_id"))).iter().map(|p| format!("`{}` {}", p.id, p.name)).collect();
        if !places.is_empty() {
            self.echo(&format!("\nPlaces: {}", places.join("; ")));
        }
        if let Some(sources) = &e.sources {
            // A source in a work this reader's agent is not given is left out.
            let seen: Vec<&String> = sources.iter().filter(|x| self.node(x).is_some()).collect();
            if seen.is_empty() {
                self.echo("\nNot in the library: none of its books covers this event.");
            } else {
                self.echo("\nIn the library:");
                for x in seen {
                    self.echo(&format!("- `{x}` {}", self.cite(x, None)));
                }
            }
        }
        if e.kind == "bible" {
            self.echo(&format!("\n{CHRONOLOGY}"));
        }
        self.echo(&format!("\n{}", Self::credits(&[e])));
        Ok(())
    }
}

/// Whether a value of the index's own lists counts as said: not missing, false, 0 or empty.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_written_as_the_original_writes_them() {
        assert_eq!(date_text(-1491, None, true), "c. 1491 BC");
        assert_eq!(date_text(-1055, Some(-1015), false), "1055–1015 BC");
        assert_eq!(date_text(-4, Some(30), false), "4 BC – AD 30");
        assert_eq!(date_text(70, None, false), "AD 70");
        assert_eq!(date_text(1643, Some(1653), false), "1643–1653");
    }

    #[test]
    fn a_range_of_years_is_read_in_each_way_it_may_be_written() {
        assert_eq!(years("-1050..-580"), Some((-1050, -580)));
        assert_eq!(years("1050 BC..580 BC"), Some((-1050, -580)));
        assert_eq!(years("1050..580 BC"), Some((-1050, -580)));
        assert_eq!(years("4 BC..AD 70"), Some((-4, 70)));
        assert_eq!(years("1650 to 1500"), Some((1500, 1650)));
        assert_eq!(years("council"), None);
    }

    #[test]
    fn verses_in_a_row_are_joined_and_a_run_may_cross_a_chapter() {
        let lengths: BTreeMap<(i64, i64), i64> = [((44, 13), 52)].into();
        let verses = [(44, 13, 1), (44, 13, 2), (44, 13, 3), (44, 13, 52), (44, 14, 1), (44, 4, 36)];
        assert_eq!(by_book(&verses, &lengths), vec![("Acts".to_string(), vec!["4:36".to_string(), "13:1–3".to_string(), "13:52–14:1".to_string()])]);
        assert_eq!(span(&verses), "Acts 4–14");
    }

    #[test]
    fn a_title_becomes_the_name_an_event_is_kept_under() {
        assert_eq!(slug("Construction of Solomon's Temple"), "construction-of-solomons-temple");
    }
}
