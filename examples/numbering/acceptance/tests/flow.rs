use shared::{Label, Letterhead, Time};

struct Paper;
impl Letterhead for Paper {
    fn heading(&self) -> &str { "Acme Ltd" }
}
use system::{RootIn, RootOut, System};

/// Plays the outside: answers every clock request with the given time, echoing the caller token.
fn run(sys: &mut System, first: RootIn, time: u64) -> Vec<RootOut> {
    let mut done = Vec::new();
    let mut pending = sys.deliver(first);
    while let Some(msg) = pending.pop() {
        match msg {
            RootOut::Clock(who, _) => pending.extend(sys.deliver(RootIn::ClockReply(who, Time(time)))),
            other => done.push(other),
        }
    }
    done
}

#[test]
fn two_makers_share_one_counter_and_each_gets_its_own_reply() {
    let mut sys = System::new(Box::new(Paper));
    let a = run(&mut sys, RootIn::MakeInvoice(Label("first".into())), 100);
    let b = run(&mut sys, RootIn::MakeOrder(Label("second".into())), 200);
    let c = run(&mut sys, RootIn::MakeInvoice(Label("third".into())), 300);
    assert!(matches!(a.as_slice(), [RootOut::Documents(d)] if d.kind == "invoice" && d.number == 1 && d.time == 100 && d.heading == "Acme Ltd"), "{a:?}");
    assert!(matches!(b.as_slice(), [RootOut::Documents(d)] if d.kind == "order" && d.number == 2 && d.time == 200 && d.heading == "Acme Ltd"), "{b:?}");
    assert!(matches!(c.as_slice(), [RootOut::Documents(d)] if d.kind == "invoice" && d.number == 3 && d.time == 300), "{c:?}");
}

#[test]
fn a_clock_reply_reaches_only_the_part_that_asked() {
    let mut sys = System::new(Box::new(Paper));
    // Start both; each stops at its clock request.
    let a = sys.deliver(RootIn::MakeInvoice(Label("i".into())));
    let b = sys.deliver(RootIn::MakeOrder(Label("o".into())));
    let (RootOut::Clock(who_a, _), RootOut::Clock(who_b, _)) = (&a[0], &b[0]) else { panic!("{a:?} {b:?}") };
    assert_ne!(who_a, who_b);
    // Answer the order first: only the order is finished.
    let out = sys.deliver(RootIn::ClockReply(*who_b, Time(7)));
    assert!(matches!(out.as_slice(), [RootOut::Documents(d)] if d.kind == "order" && d.time == 7), "{out:?}");
    let out = sys.deliver(RootIn::ClockReply(*who_a, Time(9)));
    assert!(matches!(out.as_slice(), [RootOut::Documents(d)] if d.kind == "invoice" && d.time == 9), "{out:?}");
}
