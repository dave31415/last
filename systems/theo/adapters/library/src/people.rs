// The people the Bible names and their families, with real fields. Ported from the original's
// `st/index/people.py`, rule for rule: which person a name means, who counts as a brother or
// sister and whether a half one, how many ancestors and descendants are known.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, Row};
use shared::{BiblePerson, DictionaryEntry, Family, PersonHere, PersonPage, Reference, Relative};

use crate::catalog::Catalog;
use crate::index::{self, number, text};
use crate::{events, places, verselist};

/// The dictionary of what names mean: a page shows it apart.
const NAME_MEANINGS: &str = "hitchcock";
/// God, Jesus and the Holy Spirit, whom the data counts among the people: named in much of the
/// Bible, so their pages give the count of verses, not the list. Each has the title on the page
/// and the titles their dictionary entries are under.
const DIVINE: [(&str, &str, &[&str]); 3] = [
    ("god_1324", "God (Yahweh)", &["God", "Jehovah", "Jah", "Lord"]),
    ("jesus_905", "Jesus Christ", &["Jesus", "Jesus Christ", "Christ", "Messiah", "Son of God"]),
    ("holy_spirit_7400", "Holy Spirit", &["Holy Spirit", "Holy Ghost", "Spirit", "Comforter"]),
];

fn person(r: &Row) -> rusqlite::Result<BiblePerson> {
    Ok(BiblePerson { id: text(r, "id")?, name: text(r, "name")?, title: text(r, "title")?, aka: text(r, "aka")?, gender: text(r, "gender")?, verses: number(r, "verses")?.max(0) as u32 })
}

pub fn get(db: &Connection, id: &str) -> Option<BiblePerson> {
    index::one(db, "SELECT * FROM people WHERE id=?", [id], person)
}

/// People whose name, title or other names match: exact names first, then the most named.
pub fn search(db: &Connection, name: &str, limit: u32) -> Vec<BiblePerson> {
    let like = format!("%{name}%");
    let sql = "SELECT * FROM people WHERE name LIKE ?1 OR title LIKE ?1 OR aka LIKE ?1 ORDER BY (lower(name)=lower(?2) OR lower(title)=lower(?2) OR ','||lower(aka)||',' LIKE ?3) DESC, verses DESC LIMIT ?4";
    index::all(db, sql, rusqlite::params![like, name, format!("%,{},%", name.to_lowercase()), limit], person)
}

/// Every name a person goes by, in lower case: 'Jacob (Israel)' gives jacob (israel), jacob, israel.
fn names_of(p: &BiblePerson) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = [p.name.to_lowercase(), p.title.to_lowercase(), p.title.split(" (").next().unwrap_or("").to_lowercase()].into();
    out.extend(p.aka.split(',').map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()));
    out
}

/// An id, or a name: of the people who go by it, the one the Bible names most often ('Jacob' is
/// the patriarch, whom the data calls Israel, not Joseph's grandfather).
pub fn resolve(db: &Connection, want: &str) -> Option<BiblePerson> {
    if let Some(p) = get(db, want.trim()) {
        return Some(p);
    }
    let name = want.trim().replace('_', " ").to_lowercase();
    let mut best: Option<BiblePerson> = None;
    for p in search(db, &name, 100).into_iter().filter(|p| names_of(p).contains(&name)) {
        if best.as_ref().is_none_or(|b| p.verses > b.verses) {
            best = Some(p);
        }
    }
    best
}

struct Link {
    kind: String,
    a: String,
    b: String,
    half: Option<bool>,
    refs: Vec<String>,
    given: bool,
    note: Option<String>,
}

fn links(db: &Connection, id: &str) -> Vec<Link> {
    index::all(db, "SELECT * FROM person_links WHERE a=?1 OR b=?1", [id], |r| {
        Ok(Link { kind: text(r, "kind")?, a: text(r, "a")?, b: text(r, "b")?, half: r.get::<_, Option<i64>>("half")?.map(|h| h != 0), refs: serde_json::from_str(&text(r, "refs")?).unwrap_or_default(), given: number(r, "given")? != 0, note: r.get("note")? })
    })
}

fn parents(db: &Connection, of: &str) -> Vec<String> {
    index::all(db, "SELECT a FROM person_links WHERE kind='parent' AND b=?", [of], |r| text(r, "a"))
}

/// The person, or a stand-in carrying the id for one the people table lacks.
fn who(db: &Connection, id: &str) -> BiblePerson {
    get(db, id).unwrap_or_else(|| BiblePerson { id: id.to_string(), name: id.to_string(), title: id.to_string(), aka: String::new(), gender: String::new(), verses: 0 })
}

/// Whether a brother or sister is a half one: as the data says, or else from the parents known
/// (both shared: full; one shared and the others known to differ: half), or not known.
fn half(explicit: Option<&Link>, mine: &BTreeSet<String>, theirs: &BTreeSet<String>) -> Option<bool> {
    if let Some(said) = explicit.and_then(|l| l.half) {
        return Some(said);
    }
    let shared = mine.intersection(theirs).count();
    if shared >= 2 {
        Some(false)
    } else if shared > 0 && mine.len() >= 2 && theirs.len() >= 2 {
        Some(true)
    } else {
        None
    }
}

/// How many people are reached from one by taking a step (to parents, or to children) over and
/// over, each counted once however many lines lead to them.
fn reach(step: &BTreeMap<String, BTreeSet<String>>, from: &str) -> u32 {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut todo = vec![from];
    while let Some(at) = todo.pop() {
        for next in step.get(at).into_iter().flatten() {
            if seen.insert(next) {
                todo.push(next);
            }
        }
    }
    seen.remove(from);
    seen.len() as u32
}

/// One person and their immediate family, each relative with the evidence for the tie:
/// parents; spouses; children, each with their other parent; brothers and sisters, full, half
/// or unknown, found through shared parents and the ties the data gives.
pub fn family(db: &Connection, id: &str) -> Option<Family> {
    let me = get(db, id)?;
    let relative = |other: &str, link: Option<&Link>| Relative {
        person: who(db, other), ancestors: 0, descendants: 0,
        references: link.map(|l| l.refs.clone()).unwrap_or_default(), stated: link.is_some_and(|l| l.given), note: link.and_then(|l| l.note.clone()),
        with: None, half: None, via: Vec::new(),
    };
    let (mut parents_, mut spouses, mut children, mut siblings) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut said_siblings: BTreeMap<String, Link> = BTreeMap::new();
    for l in links(db, id) {
        let other = if l.a == id { l.b.clone() } else { l.a.clone() };
        match l.kind.as_str() {
            "sibling" => {
                said_siblings.insert(other, l);
            }
            "spouse" => spouses.push(relative(&other, Some(&l))),
            _ if l.b == id => parents_.push(relative(&other, Some(&l))),
            _ => children.push(relative(&other, Some(&l))),
        }
    }
    for c in &mut children {
        c.with = parents(db, &c.person.id).into_iter().find(|p| p != id);
    }
    let mine: BTreeSet<String> = parents(db, id).into_iter().collect();
    // Everyone who may be a brother or sister: those the data says, and my parents' other children.
    let mut candidates: BTreeSet<String> = said_siblings.keys().cloned().collect();
    for p in &mine {
        candidates.extend(index::all(db, "SELECT b FROM person_links WHERE kind='parent' AND a=?", [p.as_str()], |r| text(r, "b")));
    }
    candidates.remove(id);
    for s in &candidates {
        let theirs: BTreeSet<String> = parents(db, s).into_iter().collect();
        let said = said_siblings.get(s);
        let mut r = relative(s, said);
        r.half = half(said, &mine, &theirs);
        r.via = mine.intersection(&theirs).cloned().collect();
        siblings.push(r);
    }
    // How many ancestors and descendants of each the data knows, through fathers and mothers alike.
    let (mut up, mut down): (BTreeMap<String, BTreeSet<String>>, BTreeMap<String, BTreeSet<String>>) = Default::default();
    for (a, b) in index::all(db, "SELECT a, b FROM person_links WHERE kind='parent'", [], |r| Ok((text(r, "a")?, text(r, "b")?))) {
        up.entry(b.clone()).or_default().insert(a.clone());
        down.entry(a).or_default().insert(b);
    }
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for group in [&mut parents_, &mut spouses, &mut children, &mut siblings] {
        // The most named first.
        group.sort_by(|x, y| y.person.verses.cmp(&x.person.verses).then_with(|| x.person.title.cmp(&y.person.title)));
        for r in group.iter_mut() {
            (r.ancestors, r.descendants) = (reach(&up, &r.person.id), reach(&down, &r.person.id));
            for x in r.with.iter().chain(&r.via) {
                names.entry(x.clone()).or_insert_with(|| who(db, x).title);
            }
        }
    }
    Some(Family { ancestors: reach(&up, id), descendants: reach(&down, id), person: me, parents: parents_, spouses, children, siblings, names: names.into_iter().collect() })
}

/// The people a passage names, in the order they first appear, each with the verses there.
pub fn in_passage(db: &Connection, reference: &Reference) -> Vec<PersonHere> {
    let mut out: Vec<PersonHere> = Vec::new();
    for (book, ch, lo, hi) in verselist::ranges_of(reference) {
        let sql = "SELECT p.*, v.verse AS at FROM person_verses v JOIN people p ON p.id = v.person_id WHERE v.book_ord=?1 AND v.chapter=?2 AND v.verse BETWEEN ?3 AND ?4 ORDER BY v.verse";
        for (p, verse) in index::all(db, sql, [book, ch, lo, hi], |r| Ok((person(r)?, number(r, "at")? as u32))) {
            match out.iter_mut().find(|have| have.person.id == p.id) {
                Some(have) => have.here.push((ch, verse)),
                None => out.push(PersonHere { person: p, here: vec![(ch, verse)] }),
            }
        }
    }
    out
}

/// The Bible dictionaries' entries under any of these titles, matched without regard to case:
/// by dictionary, then in the order the titles are given. Every one, whoever may see it.
pub fn dictionary_entries(db: &Connection, catalog: &Catalog, titles: &[String]) -> Vec<DictionaryEntry> {
    let mut want: Vec<String> = Vec::new();
    for t in titles.iter().filter(|t| !t.trim().is_empty()).map(|t| t.to_lowercase()) {
        if !want.contains(&t) {
            want.push(t);
        }
    }
    if want.is_empty() {
        return Vec::new();
    }
    let marks = vec!["?"; want.len()].join(",");
    let sql = format!("SELECT n.id, n.work_id, n.title, n.text, w.author FROM nodes n JOIN works w ON w.id = n.work_id WHERE w.category='reference' AND n.level='Entry' AND lower(n.title) IN ({marks})");
    let mut rows = index::all(db, &sql, rusqlite::params_from_iter(want.iter()), |r| Ok((text(r, "id")?, text(r, "work_id")?, text(r, "title")?, text(r, "text")?, text(r, "author")?)));
    let place_of = |title: &str| want.iter().position(|w| *w == title.to_lowercase()).unwrap_or(want.len());
    rows.sort_by(|x, y| (&x.1, place_of(&x.2), &x.0).cmp(&(&y.1, place_of(&y.2), &y.0)));
    rows.into_iter().map(|(id, work, title, said, author)| DictionaryEntry {
        place: id, by: author.split_whitespace().last().unwrap_or("").to_string(), title,
        meaning: (work == NAME_MEANINGS).then_some(said), marks: catalog.marks(&work), work,
    }).collect()
}

/// The person's other names, each once whatever its case ('Master', 'master': Master).
fn other_names(p: &BiblePerson) -> Vec<String> {
    let mut seen = vec![p.name.to_lowercase()];
    let mut out = Vec::new();
    for a in p.aka.split(',').map(str::trim).filter(|a| !a.is_empty()) {
        if !seen.contains(&a.to_lowercase()) {
            seen.push(a.to_lowercase());
            out.push(a.to_string());
        }
    }
    out
}

/// Everything a person's page shows.
pub fn page(db: &Connection, catalog: &Catalog, want: &str, bible: &str) -> Option<PersonPage> {
    let mut me = resolve(db, want)?;
    let divine = DIVINE.iter().find(|(id, _, _)| *id == me.id);
    let titles: Vec<String> = match divine {
        Some((_, _, titles)) => titles.iter().map(|t| t.to_string()).collect(),
        None => vec![me.name.clone(), me.title.split(" (").next().unwrap_or("").to_string()],
    };
    // How many others go by the name (ten Josephs: 9 for each).
    let namesakes = if divine.is_some() { 0 } else { index::one(db, "SELECT count(*) AS n FROM people WHERE lower(name)=lower(?1) AND id<>?2", [me.name.as_str(), me.id.as_str()], |r| number(r, "n")).unwrap_or(0) as u32 };
    let has_family = family(db, &me.id).is_some_and(|f| !(f.parents.is_empty() && f.spouses.is_empty() && f.children.is_empty() && f.siblings.is_empty()));
    let verses = verselist::verses_of(db, "person_verses", "person_id", &me.id);
    let other_names = other_names(&me);
    if let Some((_, title, _)) = divine {
        me.title = title.to_string();
    }
    Some(PersonPage {
        other_names, divine: divine.is_some(), namesakes, entries: dictionary_entries(db, catalog, &titles), family: has_family,
        places: places::named_with_person(db, &me.id), verse_list: verselist::listing(db, catalog, &verses, bible, divine.is_none()), events: events::for_person(db, &me.id, None), person: me,
    })
}
