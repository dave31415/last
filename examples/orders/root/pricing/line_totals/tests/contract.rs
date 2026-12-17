use c_pricing__line_totals::{step, In, Out, State};
use shared::{Line, Order, StockLevels};

fn order() -> Order {
    Order { id: 3, lines: vec![
        Line { item: "tea".into(), quantity: 2, unit_price_cents: 500 },
        Line { item: "cup".into(), quantity: 1, unit_price_cents: 1250 },
    ] }
}

/// What the part is shown of the stock. In a contract test the view is made by hand.
fn stock(items: &[(&str, u32)]) -> StockLevels {
    StockLevels { on_hand: items.iter().map(|(item, count)| ((*item).into(), *count)).collect() }
}

#[test]
fn sums_every_line() {
    let (_, out) = step(State::default(), In::Order(order()), &stock(&[("tea", 9), ("cup", 1)]));
    assert!(matches!(out.as_slice(), [Out::Subtotal(s)] if s.cents == 2250 && s.order_id == 3));
}

#[test]
fn plentiful_items_cost_a_tenth_less() {
    let (_, out) = step(State::default(), In::Order(order()), &stock(&[("tea", 10), ("cup", 9)]));
    assert!(matches!(out.as_slice(), [Out::Subtotal(s)] if s.cents == 900 + 1250), "{out:?}");
    let (_, out) = step(State::default(), In::Order(order()), &stock(&[("tea", 10), ("cup", 40)]));
    assert!(matches!(out.as_slice(), [Out::Subtotal(s)] if s.cents == 900 + 1125), "{out:?}");
    let (_, out) = step(State::default(), In::Order(order()), &StockLevels::default());
    assert!(matches!(out.as_slice(), [Out::Subtotal(s)] if s.cents == 2250), "an item nobody has counted is not plentiful: {out:?}");
}

#[test]
fn same_order_same_answer() {
    let seen = stock(&[("tea", 12)]);
    let (s, first) = step(State::default(), In::Order(order()), &seen);
    let (_, second) = step(s, In::Order(order()), &seen);
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
}
