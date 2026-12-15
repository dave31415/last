use c_readers__membership__sessions::{keeps_token, step, In, Out, State};
use shared::{Account, AccountEvent, PeopleAnswer, PeopleReply, Role, Seen, SessionOp, SessionRequest, Status, DAY};

const T: u64 = 1_000 * DAY;

fn account(id: u64) -> Account {
    Account { id, username: format!("u{id}"), name: "N".into(), role: Role::Friend, status: Status::Approved, disabled: false, created: T, last_seen: None, own_limit: None, abroad: false, approved_at: None }
}

fn tell(state: State, account: Account, password_changed: bool) -> State {
    let (state, out) = step(state, In::AccountEvents(AccountEvent { account, password_changed }));
    assert!(out.is_empty());
    state
}

/// Returns the one reply and any activity reports sent with it.
fn ask(state: State, now: u64, seed: u8, op: SessionOp) -> (State, PeopleReply, Vec<Seen>) {
    let random: Vec<u8> = (0..32).map(|i| i ^ seed).collect();
    let (state, out) = step(state, In::Requests(SessionRequest { id: 9, now, random, op }));
    let replies: Vec<&PeopleReply> = out.iter().filter_map(|o| if let Out::RequestsReply(r) = o { Some(r) } else { None }).collect();
    assert_eq!(replies.len(), 1, "exactly one reply");
    let seen = out.iter().filter_map(|o| if let Out::Seen(s) = o { Some(s.clone()) } else { None }).collect();
    (state, replies[0].clone(), seen)
}

fn sign_in(state: State, now: u64, seed: u8, user: u64) -> (State, String) {
    let (state, r, _) = ask(state, now, seed, SessionOp::SignIn { user });
    match r.result {
        Ok(PeopleAnswer::Text(token)) => (state, token),
        other => panic!("{other:?}"),
    }
}

fn whose(state: State, now: u64, token: &str) -> (State, Option<u64>) {
    let (state, r, _) = ask(state, now, 0, SessionOp::UserFor { token: token.into() });
    match r.result {
        Ok(PeopleAnswer::MaybeAccount(a)) => (state, a.map(|a| a.id)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn only_token_hashes_are_kept() {
    let s = tell(State::default(), account(1), false);
    let (s, token) = sign_in(s, T, 1, 1);
    assert!(token.len() >= 40);
    assert!(!keeps_token(&s, &token), "the token itself is not stored");
    let (_, who) = whose(s, T + 1, &token);
    assert_eq!(who, Some(1));
}

#[test]
fn sign_in_lasts_and_extends() {
    let s = tell(State::default(), account(1), false);
    let (s, token) = sign_in(s, T, 1, 1);
    let (s, who) = whose(s, T + 29 * DAY, &token);
    assert_eq!(who, Some(1), "still signed in on day 29, and that visit extends it");
    let (s, who) = whose(s, T + 58 * DAY, &token);
    assert_eq!(who, Some(1), "used again within 30 days of the last visit");
    let (_, who) = whose(s, T + 58 * DAY + 31 * DAY, &token);
    assert_eq!(who, None, "left unused for more than 30 days, it has expired");
    // Not extended more than once a day: a visit an hour after signing in leaves the expiry alone.
    let s = tell(State::default(), account(1), false);
    let (s, token) = sign_in(s, T, 1, 1);
    let (s, _) = whose(s, T + 3600, &token);
    let (_, who) = whose(s, T + 30 * DAY + 1800, &token);
    assert_eq!(who, None);
}

#[test]
fn bad_tokens_belong_to_nobody() {
    let s = tell(State::default(), account(1), false);
    let (s, token) = sign_in(s, T, 1, 1);
    let (s, who) = whose(s, T, "not-a-token");
    assert_eq!(who, None);
    let (s, who) = whose(s, T, "");
    assert_eq!(who, None);
    let (s, _, _) = ask(s, T, 0, SessionOp::SignOut { token: token.clone() });
    let (s, who) = whose(s, T, &token);
    assert_eq!(who, None, "a signed-out token");
    let (_, r, _) = ask(s, T, 0, SessionOp::SignIn { user: 77 });
    assert!(r.result.is_err(), "nobody can be signed in as an account that does not exist");
}

#[test]
fn disable_or_new_password_signs_out_everywhere() {
    let s = tell(tell(State::default(), account(1), false), account(2), false);
    let (s, phone) = sign_in(s, T, 1, 1);
    let (s, laptop) = sign_in(s, T, 2, 1);
    let (s, other) = sign_in(s, T, 3, 2);
    let s = tell(s, account(1), true); // a new password
    let (s, a) = whose(s, T + 1, &phone);
    let (s, b) = whose(s, T + 1, &laptop);
    let (s, c) = whose(s, T + 1, &other);
    assert_eq!((a, b, c), (None, None, Some(2)), "every device of that account, and nobody else's");
    let mut disabled = account(2);
    disabled.disabled = true;
    let s = tell(s, disabled, false);
    let (_, c) = whose(s, T + 2, &other);
    assert_eq!(c, None);
}

#[test]
fn sign_out_is_per_device() {
    let s = tell(State::default(), account(1), false);
    let (s, phone) = sign_in(s, T, 1, 1);
    let (s, laptop) = sign_in(s, T, 2, 1);
    assert_ne!(phone, laptop);
    let (s, _, _) = ask(s, T, 0, SessionOp::SignOut { token: phone.clone() });
    let (s, a) = whose(s, T + 1, &phone);
    let (_, b) = whose(s, T + 1, &laptop);
    assert_eq!((a, b), (None, Some(1)));
}

#[test]
fn activity_is_reported_at_most_once_a_minute() {
    let s = tell(State::default(), account(1), false);
    let (s, token) = sign_in(s, T, 1, 1);
    let (s, _, first) = ask(s, T + 5, 0, SessionOp::UserFor { token: token.clone() });
    let (s, _, soon) = ask(s, T + 30, 0, SessionOp::UserFor { token: token.clone() });
    let (_, _, later) = ask(s, T + 100, 0, SessionOp::UserFor { token });
    assert_eq!(first, [Seen { user: 1, at: T + 5 }]);
    assert!(soon.is_empty());
    assert_eq!(later, [Seen { user: 1, at: T + 100 }]);
}
