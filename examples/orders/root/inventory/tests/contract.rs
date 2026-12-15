use c_inventory::{step, In, Out, State};
use shared::{Line, Order, Restock, StockAnswer};

fn stocked(items: &[(&str, u32)]) -> State {
    items.iter().fold(State::default(), |s, (item, quantity)| step(s, In::Restock(Restock { item: (*item).into(), quantity: *quantity })).0)
}

fn order(lines: &[(&str, u32)]) -> Order {
    Order { id: 1, lines: lines.iter().map(|(item, quantity)| Line { item: (*item).into(), quantity: *quantity, unit_price_cents: 100 }).collect() }
}

#[test]
fn all_or_nothing() {
    let s = stocked(&[("tea", 5), ("cup", 1)]);
    let (s, out) = step(s, In::Reserve(order(&[("tea", 2), ("cup", 2)])));
    assert!(matches!(out.as_slice(), [Out::ReserveReply(StockAnswer::Unavailable(_))]));
    assert_eq!((s.on_hand("tea"), s.on_hand("cup")), (5, 1), "a refused order takes nothing");
    let (s, out) = step(s, In::Reserve(order(&[("tea", 2), ("cup", 1)])));
    assert!(matches!(out.as_slice(), [Out::ReserveReply(StockAnswer::Reserved(_))]));
    assert_eq!((s.on_hand("tea"), s.on_hand("cup")), (3, 0));
}

#[test]
fn never_negative() {
    let s = stocked(&[("tea", 1)]);
    let (s, _) = step(s, In::Reserve(order(&[("tea", 1), ("tea", 1)])));
    assert_eq!(s.on_hand("tea"), 1, "two lines for the same item are added together");
    let (s, _) = step(s, In::Reserve(order(&[("tea", 1)])));
    let (s, out) = step(s, In::Reserve(order(&[("tea", 1)])));
    assert!(matches!(out.as_slice(), [Out::ReserveReply(StockAnswer::Unavailable(_))]));
    assert_eq!(s.on_hand("tea"), 0);
}

#[test]
fn one_answer_per_request() {
    let s = stocked(&[("tea", 1)]);
    let (s, out) = step(s, In::Reserve(order(&[("tea", 1)])));
    assert_eq!(out.len(), 1);
    let (_, out) = step(s, In::Reserve(order(&[("coffee", 1)])));
    assert_eq!(out.len(), 1);
}
