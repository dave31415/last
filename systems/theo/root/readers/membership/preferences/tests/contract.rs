use c_readers__membership__preferences::{step, In, Out, State};
use shared::{Account, AccountEvent, PeopleAnswer, Pref, PrefOp, PreferenceRequest, PeopleReply, Role, Status};

fn made(state: State, id: u64, created: u64) -> State {
    let account = Account { id, username: format!("u{id}"), name: "N".into(), role: Role::Friend, status: Status::Approved, disabled: false, created, last_seen: None, own_limit: None, abroad: false, approved_at: None };
    let (state, out) = step(state, In::AccountEvents(AccountEvent { account, password_changed: false }));
    assert!(out.is_empty());
    state
}

fn ask(state: State, now: u64, op: PrefOp) -> (State, PeopleReply) {
    let (state, out) = step(state, In::Requests(PreferenceRequest { id: 5, now, op }));
    match out.as_slice() {
        [Out::RequestsReply(r)] => { assert_eq!(r.id, 5); (state, r.clone()) }
        other => panic!("expected exactly one reply, got {other:?}"),
    }
}

fn pref(key: &str, value: &str) -> Pref {
    Pref { key: key.into(), value: value.into() }
}

#[test]
fn only_known_settings_are_kept() {
    let (s, r) = ask(State::default(), 10, PrefOp::Get { user: 1 });
    assert_eq!(r.result, Ok(PeopleAnswer::Prefs(None)), "nothing saved yet");
    let (s, r) = ask(s, 10, PrefOp::Set { user: 1, value: vec![pref("theme", "dark"), pref("profile", "{\"age\":\"adult\"}"), pref("answer", "{\"length\":\"short\"}")] });
    assert_eq!(r.result, Ok(PeopleAnswer::Done));
    let (_, r) = ask(s, 10, PrefOp::Get { user: 1 });
    assert_eq!(r.result, Ok(PeopleAnswer::Prefs(Some(vec![pref("answer", "{\"length\":\"short\"}"), pref("profile", "{\"age\":\"adult\"}")]))));
}

#[test]
fn oversized_settings_are_refused() {
    let (s, _) = ask(State::default(), 10, PrefOp::Set { user: 1, value: vec![pref("answer", "small")] });
    let (s, r) = ask(s, 10, PrefOp::Set { user: 1, value: vec![pref("answer", &"x".repeat(4000))] });
    assert_eq!(r.result, Err("Those settings are too large.".into()));
    let (_, r) = ask(s, 10, PrefOp::Get { user: 1 });
    assert_eq!(r.result, Ok(PeopleAnswer::Prefs(Some(vec![pref("answer", "small")]))), "what was saved before is untouched");
}

#[test]
fn old_accounts_adopt_browser_settings_once() {
    let s = made(State::default(), 1, 100); // made before settings moved here
    let (s, r) = ask(s, 150, PrefOp::Adopts { user: 1 });
    assert_eq!(r.result, Ok(PeopleAnswer::Flag(false)), "until the move is marked, nobody adopts");
    let (s, _) = ask(s, 200, PrefOp::MarkMoved);
    let (s, _) = ask(s, 900, PrefOp::MarkMoved); // marking again changes nothing
    let s = made(s, 2, 300); // made after
    let (s, r) = ask(s, 400, PrefOp::Adopts { user: 1 });
    assert_eq!(r.result, Ok(PeopleAnswer::Flag(true)));
    let (s, r) = ask(s, 400, PrefOp::Adopts { user: 2 });
    assert_eq!(r.result, Ok(PeopleAnswer::Flag(false)), "a newer account starts from the defaults");
    let (s, _) = ask(s, 400, PrefOp::Set { user: 1, value: vec![pref("answer", "{}")] });
    let (_, r) = ask(s, 400, PrefOp::Adopts { user: 1 });
    assert_eq!(r.result, Ok(PeopleAnswer::Flag(false)), "once it has settings of its own, it does not adopt again");
}
