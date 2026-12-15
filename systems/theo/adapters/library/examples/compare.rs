// Compare this adapter with what the original's own rules give on the same inputs.
//
//     cargo run --example compare -- <data folder> <expected.json>
//
// expected.json is written by running the original's Python on the same index: what it reads a
// typed reference as, how it cites and lists as a source each of a sample of divisions, what it
// finds written on a passage, and each book's introductions. Every difference is printed.

use std::path::Path;

use serde_json::Value;
use shared::{Library, WrittenKind};
use theo_library::IndexLibrary;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let lib = IndexLibrary::open(Path::new(&args[1])).expect("the library opens");
    let expected: Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).expect("expected.json")).expect("JSON");
    let (mut same, mut differ) = (0, 0);
    let mut check = |what: &str, about: &str, ours: Value, theirs: &Value| {
        if ours == *theirs {
            same += 1;
        } else {
            differ += 1;
            if differ <= 60 {
                println!("{what} {about}\n   original: {theirs}\n   here:     {ours}");
            }
        }
    };
    for (typed, theirs) in expected["understand"].as_object().unwrap() {
        check("understand", typed, lib.understand(typed).map_or(Value::Null, |r| Value::from(r.written)), theirs);
    }
    for (place, theirs) in expected["cite"].as_object().unwrap() {
        check("cite", place, lib.citation(place).map_or(Value::Null, Value::from), theirs);
    }
    for (place, theirs) in expected["source"].as_object().unwrap() {
        check("source", place, lib.source_line(place).map_or(Value::Null, Value::from), theirs);
    }
    for (reference, theirs) in expected["on"].as_object().unwrap() {
        let r = lib.understand(reference).expect("a reference");
        check("on", reference, Value::from(lib.written_on(&r).into_iter().map(|w| w.place).collect::<Vec<_>>()), theirs);
    }
    for (book, theirs) in expected["intros"].as_object().unwrap() {
        let found = lib.introductions_to(book);
        let places = |kind: WrittenKind| Value::from(found.iter().filter(|w| w.kind == kind).map(|w| w.place.clone()).collect::<Vec<_>>());
        check("introductions", book, places(WrittenKind::Introduction), &theirs["intros"]);
        check("dictionary", book, places(WrittenKind::Dictionary), &theirs["dictionary"]);
        let sections: Vec<Value> = found.iter().filter(|w| w.kind == WrittenKind::Section).map(|w| Value::from(vec![w.on.clone(), w.text.clone()])).collect();
        check("sections", book, Value::from(sections), &theirs["sections"]);
    }
    println!("{same} the same, {differ} different");
}
