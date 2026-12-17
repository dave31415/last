use c_invoices::{step, In, Out, State};
use shared::{Issued, Label, Letterhead, Number, Time};

struct Paper;
impl Letterhead for Paper {
    fn heading(&self) -> &str { "Acme Ltd" }
}

#[test]
fn needs_number_and_time() {
    let (s, out) = step(State::default(), In::ClockReply(Time(5)), &Paper, &Issued(0));
    assert!(out.is_empty(), "nothing was asked for, so nothing is made");
    let (s, out) = step(s, In::Make(Label("a".into())), &Paper, &Issued(0));
    assert!(matches!(out.as_slice(), [Out::Numbers(_)]));
    let (s, out) = step(s, In::NumbersReply(Number(7)), &Paper, &Issued(0));
    assert!(matches!(out.as_slice(), [Out::Clock(_)]));
    let (_, out) = step(s, In::ClockReply(Time(99)), &Paper, &Issued(0));
    assert!(matches!(out.as_slice(), [Out::Made(d)] if d.number == 7 && d.time == 99 && d.kind == "invoice" && d.heading == "Acme Ltd"));
}

#[test]
fn records_how_many_came_before() {
    let (s, _) = step(State::default(), In::Make(Label("a".into())), &Paper, &Issued(6));
    let (s, _) = step(s, In::NumbersReply(Number(7)), &Paper, &Issued(6));
    // By the time the clock answers, more numbers may have been given out. The document keeps what it was shown first.
    let (_, out) = step(s, In::ClockReply(Time(99)), &Paper, &Issued(9));
    assert!(matches!(out.as_slice(), [Out::Made(d)] if d.number == 7 && d.earlier == 6), "{out:?}");
}
