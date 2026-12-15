use c_invoices::{step, In, Out, State};
use shared::{Label, Letterhead, Number, Time};

struct Paper;
impl Letterhead for Paper {
    fn heading(&self) -> &str { "Acme Ltd" }
}

#[test]
fn needs_number_and_time() {
    let (s, out) = step(State::default(), In::ClockReply(Time(5)), &Paper);
    assert!(out.is_empty(), "nothing was asked for, so nothing is made");
    let (s, out) = step(s, In::Make(Label("a".into())), &Paper);
    assert!(matches!(out.as_slice(), [Out::Numbers(_)]));
    let (s, out) = step(s, In::NumbersReply(Number(7)), &Paper);
    assert!(matches!(out.as_slice(), [Out::Clock(_)]));
    let (_, out) = step(s, In::ClockReply(Time(99)), &Paper);
    assert!(matches!(out.as_slice(), [Out::Made(d)] if d.number == 7 && d.time == 99 && d.kind == "invoice" && d.heading == "Acme Ltd"));
}
