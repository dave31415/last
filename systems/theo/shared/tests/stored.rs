// What `shared::stored` promises about bytes that outlive the code that wrote them.

use shared::stored::{bring_back, keep};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Default)]
struct Old {
    name: String,
    count: u64,
}
shared::stored!(struct Old { name, count });

/// The same struct later: one field added, one taken away.
#[derive(Debug, Clone, PartialEq)]
struct Newer {
    name: String,
    seen: BTreeSet<u32>,
    note: Option<String>,
}
shared::stored!(struct Newer { name, seen, note });

/// The same struct with a new field that cannot start empty.
#[derive(Debug, PartialEq)]
struct Stricter {
    name: String,
    kind: Kind,
}
shared::stored!(struct Stricter { name, kind });

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Id(u64);
shared::stored!(struct Id(a));

#[derive(Debug, Clone, PartialEq)]
struct Nothing;
shared::stored!(struct Nothing;);

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Plain,
    Pair(Id, i64),
    Full { who: Id, words: Vec<String> },
}
shared::stored!(enum Kind { Plain, Pair(a, b), Full { who, words } });

/// The same enum later: put in another order, one variant gone.
#[derive(Debug, PartialEq)]
enum KindLater {
    Full { who: Id, words: Vec<String> },
    Plain,
}
shared::stored!(enum KindLater { Full { who, words }, Plain });

#[derive(Debug, Clone, PartialEq)]
struct Everything {
    numbers: (u8, u16, u32, u64, ),
    signed: Vec<i64>,
    size: usize,
    yes: bool,
    letter: char,
    map: BTreeMap<Id, Kind>,
    queue: VecDeque<Option<Kind>>,
    fixed: [u8; 4],
    boxed: Box<Old>,
    nothing: Nothing,
}
shared::stored!(struct Everything { numbers, signed, size, yes, letter, map, queue, fixed, boxed, nothing });

fn everything() -> Everything {
    Everything {
        numbers: (u8::MAX, u16::MAX, u32::MAX, u64::MAX),
        signed: vec![0, -1, 1, i64::MIN, i64::MAX],
        size: 300,
        yes: true,
        letter: 'λ',
        map: BTreeMap::from([(Id(1), Kind::Plain), (Id(2), Kind::Pair(Id(7), -40)), (Id(3), Kind::Full { who: Id(9), words: vec!["grace".into(), "".into()] })]),
        queue: VecDeque::from([None, Some(Kind::Plain)]),
        fixed: [1, 2, 3, 4],
        boxed: Box::new(Old { name: "Lydia".into(), count: 3 }),
        nothing: Nothing,
    }
}

#[test]
fn what_is_kept_comes_back_the_same() {
    let before = everything();
    let after: Everything = bring_back(&keep(&before)).unwrap();
    assert_eq!(after, before);
}

#[test]
fn bytes_from_before_a_field_existed_load_with_the_field_empty() {
    let bytes = keep(&Old { name: "Lydia".into(), count: 3 });
    let later: Newer = bring_back(&bytes).unwrap();
    assert_eq!(later, Newer { name: "Lydia".into(), seen: BTreeSet::new(), note: None });
}

#[test]
fn bytes_with_a_field_that_is_gone_load_without_it() {
    let bytes = keep(&Newer { name: "Lydia".into(), seen: BTreeSet::from([4]), note: Some("x".into()) });
    let earlier: Old = bring_back(&bytes).unwrap();
    assert_eq!(earlier, Old { name: "Lydia".into(), count: 0 });
}

#[test]
fn a_new_field_that_cannot_start_empty_fails_and_says_which() {
    let bytes = keep(&Old { name: "Lydia".into(), count: 3 });
    let lost = bring_back::<Stricter>(&bytes).unwrap_err();
    assert!(lost.0.contains("Stricter") && lost.0.contains("`kind`"), "{}", lost.0);
}

#[test]
fn an_enum_is_kept_by_the_names_of_its_variants() {
    let full = Kind::Full { who: Id(9), words: vec!["a".into()] };
    assert_eq!(bring_back::<KindLater>(&keep(&full)).unwrap(), KindLater::Full { who: Id(9), words: vec!["a".into()] });
    assert_eq!(bring_back::<KindLater>(&keep(&Kind::Plain)).unwrap(), KindLater::Plain);
    let lost = bring_back::<KindLater>(&keep(&Kind::Pair(Id(1), 2))).unwrap_err();
    assert!(lost.0.contains("Pair") && lost.0.contains("KindLater"), "{}", lost.0);
}

#[test]
fn damaged_bytes_fail_and_never_panic() {
    let bytes = keep(&everything());
    for cut in 0..bytes.len() {
        assert!(bring_back::<Everything>(&bytes[..cut]).is_err(), "cut at {cut} loaded");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(bring_back::<Everything>(&longer).is_err());
    // Every single byte changed, one at a time: it may load as something else or fail, but it returns.
    for at in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[at] ^= 0xff;
        let _ = bring_back::<Everything>(&changed);
    }
    // A count far larger than what follows is refused before any room is set aside for it.
    assert!(bring_back::<Vec<u64>>(&[0xff, 0xff, 0xff, 0xff, 0x0f]).is_err());
}

// A state that holds tables: the rows are kept one at a time.

use shared::Stored;
use shared::stored::{Row, Table};

#[derive(Debug, Default)]
struct Shelf {
    last: u32,
    books: Table<(String, u32), Old>,
    marks: Table<Id, bool>,
}
shared::stored!(struct Shelf { last } tables { books, marks });

fn book(name: &str) -> Old {
    Old { name: name.into(), count: 1 }
}

fn shelf() -> Shelf {
    let mut shelf = Shelf { last: 7, ..Shelf::default() };
    for (n, name) in ["Acts", "Romans", "Jude"].iter().enumerate() {
        shelf.books.insert(("nt".into(), n as u32), book(name));
    }
    shelf.marks.insert(Id(4), true);
    shelf
}

fn key<K: Stored>(key: K) -> Vec<u8> {
    keep(&key)
}

#[test]
fn only_the_rows_that_changed_are_asked_to_be_kept() {
    let mut shelf = shelf();
    assert_eq!(shelf.take_rows().len(), 4);
    assert_eq!(shelf.take_rows(), [], "asked once, they are not given again");

    // One row put in, one changed, one taken out, one only read: three rows to keep, one of them a removal.
    shelf.books.insert(("nt".into(), 9), book("James"));
    shelf.books.get_mut(&("nt".into(), 0)).unwrap().count = 28;
    assert_eq!(shelf.books.remove(&("nt".into(), 2)), Some(book("Jude")));
    assert_eq!(shelf.books.get(&("nt".into(), 1)), Some(&book("Romans")));
    assert_eq!(shelf.books.remove(&("ot".into(), 0)), None);
    assert_eq!(
        shelf.take_rows(),
        [
            Row { table: "books", key: key((String::from("nt"), 0u32)), value: Some(keep(&Old { name: "Acts".into(), count: 28 })) },
            Row { table: "books", key: key((String::from("nt"), 2u32)), value: None },
            Row { table: "books", key: key((String::from("nt"), 9u32)), value: Some(keep(&book("James"))) },
        ]
    );
    // A row put in and taken out again before anyone asked is one removal: whatever is kept under it goes.
    shelf.marks.insert(Id(5), false);
    shelf.marks.remove(&Id(5));
    shelf.marks.retain(|id, _| *id != Id(4));
    assert_eq!(shelf.take_rows(), [Row { table: "marks", key: key(Id(4)), value: None }, Row { table: "marks", key: key(Id(5)), value: None }]);
}

#[test]
fn a_state_with_tables_comes_back_from_its_bytes_and_its_rows() {
    let before = shelf();
    // The state's own bytes leave the tables out.
    let mut after: Shelf = bring_back(&keep(&before)).unwrap();
    assert_eq!((after.last, after.books.len(), after.marks.len()), (7, 0, 0));
    for row in before.rows() {
        after.put_row(row.table, &row.key, &row.value.unwrap()).unwrap();
    }
    assert_eq!(after.rows(), before.rows());
    assert_eq!(after.books.range(("nt".into(), 1)..).map(|(_, b)| b.name.as_str()).collect::<Vec<_>>(), ["Romans", "Jude"]);
    // Being given its rows back is not a change to keep.
    assert_eq!(after.take_rows(), []);
}

#[test]
fn rows_that_do_not_fit_fail_and_say_where() {
    let mut shelf = shelf();
    let lost = shelf.put_row("drafts", &[0], &[0]).unwrap_err();
    assert!(lost.0.contains("Shelf") && lost.0.contains("`drafts`"), "{}", lost.0);
    let lost = shelf.put_row("books", &key((String::from("nt"), 1u32)), &[0xff]).unwrap_err();
    assert!(lost.0.contains("Shelf") && lost.0.contains("books"), "{}", lost.0);
    let lost = shelf.put_row("books", &[0xff], &keep(&book("Acts"))).unwrap_err();
    assert!(lost.0.contains("key"), "{}", lost.0);
    // A state with no tables takes no rows.
    assert!(everything().put_row("books", &[0], &[0]).is_err());
    assert_eq!(everything().rows(), []);
}

/// The same state before `books` became a table: it was kept whole.
#[derive(Debug, Default)]
struct ShelfBefore {
    last: u32,
    books: BTreeMap<(String, u32), Old>,
}
shared::stored!(struct ShelfBefore { last, books });

#[test]
fn what_was_kept_whole_does_not_load_as_a_table() {
    let bytes = keep(&ShelfBefore { last: 7, books: BTreeMap::from([(("nt".into(), 0), book("Acts"))]) });
    // Loading it would quietly lose the books. It fails, and says which.
    let lost = bring_back::<Shelf>(&bytes).unwrap_err();
    assert!(lost.0.contains("Shelf") && lost.0.contains("`books`") && lost.0.contains("now a table"), "{}", lost.0);
}
