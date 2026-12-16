use c_readers__log::{step, Caller, In, Out, State};
use shared::{PeopleAnswer, Event, EventKind, LogOp, LogRequest, PeopleReply, DAY};

fn ask(state: State, now: u64, op: LogOp) -> (State, PeopleReply) {
    let (state, out) = step(state, In::Requests(Caller(2), LogRequest { id: 3, now, op }));
    match out.as_slice() {
        [Out::RequestsReply(Caller(2), r)] => (state, r.clone()), // back to whoever asked
        other => panic!("expected exactly one reply, got {other:?}"),
    }
}

fn record(state: State, now: u64, kind: EventKind, address: &str) -> State {
    ask(state, now, LogOp::Record { kind, address: address.into(), who: "someone".into(), detail: String::new() }).0
}

fn events(state: State, now: u64, days: u64) -> (State, Vec<Event>) {
    let (state, r) = ask(state, now, LogOp::Events { days, most: 200 });
    match r.result {
        Ok(PeopleAnswer::Events(list)) => (state, list),
        other => panic!("{other:?}"),
    }
}

const T: u64 = 1_000 * DAY;

#[test]
fn old_events_are_dropped() {
    let s = record(State::default(), T, EventKind::LoginFailed, "1.1.1.1");
    let s = record(s, T + 89 * DAY, EventKind::LoginFailed, "2.2.2.2");
    let (s, list) = events(s, T + 89 * DAY, 10_000);
    assert_eq!(list.len(), 2, "both are still inside 90 days");
    let s = record(s, T + 91 * DAY, EventKind::LoginFailed, "3.3.3.3");
    let (_, list) = events(s, T + 91 * DAY, 10_000);
    let kept: Vec<&str> = list.iter().map(|e| e.address.as_str()).collect();
    assert_eq!(kept, ["3.3.3.3", "2.2.2.2"], "the event older than 90 days is gone");
}

#[test]
fn counts_sign_ups_today() {
    let s = record(State::default(), T, EventKind::SignUp, "1.1.1.1"); // more than a day ago
    let s = record(s, T + 2 * DAY, EventKind::SignUp, "1.1.1.1");
    let s = record(s, T + 2 * DAY + 10, EventKind::SignUp, "2.2.2.2");
    let s = record(s, T + 2 * DAY + 20, EventKind::SignUpFailed, "1.1.1.1"); // not a sign-up
    let (_, r) = ask(s, T + 2 * DAY + 30, LogOp::SignUpsToday { address: "1.1.1.1".into() });
    assert_eq!(r.result, Ok(PeopleAnswer::SignUps { here: 1, all: 2 }));
}

#[test]
fn newest_first() {
    let s = record(State::default(), T, EventKind::Blocked, "a");
    let s = record(s, T + 5, EventKind::Blocked, "b");
    let s = record(s, T + 9, EventKind::Blocked, "c");
    let s = record(s, T + 9, EventKind::Blocked, "d");
    let (s, list) = events(s, T + 10, 30);
    assert_eq!(list.iter().map(|e| e.address.as_str()).collect::<Vec<_>>(), ["d", "c", "b", "a"], "of two in the same second, the later first");
    let (_, r) = ask(s, T + 10, LogOp::Events { days: 30, most: 2 });
    assert!(matches!(r.result, Ok(PeopleAnswer::Events(l)) if l.len() == 2 && l[0].address == "d"));
}

#[test]
fn long_fields_are_cut() {
    let long = "x".repeat(1000);
    let (s, _) = ask(State::default(), T, LogOp::Record { kind: EventKind::SignUpFailed, address: long.clone(), who: format!("  {long}  "), detail: long.clone() });
    let (_, list) = events(s, T + 1, 1);
    let e = &list[0];
    assert_eq!((e.address.len(), e.who.len(), e.detail.len()), (64, 200, 300));
}

fn attempt(state: State, now: u64, address: &str, username: &str) -> (State, bool) {
    let (state, r) = ask(state, now, LogOp::Try { address: address.into(), who: "someone".into(), username: username.into() });
    match r.result {
        Ok(PeopleAnswer::Done) => (state, true),
        Err(why) if why == "Too many failed attempts. Try again in a few minutes." => (state, false),
        other => panic!("{other:?}"),
    }
}

fn not_a_failure(state: State, now: u64, address: &str, username: &str) -> State {
    ask(state, now, LogOp::NotAFailure { address: address.into(), username: username.into() }).0
}

#[test]
fn too_many_failures_are_refused_for_a_while() {
    let mut s = State::default();
    for i in 0..10 {
        let (next, allowed) = attempt(s, T + i, "1.1.1.1", "david");
        assert!(allowed, "try {i} is allowed");
        s = next;
    }
    // The eleventh is refused, and so are those after it; another address is not.
    for i in 10..14 {
        let (next, allowed) = attempt(s, T + i, "1.1.1.1", "david");
        assert!(!allowed, "try {i} is refused");
        s = next;
    }
    let (s, allowed) = attempt(s, T + 20, "2.2.2.2", "david");
    assert!(allowed);
    // The owner is told once, not once for each refusal.
    let (s, list) = events(s, T + 20, 1);
    let blocked: Vec<&Event> = list.iter().filter(|e| e.kind == EventKind::Blocked).collect();
    assert_eq!((blocked.len(), blocked[0].address.as_str(), blocked[0].detail.as_str()), (1, "1.1.1.1", "10 failures in 15 minutes"));
    // Still refused while the failures are less than fifteen minutes old; allowed after.
    let (s, allowed) = attempt(s, T + 15 * 60, "1.1.1.1", "david");
    assert!(!allowed);
    let (_, allowed) = attempt(s, T + 15 * 60 + 11, "1.1.1.1", "david");
    assert!(allowed);
}

#[test]
fn a_success_is_not_a_failure() {
    // Twenty sign-ins that work, one after another, are never refused.
    let mut s = State::default();
    for i in 0..20 {
        let (next, allowed) = attempt(s, T + i, "1.1.1.1", "David ");
        assert!(allowed);
        s = not_a_failure(next, T + i, "1.1.1.1", "david");
    }
    // Nine failures at someone else's account, then a sign-in at one's own: the nine still
    // count, so having an account gives no more guesses.
    for i in 0..9 {
        s = attempt(s, T + 100 + i, "1.1.1.1", "eve").0;
    }
    let (s, allowed) = attempt(s, T + 110, "1.1.1.1", "david");
    assert!(allowed);
    let s = not_a_failure(s, T + 110, "1.1.1.1", "david");
    let (s, allowed) = attempt(s, T + 111, "1.1.1.1", "eve");
    assert!(allowed, "the tenth");
    let (s, allowed) = attempt(s, T + 112, "1.1.1.1", "eve");
    assert!(!allowed, "the eleventh");
    // A good invitation code or sign-up answer takes back only the one try just made.
    let s = attempt(s, T + 113, "3.3.3.3", "").0;
    let s = attempt(s, T + 114, "3.3.3.3", "").0;
    let mut s = not_a_failure(s, T + 114, "3.3.3.3", "");
    for i in 0..9 {
        let (next, allowed) = attempt(s, T + 115 + i, "3.3.3.3", "");
        assert!(allowed, "one earlier failure and {i} more");
        s = next;
    }
    assert!(!attempt(s, T + 130, "3.3.3.3", "").1);
}
