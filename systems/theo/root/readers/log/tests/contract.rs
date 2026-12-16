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
    let (s, list) = events(s, T + 10, 30);
    assert_eq!(list.iter().map(|e| e.address.as_str()).collect::<Vec<_>>(), ["c", "b", "a"]);
    let (_, r) = ask(s, T + 10, LogOp::Events { days: 30, most: 2 });
    assert!(matches!(r.result, Ok(PeopleAnswer::Events(l)) if l.len() == 2 && l[0].address == "c"));
}

#[test]
fn long_fields_are_cut() {
    let long = "x".repeat(1000);
    let (s, _) = ask(State::default(), T, LogOp::Record { kind: EventKind::SignUpFailed, address: long.clone(), who: format!("  {long}  "), detail: long.clone() });
    let (_, list) = events(s, T + 1, 1);
    let e = &list[0];
    assert_eq!((e.address.len(), e.who.len(), e.detail.len()), (64, 200, 300));
}
