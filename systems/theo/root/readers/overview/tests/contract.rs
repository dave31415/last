use c_readers__overview::{step, In, Out, State, DAYS, FEEDBACK_DAYS, MOST_EVENTS, RECENT_HOURS};
use shared::*;

const T: u64 = 2_000 * DAY;

fn owner() -> Reader { Reader { id: 1, owner: true } }
fn account(id: u64, name: &str) -> Account {
    Account { id, username: name.to_lowercase(), name: name.into(), role: if id == 1 { Role::Owner } else { Role::Friend }, status: Status::Approved, disabled: false, created: T, last_seen: Some(T), own_limit: None, abroad: false, approved_at: None }
}
fn person(id: u64, name: &str, waiting: bool) -> Person { Person { account: account(id, name), today: 0, total: 0, waiting } }
fn everyone() -> Vec<Person> { vec![person(1, "Dana", false), person(2, "Anna", true), person(3, "Ben", true)] }
fn event(at: u64, kind: EventKind) -> Event { Event { at, kind, address: "1.2.3.4".into(), who: "x".into(), detail: String::new() } }
fn problem(at: u64) -> AnswerProblem { AnswerProblem { at, reader: 2, who: "Anna".into(), kind: AskKind::Answer, outcome: Outcome::Empty, total_ms: 1 } }
fn entry(n: u64) -> FeedbackEntry {
    FeedbackEntry { entry: n, at: T, reader: 2, name: "Anna".into(), username: "anna".into(), kind: FeedbackKind::Other, conversation: None, question: String::new(), answer: String::new(), rating: None, text: "hm".into(), dealt_with: false }
}

/// What the other parts hold, for the test to answer with.
#[derive(Clone, Default)]
struct Others {
    people: Vec<Person>,
    problems: Vec<AnswerProblem>,
    events: Vec<Event>,
    feedback: usize,
    chats: RightNow,
    recent: Vec<ActivePerson>,
    links: Vec<OwnerLink>,
    /// A part that refuses, and what it says.
    refuses: Option<(&'static str, &'static str)>,
}

/// Put a request to the overview and answer everything it asks, as the other parts would.
/// Returns the reply, and every question it put (for the tests to look at).
fn ask(state: State, now: u64, reader: Reader, op: OverviewOp, others: &Others) -> (State, Result<PeopleAnswer, String>, Vec<Out>) {
    let (mut state, first) = step(state, In::Requests(OverviewRequest { id: 90, now, reader, op }));
    let mut replies = Vec::new();
    let mut questions = Vec::new();
    let refuse = |part: &str| others.refuses.filter(|(who, _)| *who == part).map(|(_, why)| why.to_string());
    for out in first {
        let answer = match &out {
            Out::RequestsReply(reply) => { replies.push(reply.clone()); continue }
            Out::People(r) => In::PeopleReply(PeopleReply { id: r.id, result: match (&r.op, refuse("usage")) {
                (UsageOp::Answers { .. }, Some(why)) => Err(why),
                (UsageOp::People, _) => Ok(PeopleAnswer::People(others.people.clone())),
                (UsageOp::Answers { days, .. }, _) => Ok(PeopleAnswer::AnswerReport(AnswerReport { days: *days, counts: AnswerCounts::default(), problems: others.problems.clone() })),
                (UsageOp::RecentlyActive { .. }, _) => Ok(PeopleAnswer::Active(others.recent.clone())),
                other => panic!("the overview should not ask usage for {other:?}"),
            } }),
            Out::Log(r) => In::LogReply(PeopleReply { id: r.id, result: Ok(PeopleAnswer::Events(others.events.clone())) }),
            Out::Feedback(r) => In::FeedbackReply(Reply { id: r.id, result: refuse("feedback").map_or_else(|| Ok(Answer::Feedback(FeedbackAnswer::Entries((1..=others.feedback as u64).map(entry).collect()))), Err) }),
            Out::OpenChats(r) => In::OpenChatsReply(Reply { id: r.id, result: refuse("chats").map_or_else(|| Ok(Answer::Asking(AskAnswer::RightNow(others.chats.clone()))), Err) }),
            Out::PublicLinks(r) => In::PublicLinksReply(AllLinksReply { id: r.id, result: refuse("links").map_or_else(|| Ok(others.links.clone()), Err) }),
        };
        questions.push(out);
        let (next, more) = step(state, answer);
        state = next;
        for out in more {
            match out { Out::RequestsReply(reply) => replies.push(reply), other => panic!("a second round of questions: {other:?}") }
        }
    }
    assert_eq!(replies.len(), 1, "exactly one reply: {replies:?}");
    assert_eq!(replies[0].id, 90);
    assert_eq!(state.in_hand(), 0, "nothing is left half done");
    (state, replies[0].result.clone(), questions)
}
fn attention(state: State, now: u64, op: OverviewOp, others: &Others) -> (State, AttentionReport) {
    match ask(state, now, owner(), op, others) { (state, Ok(PeopleAnswer::Attention(a)), _) => (state, a), (_, other, _) => panic!("{other:?}") }
}
fn busy() -> Others {
    Others {
        people: everyone(),
        problems: vec![problem(T - DAY), problem(T - 2 * DAY), problem(T - 8 * DAY)],
        events: vec![event(T - 10, EventKind::SignUp), event(T - 20, EventKind::LoginFailed), event(T - 30, EventKind::Blocked), event(T - 40, EventKind::SignUpFailed), event(T - 50, EventKind::InviteFailed), event(T - 9 * DAY, EventKind::SignUp)],
        feedback: 4,
        ..Others::default()
    }
}

#[test]
fn only_the_owner_is_answered() {
    for op in [OverviewOp::Attention, OverviewOp::MarkSeen(SeenList::Answers), OverviewOp::HappeningNow, OverviewOp::PublicLinks] {
        let (state, out) = step(State::default(), In::Requests(OverviewRequest { id: 5, now: T, reader: Reader { id: 2, owner: false }, op }));
        // Refused at once: no other part is asked anything.
        assert!(matches!(out.as_slice(), [Out::RequestsReply(PeopleReply { id: 5, result: Err(why) })] if why == "Only the owner can do that."), "{out:?}");
        // And a refused "I have looked" marks nothing as seen.
        let (_, a) = attention(state, T, OverviewOp::Attention, &busy());
        assert_eq!((a.answers, a.seen_answers), (2, None));
    }
}

#[test]
fn what_is_waiting_is_counted() {
    let (_, reply, questions) = ask(State::default(), T, owner(), OverviewOp::Attention, &busy());
    // Two people wait; four pieces of feedback; two answers went wrong in the week (the third is older);
    // four sign-in problems and one sign-up in the week (the other sign-up is older).
    let Ok(PeopleAnswer::Attention(a)) = reply else { panic!("{reply:?}") };
    assert_eq!(a, AttentionReport { waiting: 2, feedback: 4, answers: 2, signins: 4, signups: 1, seen_answers: None, seen_signins: None, seen_signups: None });
    assert_eq!(a.total(), 13);
    // Each owner of a fact was asked for it, and those that guard theirs were told who is asking.
    assert!(questions.iter().any(|q| matches!(q, Out::People(UsageRequest { now: T, op: UsageOp::People, .. }))));
    assert!(questions.iter().any(|q| matches!(q, Out::People(UsageRequest { op: UsageOp::Answers { reader, days }, .. }) if *reader == owner() && *days as u64 == DAYS)));
    assert!(questions.iter().any(|q| matches!(q, Out::Log(LogRequest { op: LogOp::Events { days: DAYS, most: MOST_EVENTS }, .. }))));
    assert!(questions.iter().any(|q| matches!(q, Out::Feedback(FeedbackRequest { reader, op: FeedbackOp::All { days: Some(FEEDBACK_DAYS), open_only: true }, .. }) if *reader == owner())));
    assert_eq!(questions.len(), 4);
}

#[test]
fn what_was_seen_is_not_counted_again() {
    let others = busy();
    // The owner looks at the answers that went wrong: they are no longer counted. The rest still are.
    let (state, a) = attention(State::default(), T, OverviewOp::MarkSeen(SeenList::Answers), &others);
    assert_eq!((a.answers, a.signins, a.signups, a.waiting, a.feedback), (0, 4, 1, 2, 4));
    assert_eq!((a.seen_answers, a.seen_signins, a.seen_signups), (Some(T), None, None));
    // A newer one is counted, alone.
    let mut later = others.clone();
    later.problems.insert(0, problem(T + 5));
    let (state, a) = attention(state, T + 10, OverviewOp::Attention, &later);
    assert_eq!((a.answers, a.seen_answers), (1, Some(T)));
    // The other two lists each have their own mark.
    let (state, a) = attention(state, T + 20, OverviewOp::MarkSeen(SeenList::SignIns), &later);
    assert_eq!((a.answers, a.signins, a.signups, a.seen_signins), (1, 0, 1, Some(T + 20)));
    let (state, a) = attention(state, T + 30, OverviewOp::MarkSeen(SeenList::SignUps), &later);
    assert_eq!((a.signins, a.signups, a.seen_signups), (0, 0, Some(T + 30)));
    // A look long ago does not bring back what is more than a week old.
    let (_, a) = attention(state, T + 10 * DAY, OverviewOp::Attention, &later);
    assert_eq!((a.answers, a.signins, a.signups), (0, 0, 0));
    // People waiting and feedback wait until dealt with, whatever was looked at.
    assert_eq!((a.waiting, a.feedback), (2, 4));
}

#[test]
fn who_is_here_now_is_named() {
    let recent = vec![ActivePerson { account: account(3, "Ben"), questions: 2 }];
    let others = Others {
        people: everyone(),
        chats: RightNow {
            answering: vec![AnswerInProgress { reader: 2, question: "What is grace?".into(), seconds: 30 }],
            open: vec![OpenChat { reader: 3, idle_seconds: 5, questions: 1, asleep: false }, OpenChat { reader: 77, idle_seconds: 900, questions: 0, asleep: true }],
        },
        recent: recent.clone(),
        ..Others::default()
    };
    let (_, reply, questions) = ask(State::default(), T, owner(), OverviewOp::HappeningNow, &others);
    let Ok(PeopleAnswer::HappeningNow(now)) = reply else { panic!("{reply:?}") };
    assert_eq!(now.answering, [NowAnswering { name: "Anna".into(), question: "What is grace?".into(), seconds: 30 }]);
    // In the order conversations gave. A reader usage does not know is shown as unknown, not left out.
    assert_eq!(now.open, [NowOpen { name: "Ben".into(), idle_seconds: 5, questions: 1, asleep: false }, NowOpen { name: "Unknown".into(), idle_seconds: 900, questions: 0, asleep: true }]);
    assert_eq!(now.recent, recent);
    assert!(questions.iter().any(|q| matches!(q, Out::OpenChats(ChatRequest { reader, op: ChatOp::RightNow, .. }) if *reader == owner())));
    assert!(questions.iter().any(|q| matches!(q, Out::People(UsageRequest { op: UsageOp::RecentlyActive { hours: RECENT_HOURS }, .. }))));
    assert_eq!(questions.len(), 3);
}

fn link(key: &str, maker: u64) -> OwnerLink {
    OwnerLink { key: key.into(), title: "What is grace?".into(), questions: 2, last: "And faith?".into(), made: T, views: 7, maker, name: None, example: Some(1), deleted: false }
}

#[test]
fn public_links_are_named() {
    let others = Others { people: everyone(), links: vec![link("b", 3), link("a", 2), link("c", 55)], ..Others::default() };
    let (_, reply, questions) = ask(State::default(), T, owner(), OverviewOp::PublicLinks, &others);
    let Ok(PeopleAnswer::PublicLinks(links)) = reply else { panic!("{reply:?}") };
    // The same links in the same order, each with its maker's name; none where the maker is not known.
    assert_eq!(links.iter().map(|l| (l.key.as_str(), l.name.as_deref())).collect::<Vec<_>>(), [("b", Some("Ben")), ("a", Some("Anna")), ("c", None)]);
    let unnamed: Vec<OwnerLink> = links.into_iter().map(|l| OwnerLink { name: None, ..l }).collect();
    assert_eq!(unnamed, others.links, "nothing else about a link is changed");
    assert!(questions.iter().any(|q| matches!(q, Out::PublicLinks(AllLinksRequest { reader, .. }) if *reader == owner())));
    assert_eq!(questions.len(), 2);
}

#[test]
fn a_refusal_is_passed_on() {
    for (part, op) in [("usage", OverviewOp::Attention), ("feedback", OverviewOp::Attention), ("chats", OverviewOp::HappeningNow), ("links", OverviewOp::PublicLinks)] {
        let others = Others { refuses: Some((part, "Not today.")), ..busy() };
        let (state, reply, _) = ask(State::default(), T, owner(), op, &others);
        assert_eq!(reply, Err("Not today.".to_string()), "{part}");
        // The next request is answered as if nothing had happened.
        let (_, a) = attention(state, T, OverviewOp::Attention, &busy());
        assert_eq!(a.total(), 13);
    }
    // An answer nothing is waiting for gets no reply.
    let (_, out) = step(State::default(), In::LogReply(PeopleReply { id: 3, result: Ok(PeopleAnswer::Events(vec![])) }));
    assert!(out.is_empty());
}
