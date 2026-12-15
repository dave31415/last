use c_readers__membership__accounts::{step, stored_hashes, In, Out, State};
use shared::{Account, AccountEvent, AccountOp, AccountRequest, PeopleAnswer, HashOp, HashResult, HasherAnswer, HasherRequest, NewAccount, PeopleReply, Role, Seen, Status, TOO_EASY};

const GOOD: &str = "correct horse battery";

/// Everything one message led to, with the hasher played by a stand-in.
#[derive(Default)]
struct Outcome {
    replies: Vec<PeopleReply>,
    events: Vec<AccountEvent>,
    asked_hasher: Vec<HasherRequest>,
    new_account_replies: Vec<shared::AccountResult>,
}

fn stand_in_hasher(req: &HasherRequest) -> HasherAnswer {
    let result = match &req.op {
        HashOp::Hash { password } => HashResult::Hash(format!("hashed<{password}>")),
        HashOp::Verify { hash, password } => HashResult::Matches(*hash == format!("hashed<{password}>")),
    };
    HasherAnswer { id: req.id, result }
}

fn run(state: State, msg: In) -> (State, Outcome) {
    let (mut state, mut todo) = step(state, msg);
    let mut o = Outcome::default();
    while !todo.is_empty() {
        let mut next = Vec::new();
        for out in todo {
            match out {
                Out::RequestsReply(r) => o.replies.push(r),
                Out::AccountEvents(e) => o.events.push(e),
                Out::NewAccountReply(r) => o.new_account_replies.push(r),
                Out::Hasher(req) => {
                    let (s, more) = step(state, In::HasherReply(stand_in_hasher(&req)));
                    state = s;
                    next.extend(more);
                    o.asked_hasher.push(req);
                }
            }
        }
        todo = next;
    }
    (state, o)
}

fn ask(state: State, now: u64, op: AccountOp) -> (State, Outcome) {
    let (state, o) = run(state, In::Requests(AccountRequest { id: 21, now, random: (0..16).collect(), op }));
    assert_eq!(o.replies.len(), 1, "exactly one reply");
    assert_eq!(o.replies[0].id, 21);
    (state, o)
}

fn create(state: State, username: &str, password: &str) -> (State, Result<Account, String>) {
    let (state, o) = ask(state, 100, AccountOp::Create { username: username.into(), name: "Ann Lee".into(), password: password.into(), role: Role::Friend, status: Status::Approved });
    let result = match o.replies[0].result.clone() {
        Ok(PeopleAnswer::Account(a)) => Ok(a),
        Err(e) => Err(e),
        other => panic!("{other:?}"),
    };
    (state, result)
}

fn sign_in(state: State, username: &str, password: &str) -> (State, Option<Account>, Outcome) {
    let (state, o) = ask(state, 200, AccountOp::Authenticate { username: username.into(), password: password.into() });
    let who = match o.replies[0].result.clone() {
        Ok(PeopleAnswer::MaybeAccount(a)) => a,
        other => panic!("{other:?}"),
    };
    (state, who, o)
}

#[test]
fn usernames_are_unique() {
    let (s, first) = create(State::default(), "ann", GOOD);
    assert!(first.is_ok());
    let (s, second) = create(s, "ANN", GOOD);
    assert_eq!(second, Err("That username is taken.".into()), "the same username in another case is the same username");
    // Two requests for the same new username, both sent to the hasher before either comes back.
    let make = |id| In::Requests(AccountRequest { id, now: 100, random: vec![], op: AccountOp::Create { username: "bob".into(), name: "Bob".into(), password: GOOD.into(), role: Role::Friend, status: Status::Trial } });
    let (s, out_a) = step(s, make(1));
    let (s, out_b) = step(s, make(2));
    let (Out::Hasher(a), Out::Hasher(b)) = (&out_a[0], &out_b[0]) else { panic!() };
    let (s, done_a) = step(s, In::HasherReply(stand_in_hasher(a)));
    let (s, done_b) = step(s, In::HasherReply(stand_in_hasher(b)));
    assert!(done_a.iter().any(|o| matches!(o, Out::RequestsReply(PeopleReply { id: 1, result: Ok(_) }))));
    assert!(matches!(done_b.as_slice(), [Out::RequestsReply(PeopleReply { id: 2, result: Err(_) })]), "{done_b:?}");
    let (_, o) = ask(s, 300, AccountOp::Users);
    let Ok(PeopleAnswer::Accounts(all)) = &o.replies[0].result else { panic!() };
    assert_eq!(all.iter().map(|a| a.username.as_str()).collect::<Vec<_>>(), ["ann", "bob"]);
}

#[test]
fn weak_passwords_are_refused() {
    let (s, r) = create(State::default(), "ann", "short");
    assert_eq!(r, Err("Choose a password of at least 10 characters.".into()));
    let (s, r) = create(s, "ann", "password12345");
    assert_eq!(r, Err(TOO_EASY.into()));
    let (s, r) = create(s, "annabelle", "annabelle2024!");
    assert_eq!(r, Err(TOO_EASY.into()));
    let (s, o) = ask(s, 100, AccountOp::Users);
    assert_eq!(o.replies[0].result, Ok(PeopleAnswer::Accounts(vec![])), "none of them made an account");
    let (s, r) = create(s, "ann", GOOD);
    assert!(r.is_ok());
    let (_, o) = ask(s, 100, AccountOp::SetPassword { username: "ann".into(), password: "qwertyuiopasdf".into() });
    assert_eq!(o.replies[0].result, Err(TOO_EASY.into()), "a new password is held to the same rules");
}

#[test]
fn only_the_hash_is_kept() {
    let (s, _) = create(State::default(), "ann", GOOD);
    assert_eq!(stored_hashes(&s), [format!("hashed<{GOOD}>")]);
    let (s, _, o) = sign_in(s, "ann", GOOD);
    assert!(matches!(&o.asked_hasher[0].op, HashOp::Verify { hash, .. } if *hash == format!("hashed<{GOOD}>")), "checking uses the stored hash");
    let (s, _) = ask(s, 100, AccountOp::SetPassword { username: "ann".into(), password: "another fine phrase".into() });
    assert_eq!(stored_hashes(&s), ["hashed<another fine phrase>"]);
}

#[test]
fn failed_sign_in_looks_the_same() {
    let (s, _) = create(State::default(), "ann", GOOD);
    let (s, _) = create(s, "gone", GOOD);
    let (s, _) = ask(s, 150, AccountOp::SetDisabled { username: "gone".into(), disabled: true });
    let (s, right, _) = sign_in(s, " ann ", GOOD);
    assert_eq!(right.map(|a| a.username), Some("ann".into()));
    let (s, wrong_password, a) = sign_in(s, "ann", "not the password");
    let (s, unknown, b) = sign_in(s, "nobody", GOOD);
    let (_, disabled, c) = sign_in(s, "gone", GOOD);
    assert_eq!((wrong_password, unknown, disabled), (None, None, None));
    assert_eq!(a.replies[0].result, b.replies[0].result);
    assert_eq!(b.replies[0].result, c.replies[0].result);
}

#[test]
fn unknown_username_still_asks_the_hasher() {
    let (s, _) = create(State::default(), "ann", GOOD);
    let (s, _, known) = sign_in(s, "ann", GOOD);
    let (_, _, unknown) = sign_in(s, "nobody", GOOD);
    assert_eq!(known.asked_hasher.len(), 1);
    assert_eq!(unknown.asked_hasher.len(), 1, "the hasher is given work for an unknown username too");
}

#[test]
fn password_change_and_disable_are_announced() {
    let (s, o) = ask(State::default(), 100, AccountOp::Create { username: "ann".into(), name: "Ann Lee".into(), password: GOOD.into(), role: Role::Friend, status: Status::Trial });
    assert!(matches!(o.events.as_slice(), [e] if e.account.username == "ann" && !e.password_changed), "a new account is announced");
    let (s, o) = ask(s, 100, AccountOp::SetPassword { username: "ann".into(), password: "another fine phrase".into() });
    assert!(matches!(o.events.as_slice(), [e] if e.password_changed));
    let (s, o) = ask(s, 100, AccountOp::SetDisabled { username: "ann".into(), disabled: true });
    assert!(matches!(o.events.as_slice(), [e] if e.account.disabled && !e.password_changed));
    let (s, o) = run(s, In::Seen(Seen { user: 1, at: 555 }));
    assert!(matches!(o.events.as_slice(), [e] if e.account.last_seen == Some(555)), "activity is passed on too");
    let (_, o) = ask(s, 100, AccountOp::SetDisabled { username: "nobody".into(), disabled: true });
    assert!(o.events.is_empty() && o.replies[0].result.is_err());
}

#[test]
fn approval_records_the_time() {
    let (s, _) = ask(State::default(), 100, AccountOp::Create { username: "ann".into(), name: "Ann Lee".into(), password: GOOD.into(), role: Role::Friend, status: Status::Trial });
    let (s, o) = ask(s, 900, AccountOp::SetStatus { user: 1, status: Status::Approved });
    assert!(matches!(o.events.as_slice(), [e] if e.account.status == Status::Approved && e.account.approved_at == Some(900)));
    let (_, o) = ask(s, 950, AccountOp::SetStatus { user: 1, status: Status::Trial });
    assert!(matches!(o.events.as_slice(), [e] if e.account.status == Status::Trial && e.account.approved_at.is_none()));
}

#[test]
fn daily_limit_range() {
    let (s, _) = create(State::default(), "ann", GOOD);
    for bad in [-1, 1001] {
        let (_, o) = ask(State::default(), 100, AccountOp::SetLimit { user: 1, limit: Some(bad) });
        assert_eq!(o.replies[0].result, Err("A daily limit is between 0 and 1000 questions.".into()));
    }
    let (s, o) = ask(s, 100, AccountOp::SetLimit { user: 1, limit: Some(1000) });
    assert!(matches!(o.events.as_slice(), [e] if e.account.own_limit == Some(1000)));
    let (s, o) = ask(s, 100, AccountOp::SetLimit { user: 1, limit: None });
    assert!(matches!(o.events.as_slice(), [e] if e.account.own_limit.is_none()));
    let (_, o) = ask(s, 100, AccountOp::SetLimit { user: 9, limit: Some(5) });
    assert_eq!(o.replies[0].result, Err("No user 9".into()));
}

#[test]
fn one_answer_per_question() {
    // Every kind of request, valid or not, gets exactly one reply (`ask` checks this each time).
    let (s, _) = create(State::default(), "owner", GOOD);
    let ops = vec![
        AccountOp::Authenticate { username: "owner".into(), password: GOOD.into() },
        AccountOp::Authenticate { username: "x".into(), password: "y".into() },
        AccountOp::SetPassword { username: "nobody".into(), password: GOOD.into() },
        AccountOp::SetPassword { username: "owner".into(), password: "a different long one".into() },
        AccountOp::UsernameOf { user: 1 },
        AccountOp::UsernameOf { user: 99 },
        AccountOp::SetAbroad { user: 1, allowed: true },
        AccountOp::SetAbroad { user: 99, allowed: true },
        AccountOp::NewPassword,
        AccountOp::Users,
        AccountOp::Owner,
    ];
    let mut s = s;
    for op in ops {
        s = ask(s, 100, op).0;
    }
    // Joining's requests are answered on their own port, once each.
    let new = |id, username: &str| In::NewAccount(NewAccount { id, now: 100, username: username.into(), name: "New Person".into(), password: GOOD.into(), role: Role::Friend, status: Status::Approved });
    let (s, o) = run(s, new(70, "newcomer"));
    assert!(o.replies.is_empty());
    assert!(matches!(o.new_account_replies.as_slice(), [r] if r.id == 70 && r.result.is_ok()));
    let (s, o) = run(s, new(71, "newcomer"));
    assert!(matches!(o.new_account_replies.as_slice(), [r] if r.id == 71 && r.result == Err("That username is taken.".into())));
    // A hasher answer nobody asked for is ignored.
    let (_, out) = step(s, In::HasherReply(HasherAnswer { id: 12345, result: HashResult::Matches(true) }));
    assert!(out.is_empty());
}

#[test]
fn a_reset_password_and_the_owner() {
    let (s, o) = ask(State::default(), 100, AccountOp::Owner);
    assert_eq!(o.replies[0].result, Ok(PeopleAnswer::MaybeAccount(None)));
    let (s, _) = ask(s, 100, AccountOp::Create { username: "dave".into(), name: "Dave".into(), password: GOOD.into(), role: Role::Owner, status: Status::Approved });
    let (s, o) = ask(s, 100, AccountOp::Owner);
    assert!(matches!(&o.replies[0].result, Ok(PeopleAnswer::MaybeAccount(Some(a))) if a.username == "dave"));
    let (_, o) = ask(s, 100, AccountOp::NewPassword);
    assert!(matches!(&o.replies[0].result, Ok(PeopleAnswer::Text(p)) if p.len() == 19 && p.split('-').count() == 4));
}
