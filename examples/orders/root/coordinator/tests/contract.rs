use c_coordinator::{step, In, Out, State};
use shared::{Line, Order, Priced, Rejection, Reservation, StockAnswer};

fn order(id: u32) -> Order {
    Order { id, lines: vec![Line { item: "tea".into(), quantity: 1, unit_price_cents: 500 }] }
}

#[test]
fn prices_only_after_reservation() {
    let (s, out) = step(State::default(), In::PlaceOrder(order(1)));
    assert!(matches!(out.as_slice(), [Out::Stock(_)]));
    let (_, out) = step(s, In::StockReply(StockAnswer::Reserved(Reservation { order_id: 1 })));
    assert!(matches!(out.as_slice(), [Out::Pricing(_)]));
}

#[test]
fn one_outcome_per_order() {
    let (s, _) = step(State::default(), In::PlaceOrder(order(1)));
    let (s, _) = step(s, In::StockReply(StockAnswer::Reserved(Reservation { order_id: 1 })));
    let priced = Priced { order_id: 1, subtotal_cents: 500, tax_cents: 41, total_cents: 541 };
    let (s, out) = step(s, In::PricingReply(priced.clone()));
    assert!(matches!(out.as_slice(), [Out::Receipt(r)] if r.total_cents == 541));
    assert_eq!(s.in_progress(), 0);
    let (s, out) = step(s, In::PricingReply(priced));
    assert!(out.is_empty(), "a repeated reply produces nothing");

    let (s, _) = step(s, In::PlaceOrder(order(2)));
    let (s, out) = step(s, In::StockReply(StockAnswer::Unavailable(Rejection { order_id: 2, reason: "none left".into() })));
    assert!(matches!(out.as_slice(), [Out::Rejected(_)]));
    assert_eq!(s.in_progress(), 0);
}

#[test]
fn empty_order_is_rejected() {
    let (s, out) = step(State::default(), In::PlaceOrder(Order { id: 7, lines: vec![] }));
    assert!(matches!(out.as_slice(), [Out::Rejected(_)]));
    assert_eq!(s.in_progress(), 0);
}

#[test]
fn duplicate_id_is_rejected() {
    let (s, _) = step(State::default(), In::PlaceOrder(order(1)));
    let (s, out) = step(s, In::PlaceOrder(order(1)));
    assert!(matches!(out.as_slice(), [Out::Rejected(_)]));
    assert_eq!(s.in_progress(), 1);
}
