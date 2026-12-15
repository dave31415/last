use c_counter::{step, Caller, In, Out, State};
use shared::NumberRequest;

#[test]
fn numbers_are_never_repeated() {
    let mut s = State::default();
    let mut seen = Vec::new();
    for i in 0..50 {
        let (next, out) = step(s, In::Next(Caller(i % 3), NumberRequest));
        s = next;
        match out.as_slice() {
            [Out::NextReply(_, n)] => { assert!(!seen.contains(&n.0)); seen.push(n.0); }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn the_reply_names_its_caller() {
    let (_, out) = step(State::default(), In::Next(Caller(42), NumberRequest));
    assert!(matches!(out.as_slice(), [Out::NextReply(Caller(42), _)]));
}
