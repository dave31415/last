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
