use c_reordering::{step, In, Out, State};
use shared::StockLevels;

#[test]
fn lists_what_is_low_and_nothing_else() {
    let seen = StockLevels { on_hand: [("tea", 2), ("cup", 3), ("pot", 1), ("jug", 40)].into_iter().map(|(item, count)| (item.into(), count)).collect() };
    let (_, out) = step(State, In::Check, &seen);
    assert!(matches!(out.as_slice(), [Out::Low(list)] if list.items == ["pot", "tea"]), "{out:?}");
    let (_, out) = step(State, In::Check, &StockLevels::default());
    assert!(matches!(out.as_slice(), [Out::Low(list)] if list.items.is_empty()), "{out:?}");
}
