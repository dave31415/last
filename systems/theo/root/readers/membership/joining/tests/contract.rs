use c_readers__membership__joining::{keeps_code, step, In, Out, State};
use shared::{Account, AccountResult, PeopleAnswer, JoinOp, JoinRequest, NewAccount, PeopleReply, Role, Status, DAY};

const T: u64 = 1_000 * DAY;
const GOOD: &str = "correct horse battery";

fn request(id: u64, now: u64, seed: u8, op: JoinOp) -> In {
    In::Requests(JoinRequest { id, now, random: (0..8).map(|i| i * 7 + seed).collect(), op })
}

/// A request that is answered at once.
fn ask(state: State, now: u64, op: JoinOp) -> (State, PeopleReply) {
    let (state, out) = step(state, request(31, now, 0, op));
    match out.as_slice() {
        [Out::RequestsReply(r)] => { assert_eq!(r.id, 31); (state, r.clone()) }
        other => panic!("expected exactly one reply, got {other:?}"),
    }
}

/// A request that first asks accounts for an account.
fn ask_needing_account(state: State, id: u64, now: u64, op: JoinOp) -> (State, NewAccount) {
    let (state, out) = step(state, request(id, now, 0, op));
    match out.as_slice() {
        [Out::NewAccount(n)] => (state, n.clone()),
        other => panic!("expected one request to accounts, got {other:?}"),
    }
}

/// Accounts' answer arrives; returns joining's reply to the original request.
fn accounts_says(state: State, to: &NewAccount, result: Result<u64, &str>) -> (State, PeopleReply) {
    let result = result.map_err(String::from).map(|id| Account { id, username: to.username.clone(), name: to.name.clone(), role: to.role, status: to.status, disabled: false, created: to.now, last_seen: None, own_limit: None, abroad: false, approved_at: None });
    let (state, out) = step(state, In::NewAccountReply(AccountResult { id: to.id, result }));
    match out.as_slice() {
        [Out::RequestsReply(r)] => (state, r.clone()),
        other => panic!("expected exactly one reply, got {other:?}"),
    }
}

fn invite(state: State, now: u64, days: Option<u64>) -> (State, String) {
    let (state, r) = ask(state, now, JoinOp::Invite { role: Role::Friend, note: "for Ann".into(), days });
    match r.result {
        Ok(PeopleAnswer::Text(code)) => (state, code),
        other => panic!("{other:?}"),
    }
}

fn accept(code: &str, username: &str) -> JoinOp {
    JoinOp::Accept { code: code.into(), username: username.into(), name: "Ann Lee".into(), password: GOOD.into() }
}

fn usable(state: State, now: u64, code: &str) -> (State, bool) {
    let (state, r) = ask(state, now, JoinOp::Invitation { code: code.into() });
    match r.result {
        Ok(PeopleAnswer::Invitation(i)) => (state, i.is_some()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_invitation_makes_one_account() {
    let (s, code) = invite(State::default(), T, None);
    // Two people accept at the same moment: the second arrives before accounts has answered the first.
    let (s, first) = ask_needing_account(s, 1, T + 1, accept(&code, "ann"));
    let (s, out) = step(s, request(2, T + 1, 0, accept(&code, "bea")));
    assert!(matches!(out.as_slice(), [Out::RequestsReply(PeopleReply { id: 2, result: Err(_) })]), "the second is refused without asking accounts: {out:?}");
    let (s, r) = accounts_says(s, &first, Ok(5));
    assert!(matches!(&r, PeopleReply { id: 1, result: Ok(PeopleAnswer::Account(a)) } if a.id == 5));
    let (s, r) = ask(s, T + 2, accept(&code, "cat"));
    assert_eq!(r.result, Err("This invitation has expired or has already been used.".into()));
    let (_, still) = usable(s, T + 2, &code);
    assert!(!still);
}

#[test]
fn a_failed_accept_keeps_the_invitation() {
    let (s, code) = invite(State::default(), T, None);
    let (s, first) = ask_needing_account(s, 1, T + 1, accept(&code, "taken-name"));
    let (s, r) = accounts_says(s, &first, Err("That username is taken."));
    assert_eq!(r, PeopleReply { id: 1, result: Err("That username is taken.".into()) });
    let (s, still) = usable(s, T + 2, &code);
    assert!(still, "the invitation was not used up by the failure");
    let (s, again) = ask_needing_account(s, 3, T + 3, accept(&code, "free-name"));
    let (_, r) = accounts_says(s, &again, Ok(6));
    assert!(r.result.is_ok());
}

#[test]
fn invitations_expire() {
    let (s, code) = invite(State::default(), T, None);
    let (s, a) = usable(s, T + 14 * DAY, &code);
    let (s, b) = usable(s, T + 14 * DAY + 1, &code);
    assert_eq!((a, b), (true, false), "14 days unless the owner chose otherwise");
    let (s, r) = ask(s, T + 15 * DAY, accept(&code, "ann"));
    assert!(r.result.is_err());
    let (s, r) = ask(s, T, JoinOp::Invite { role: Role::Friend, note: String::new(), days: Some(2) });
    let Ok(PeopleAnswer::Text(short)) = r.result else { panic!() };
    let (_, c) = usable(s, T + 3 * DAY, &short);
    assert!(!c);
}

#[test]
fn codes_are_forgiving_and_hashed() {
    let (s, code) = invite(State::default(), T, None);
    assert_eq!(code.len(), 9, "like 7KQM-X4TP");
    assert!(!keeps_code(&s, &code), "the code itself is not stored");
    let typed = format!(" {} ", code.to_lowercase().replace('-', " "));
    let (s, a) = usable(s, T, &typed);
    let (_, b) = usable(s, T, "ZZZZ-ZZZZ");
    assert_eq!((a, b), (true, false));
}

#[test]
fn invited_are_approved_sign_ups_are_trial() {
    let (s, code) = invite(State::default(), T, None);
    let (s, wanted) = ask_needing_account(s, 1, T, accept(&code, "ann"));
    assert_eq!((wanted.role, wanted.status), (Role::Friend, Status::Approved));
    let (s, _) = ask(s, T, JoinOp::SetQuestion { question: String::new(), answer: "Main Street".into() });
    let (_, wanted) = ask_needing_account(s, 2, T, JoinOp::SignUp { email: " Bea@Example.org ".into(), name: "Bea".into(), password: GOOD.into(), answer: "main st".into() });
    assert_eq!((wanted.role, wanted.status, wanted.username.as_str()), (Role::Friend, Status::Trial, "bea@example.org"));
}

#[test]
fn sign_up_needs_an_answer_set() {
    let sign_up = || JoinOp::SignUp { email: "bea@example.org".into(), name: "Bea".into(), password: GOOD.into(), answer: "Main".into() };
    let (s, r) = ask(State::default(), T, sign_up());
    assert_eq!(r.result, Err("Sign-up isn't open. Ask for an invitation instead.".into()));
    let (s, r) = ask(s, T, JoinOp::Question);
    assert_eq!(r.result, Ok(PeopleAnswer::Pair("What street is the church on?".into(), String::new())), "the question has a default; the answer does not");
    let (s, _) = ask(s, T, JoinOp::SetQuestion { question: "Who is our pastor?".into(), answer: "Main".into() });
    let (s, r) = ask(s, T, JoinOp::Question);
    assert_eq!(r.result, Ok(PeopleAnswer::Pair("Who is our pastor?".into(), "Main".into())));
    let (_, wanted) = ask_needing_account(s, 4, T, sign_up());
    assert_eq!(wanted.username, "bea@example.org");
}

#[test]
fn answers_are_forgiving_but_not_guessable() {
    let (s, _) = ask(State::default(), T, JoinOp::SetQuestion { question: String::new(), answer: "Main Street".into() });
    let sign_up = |answer: &str| JoinOp::SignUp { email: "bea@example.org".into(), name: "Bea".into(), password: GOOD.into(), answer: answer.into() };
    let (s, _) = ask_needing_account(s, 1, T, sign_up("99 MAIN ST., Springfield"));
    let (s, r) = ask(s, T, sign_up("Oak Avenue"));
    assert_eq!(r.result, Err("That isn't the answer to the question. Ask someone at church if you're not sure.".into()));
    let (_, r) = ask(s, T, sign_up("main oak elm pine birch cedar maple ash fir yew larch"));
    assert_eq!(r.result, Err("Please give just the answer, in a few words.".into()), "a list of guesses is refused even though it contains the answer");
}

#[test]
fn sign_up_needs_an_email() {
    let (s, _) = ask(State::default(), T, JoinOp::SetQuestion { question: String::new(), answer: "Main".into() });
    let (s, r) = ask(s, T, JoinOp::SignUp { email: "bea".into(), name: "Bea".into(), password: GOOD.into(), answer: "Main".into() });
    assert_eq!(r.result, Err("Please give your email address.".into()));
    let (s, wanted) = ask_needing_account(s, 2, T, JoinOp::SignUp { email: "bea@example.org".into(), name: "Bea".into(), password: GOOD.into(), answer: "Main".into() });
    let (_, r) = accounts_says(s, &wanted, Err("That username is taken."));
    assert_eq!(r.result, Err("There's already an account with that email address. Sign in instead.".into()));
}
