use c_readers__site::{step, Caller, In, Out, State};
use shared::{PeopleAnswer, PeopleReply, SiteOp, SiteRequest};

fn ask(state: State, op: SiteOp) -> (State, PeopleReply) {
    let (state, out) = step(state, In::Requests(Caller(0), SiteRequest { id: 7, now: 1_000, op }));
    match out.as_slice() {
        [Out::RequestsReply(Caller(0), r)] => (state, r.clone()),
        other => panic!("expected exactly one reply, got {other:?}"),
    }
}

fn limit(state: State, key: &str) -> (State, i64) {
    let (state, r) = ask(state, SiteOp::Limit(key.into()));
    match r.result {
        Ok(PeopleAnswer::Number(n)) => (state, n),
        other => panic!("{other:?}"),
    }
}

#[test]
fn limits_change_all_or_nothing() {
    let s = State::default();
    let (s, r) = ask(s, SiteOp::SetLimits(vec![("signups_per_day".into(), 50), ("max_active".into(), 99)]));
    assert_eq!(r.result, Err("Answers at once must be between 1 and 50.".into()));
    let (s, n) = limit(s, "signups_per_day");
    assert_eq!(n, 20, "the valid value sent alongside the refused one was not applied");
    let (s, r) = ask(s, SiteOp::SetLimits(vec![("signups_per_day".into(), 50), ("nonsense".into(), 1)]));
    assert!(r.result.is_err());
    let (s, n) = limit(s, "signups_per_day");
    assert_eq!(n, 20);
    let (s, r) = ask(s, SiteOp::SetLimits(vec![("signups_per_day".into(), 50), ("max_active".into(), 8)]));
    assert_eq!(r.result, Ok(PeopleAnswer::Done));
    let (s, a) = limit(s, "signups_per_day");
    let (_, b) = limit(s, "max_active");
    assert_eq!((a, b), (50, 8));
}

#[test]
fn unset_limits_have_defaults() {
    let (s, a) = limit(State::default(), "signups_per_address");
    let (s, b) = limit(s, "signups_per_day");
    let (s, c) = limit(s, "max_active");
    assert_eq!((a, b, c), (3, 20, 5));
    let (_, r) = ask(s, SiteOp::Limits);
    match r.result {
        Ok(PeopleAnswer::Limits(all)) => assert!(all.iter().all(|l| l.value == l.default) && all.len() == 3),
        other => panic!("{other:?}"),
    }
}

#[test]
fn unset_settings_are_empty() {
    let (s, r) = ask(State::default(), SiteOp::Setting("anything".into()));
    assert_eq!(r.result, Ok(PeopleAnswer::Text(String::new())));
    let (s, r) = ask(s, SiteOp::SiteUrl);
    assert_eq!(r.result, Ok(PeopleAnswer::Text(String::new())));
    let (s, _) = ask(s, SiteOp::SetSetting("site_url".into(), "https://theo.example/".into()));
    let (_, r) = ask(s, SiteOp::SiteUrl);
    assert_eq!(r.result, Ok(PeopleAnswer::Text("https://theo.example".into())), "the address is given without a trailing slash");
}

#[test]
fn every_request_gets_one_reply_with_its_number() {
    let (_, r) = ask(State::default(), SiteOp::Limit("nonsense".into()));
    assert_eq!(r.id, 7);
    assert!(r.result.is_err());
}
