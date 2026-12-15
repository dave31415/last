use c_pricing__line_totals::{step, In, Out, State};
use shared::{Line, Order};

fn order() -> Order {
    Order { id: 3, lines: vec![
        Line { item: "tea".into(), quantity: 2, unit_price_cents: 500 },
        Line { item: "cup".into(), quantity: 1, unit_price_cents: 1250 },
    ] }
}

#[test]
fn sums_every_line() {
    let (_, out) = step(State::default(), In::Order(order()));
    assert!(matches!(out.as_slice(), [Out::Subtotal(s)] if s.cents == 2250 && s.order_id == 3));
}

#[test]
fn same_order_same_answer() {
    let (s, first) = step(State::default(), In::Order(order()));
    let (_, second) = step(s, In::Order(order()));
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
}
