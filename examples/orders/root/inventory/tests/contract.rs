use c_inventory::{step, stock_levels, In, Out, State};
use shared::{Line, Order, Restock, StockAnswer, StockQuestion};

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

/// The standing test for a published view: asking by message is what the view means, so after every
/// change the two must say the same.
#[test]
fn the_view_and_the_answer_by_message_agree() {
    let agree = |s: State| -> State {
        let seen = stock_levels(&s);
        let (s, out) = step(s, In::Count(StockQuestion));
        assert!(matches!(out.as_slice(), [Out::CountReply(told)] if *told == seen), "seen {seen:?}, told {out:?}");
        assert_eq!(stock_levels(&s), seen, "asking changes nothing");
        s
    };
    agree(State::default());
    let s = agree(stocked(&[("tea", 5), ("cup", 1)]));
    let (s, _) = step(s, In::Reserve(order(&[("tea", 2), ("cup", 1)])));
    let s = agree(s);
    assert_eq!((stock_levels(&s).of("tea"), stock_levels(&s).of("cup")), (3, 0));
    let (s, _) = step(s, In::Reserve(order(&[("tea", 9)])));
    let s = agree(s);
    let (s, _) = step(s, In::Restock(Restock { item: "cup".into(), quantity: 4 }));
    agree(s);
}
