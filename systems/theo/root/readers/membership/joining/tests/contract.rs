use c_readers__membership__joining::{keeps_code, step, In, Out, State};
use shared::{Account, AccountResult, EventKind, JoinOp, JoinRequest, LimitValue, NewAccount, PeopleAnswer, PeopleReply, Refusal, Role, SiteOp, SiteRequest, Status, DAY};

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

/// A request that first asks accounts for an account (a sign-up asks site for its limits
/// first: here the defaults, 3 from one address and 20 in all).
fn ask_needing_account(state: State, id: u64, now: u64, op: JoinOp) -> (State, NewAccount) {
    let (state, out) = step(state, request(id, now, 0, op));
    let (state, out) = match out.as_slice() {
        [Out::Site(asked)] => site_says(state, asked, 3, 20),
        _ => (state, out),
    };
    match out.as_slice() {
        [Out::NewAccount(n)] => (state, n.clone()),
        other => panic!("expected one request to accounts, got {other:?}"),
    }
}

/// Site's answer to joining's request for the limits on sign-ups.
fn site_says(state: State, asked: &SiteRequest, per_address: i64, per_day: i64) -> (State, Vec<Out>) {
    assert_eq!(asked.op, SiteOp::Limits);
    let limit = |key: &str, value| LimitValue { key: key.into(), label: String::new(), default: 0, min: 1, max: 1000, value, help: String::new() };
    let limits = vec![limit("signups_per_address", per_address), limit("signups_per_day", per_day), limit("max_active", 5)];
    step(state, In::SiteReply(PeopleReply { id: asked.id, result: Ok(PeopleAnswer::Limits(limits)) }))
}

/// The refusal in a reply.
fn refusal(r: &PeopleReply) -> Refusal {
    match &r.result {
        Ok(PeopleAnswer::Refused(refusal)) => refusal.clone(),
        other => panic!("expected a refusal, got {other:?}"),
    }
}
fn why(r: &PeopleReply) -> String {
    refusal(r).why
}

fn sign_up(email: &str, answer: &str) -> JoinOp {
    sign_up_from(email, answer, "1.2.3.4", "")
}
fn sign_up_from(email: &str, answer: &str, address: &str, country: &str) -> JoinOp {
    JoinOp::SignUp { email: email.into(), name: "Bea".into(), password: GOOD.into(), answer: answer.into(), address: address.into(), country: country.into() }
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
    JoinOp::Accept { code: code.into(), username: username.into(), name: "Ann Lee".into(), password: GOOD.into(), country: String::new() }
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
    assert!(matches!(out.as_slice(), [Out::RequestsReply(PeopleReply { id: 2, result: Ok(PeopleAnswer::Refused(_)) })]), "the second is refused without asking accounts: {out:?}");
    let (s, r) = accounts_says(s, &first, Ok(5));
    assert!(matches!(&r, PeopleReply { id: 1, result: Ok(PeopleAnswer::Account(a)) } if a.id == 5));
    let (s, r) = ask(s, T + 2, accept(&code, "cat"));
    assert_eq!(why(&r), "This invitation has expired or has already been used.");
    let (_, still) = usable(s, T + 2, &code);
    assert!(!still);
}

#[test]
fn a_failed_accept_keeps_the_invitation() {
    let (s, code) = invite(State::default(), T, None);
    let (s, first) = ask_needing_account(s, 1, T + 1, accept(&code, "taken-name"));
    let (s, r) = accounts_says(s, &first, Err("That username is taken."));
    assert_eq!((r.id, why(&r)), (1, "That username is taken.".to_string()));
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
    assert_eq!(why(&r), "This invitation has expired or has already been used.");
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
    let (_, wanted) = ask_needing_account(s, 2, T, sign_up(" Bea@Example.org ", "main st"));
    assert_eq!((wanted.role, wanted.status, wanted.username.as_str()), (Role::Friend, Status::Trial, "bea@example.org"));
}

#[test]
fn sign_up_needs_an_answer_set() {
    let sign_up = || sign_up("bea@example.org", "Main");
    let (s, r) = ask(State::default(), T, sign_up());
    assert_eq!(why(&r), "Sign-up isn't open. Ask for an invitation instead.");
    let (s, r) = ask(s, T, JoinOp::Question);
    assert_eq!(r.result, Ok(PeopleAnswer::Pair("What street is the church on?".into(), String::new())), "the question has a default; the answer does not");
    let (s, _) = ask(s, T, JoinOp::SetQuestion { question: " Who is  our\npastor? ".into(), answer: " Main ".into() });
    let (s, r) = ask(s, T, JoinOp::Question);
    assert_eq!(r.result, Ok(PeopleAnswer::Pair("Who is our pastor?".into(), "Main".into())));
    let (_, wanted) = ask_needing_account(s, 4, T, sign_up());
    assert_eq!(wanted.username, "bea@example.org");
}

#[test]
fn answers_are_forgiving_but_not_guessable() {
    let (s, _) = ask(State::default(), T, JoinOp::SetQuestion { question: String::new(), answer: "Main Street".into() });
    let sign_up = |answer: &str| sign_up("bea@example.org", answer);
    let (s, _) = ask_needing_account(s, 1, T, sign_up("99 MAIN ST., Springfield"));
    let (s, r) = ask(s, T, sign_up("Oak Avenue"));
    assert_eq!(why(&r), "That isn't the answer to the question. Ask someone at church if you're not sure.");
    let (_, r) = ask(s, T, sign_up("main oak elm pine birch cedar maple ash fir yew larch"));
    assert_eq!(why(&r), "Please give just the answer, in a few words.", "a list of guesses is refused even though it contains the answer");
}

#[test]
fn sign_up_needs_an_email() {
    let (s, _) = ask(State::default(), T, JoinOp::SetQuestion { question: String::new(), answer: "Main".into() });
    let (s, out) = step(s, request(1, T, 0, sign_up("bea", "Main")));
    let [Out::Site(asked)] = out.as_slice() else { panic!("{out:?}") };
    let (s, out) = site_says(s, asked, 3, 20);
    let [Out::RequestsReply(r)] = out.as_slice() else { panic!("{out:?}") };
    assert_eq!(why(r), "Please give your email address.");
    let (s, wanted) = ask_needing_account(s, 2, T, sign_up("bea@example.org", "Main"));
    let (_, r) = accounts_says(s, &wanted, Err("That username is taken."));
    assert_eq!(why(&r), "There's already an account with that email address. Sign in instead.");
}

const ABROAD: &str = "That didn't work. If you should be able to get in, ask the person who told you about Theo.";

fn noted(r: &Refusal) -> (EventKind, &str) {
    let Some((kind, reason)) = &r.noted else { panic!("nothing for the owner: {r:?}") };
    (*kind, reason.as_str())
}

#[test]
fn nobody_joins_from_abroad() {
    let (s, code) = invite(State::default(), T, None);
    let (s, _) = ask(s, T, JoinOp::SetQuestion { question: String::new(), answer: "Main".into() });
    // Opening the link, and accepting it: refused, with the code's state for the owner only.
    let (s, r) = ask(s, T, JoinOp::Check { code: code.clone(), country: "BE".into() });
    let r = refusal(&r);
    assert_eq!((r.why.as_str(), noted(&r), r.failed_try), (ABROAD, (EventKind::InviteFailed, "outside the US; a good code"), true));
    let (s, r) = ask(s, T, JoinOp::Check { code: "ZZZZ-ZZZZ".into(), country: "BE".into() });
    assert_eq!(noted(&refusal(&r)).1, "outside the US; expired, used or unknown code");
    let (s, r) = ask(s, T, JoinOp::Accept { code: code.clone(), username: "ann".into(), name: "Ann".into(), password: GOOD.into(), country: "DE".into() });
    let r = refusal(&r);
    assert_eq!((r.why.as_str(), noted(&r), r.failed_try), (ABROAD, (EventKind::InviteFailed, "outside the US; a good code"), true));
    // Signing up: refused whether the answer was right or not; the owner sees which.
    let (s, r) = ask(s, T, sign_up_from("bea@example.org", "Main", "5.6.7.8", "FR"));
    let r = refusal(&r);
    assert_eq!((r.why.as_str(), noted(&r), r.failed_try), (ABROAD, (EventKind::SignUpFailed, "outside the US; right answer"), true));
    let (s, r) = ask(s, T, sign_up_from("bea@example.org", "  Oak  ", "5.6.7.8", "FR"));
    assert_eq!(noted(&refusal(&r)).1, "outside the US; wrong answer: \u{201c}Oak\u{201d}");
    // The same from home, or from somewhere unknown, goes ahead; the code is still good.
    let (s, r) = ask(s, T, JoinOp::Check { code: code.clone(), country: "US".into() });
    assert!(matches!(r.result, Ok(PeopleAnswer::Invitation(Some(_)))));
    let (s, _) = ask_needing_account(s, 3, T, JoinOp::Accept { code, username: "ann".into(), name: "Ann".into(), password: GOOD.into(), country: "GU".into() });
    let (_, wanted) = ask_needing_account(s, 4, T, sign_up_from("bea@example.org", "Main", "5.6.7.8", ""));
    assert_eq!(wanted.status, Status::Trial);
}

#[test]
fn sign_ups_a_day_are_limited() {
    let (mut s, _) = ask(State::default(), T, JoinOp::SetQuestion { question: String::new(), answer: "Main".into() });
    // Two from one address are allowed (the owner set 2), and are counted while being made.
    let (next, out) = step(s, request(1, T, 0, sign_up_from("a@example.org", "Main", "1.1.1.1", "")));
    let [Out::Site(asked)] = out.as_slice() else { panic!("{out:?}") };
    let (next, out) = site_says(next, asked, 2, 3);
    let [Out::NewAccount(first)] = out.as_slice() else { panic!("{out:?}") };
    let first = first.clone();
    s = next;
    let (next, out) = step(s, request(2, T + 1, 0, sign_up_from("b@example.org", "Main", "1.1.1.1", "")));
    let [Out::Site(asked)] = out.as_slice() else { panic!("{out:?}") };
    let (next, out) = site_says(next, asked, 2, 3);
    let [Out::NewAccount(second)] = out.as_slice() else { panic!("{out:?}") };
    let second = second.clone();
    s = next;
    // A third from there, before either account is made: no room.
    let (next, out) = step(s, request(3, T + 2, 0, sign_up_from("c@example.org", "Main", "1.1.1.1", "")));
    let [Out::Site(asked)] = out.as_slice() else { panic!("{out:?}") };
    let (next, out) = site_says(next, asked, 2, 3);
    let [Out::RequestsReply(r)] = out.as_slice() else { panic!("{out:?}") };
    let r = refusal(r);
    assert_eq!(r.why, "Too many people have signed up today. Try again tomorrow, or ask the person who told you about Theo for an invitation.");
    assert_eq!((noted(&r), r.failed_try), ((EventKind::SignUpFailed, "right answer, but 2 sign-ups from this address in a day (Admin, Settings)"), false));
    s = next;
    // One of the two fails to be made: it no longer counts, so there is room again.
    let (next, _) = accounts_says(s, &first, Ok(1));
    let (next, r) = accounts_says(next, &second, Err("That username is taken."));
    assert_eq!(noted(&refusal(&r)), (EventKind::SignUpFailed, "email already has an account"));
    let (next, _) = ask_needing_account(next, 4, T + 3, sign_up_from("c@example.org", "Main", "1.1.1.1", ""));
    s = next;
    // In all: three a day, wherever they come from (the third above is being made).
    let (next, _) = ask_needing_account(s, 5, T + 4, sign_up_from("d@example.org", "Main", "2.2.2.2", ""));
    let (next, out) = step(next, request(6, T + 5, 0, sign_up_from("e@example.org", "Main", "3.3.3.3", "")));
    let [Out::Site(asked)] = out.as_slice() else { panic!("{out:?}") };
    let (next, out) = site_says(next, asked, 2, 3);
    let [Out::RequestsReply(r)] = out.as_slice() else { panic!("{out:?}") };
    assert_eq!(noted(&refusal(r)).1, "right answer, but 3 sign-ups in all in a day (Admin, Settings)");
    // A day later the count starts again; and invitations never count.
    let (next, code) = invite(next, T + 6, None);
    let (next, made) = ask_needing_account(next, 7, T + 7, accept(&code, "ann"));
    let (next, _) = accounts_says(next, &made, Ok(9));
    let (next, out) = step(next, request(9, T + 8, 0, sign_up_from("f@example.org", "Main", "4.4.4.4", "")));
    let [Out::Site(asked)] = out.as_slice() else { panic!("{out:?}") };
    let (next, out) = site_says(next, asked, 2, 3);
    let [Out::RequestsReply(r)] = out.as_slice() else { panic!("{out:?}") };
    assert_eq!(noted(&refusal(r)).1, "right answer, but 3 sign-ups in all in a day (Admin, Settings)", "the invitation was not counted");
    let (_, wanted) = ask_needing_account(next, 8, T + DAY + 10, sign_up_from("e@example.org", "Main", "1.1.1.1", ""));
    assert_eq!(wanted.username, "e@example.org");
    // A wrong answer never asks site: there is nothing to make room for.
    let (s, _) = ask(State::default(), T, JoinOp::SetQuestion { question: String::new(), answer: "Main".into() });
    let (_, r) = ask(s, T, sign_up("x@example.org", "Oak"));
    assert_eq!(why(&r), "That isn't the answer to the question. Ask someone at church if you're not sure.");
}

#[test]
fn refusals_tell_the_owner_and_count_only_guesses() {
    // Closed: no guess was possible.
    let (s, r) = ask(State::default(), T, sign_up("bea@example.org", "Main"));
    let r = refusal(&r);
    assert_eq!((noted(&r), r.failed_try), ((EventKind::SignUpFailed, "sign-up closed"), false));
    let (s, _) = ask(s, T, JoinOp::SetQuestion { question: String::new(), answer: "Main".into() });
    // A wrong answer, and a list of guesses: guesses, shown as given (trimmed, at most 80 characters).
    let (s, r) = ask(s, T, sign_up("bea@example.org", " Oak Avenue "));
    let r = refusal(&r);
    assert_eq!((noted(&r), r.failed_try), ((EventKind::SignUpFailed, "wrong answer: \u{201c}Oak Avenue\u{201d}"), true));
    let (s, r) = ask(s, T, sign_up("bea@example.org", "main oak elm pine birch cedar maple ash fir yew larch"));
    let r = refusal(&r);
    assert_eq!((noted(&r).1, r.failed_try), ("wrong answer: \u{201c}main oak elm pine birch cedar maple ash fir yew larch\u{201d}", true));
    let long = "x".repeat(100);
    let (s, r) = ask(s, T, sign_up("bea@example.org", &long));
    assert_eq!(noted(&refusal(&r)).1, format!("wrong answer: \u{201c}{}\u{201d}", "x".repeat(80)));
    // The right answer with no email: not a guess.
    let (s, out) = step(s, request(1, T, 0, sign_up("bea", "Main")));
    let [Out::Site(asked)] = out.as_slice() else { panic!("{out:?}") };
    let (s, out) = site_says(s, asked, 3, 20);
    let [Out::RequestsReply(r)] = out.as_slice() else { panic!("{out:?}") };
    let r = refusal(r);
    assert_eq!((noted(&r), r.failed_try), ((EventKind::SignUpFailed, "Please give your email address."), false));
    // A bad code when opening the link: a guess, listed. When accepting: a guess, not listed.
    let (s, r) = ask(s, T, JoinOp::Check { code: "ZZZZ-ZZZZ".into(), country: String::new() });
    let r = refusal(&r);
    assert_eq!((r.why.as_str(), noted(&r), r.failed_try), ("This invitation has expired or has already been used.", (EventKind::InviteFailed, "expired, used or unknown code"), true));
    let (s, r) = ask(s, T, accept("ZZZZ-ZZZZ", "ann"));
    let r = refusal(&r);
    assert_eq!((r.noted, r.failed_try), (None, true));
    // A good code with a username that will not do: not a guess, not listed.
    let (s, code) = invite(s, T, None);
    let (s, wanted) = ask_needing_account(s, 2, T, accept(&code, "ann"));
    let (_, r) = accounts_says(s, &wanted, Err("That username is taken."));
    let r = refusal(&r);
    assert_eq!((r.why.as_str(), r.noted, r.failed_try), ("That username is taken.", None, false));
}
