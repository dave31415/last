use c_counter::{issued, step, Caller, In, Out, State};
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

/// There is no message that asks the counter how many it has given out, so the view is checked
/// against the answers it gives: after each one, what it publishes is the number it just gave.
#[test]
fn publishes_how_many_were_given_out() {
    let mut s = State::default();
    assert_eq!(issued(&s).0, 0);
    for _ in 0..5 {
        let (next, out) = step(s, In::Next(Caller(1), NumberRequest));
        s = next;
        assert!(matches!(out.as_slice(), [Out::NextReply(_, n)] if n.0 == issued(&s).0), "{out:?}");
    }
    assert_eq!(issued(&s).0, 5);
}
