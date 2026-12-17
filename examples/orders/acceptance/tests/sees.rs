//! One part sees what another publishes.
use shared::{Line, Order, Restock, StockLevels, StockQuestion};
use system::{RootIn, RootOut, System};

fn order(id: u32, item: &str, quantity: u32) -> Order {
    Order { id, lines: vec![Line { item: item.into(), quantity, unit_price_cents: 500 }] }
}
fn total(out: &[RootOut]) -> u64 {
    match out {
        [RootOut::Receipt(r)] => r.total_cents,
        other => panic!("{other:?}"),
    }
}

/// One moment. A reader is shown the publisher as it stood when the outside message arrived.
/// Ten teas are on hand, which is plentiful. An order for one arrives. Inside that one message,
/// inventory sets a tea aside first (nine are left), and only then is the order priced. Pricing is
/// still shown ten, so the tea is cheaper. The next order, a new outside message, is shown nine.
#[test]
fn a_reader_sees_the_publisher_as_it_stood_when_the_outside_message_arrived() {
    let mut sys = System::new();
    sys.deliver(RootIn::Restock(Restock { item: "tea".into(), quantity: 10 }));
    let first = sys.deliver(RootIn::PlaceOrder(order(1, "tea", 1)));
    // Inventory ran, and changed, before pricing ran.
    let at = |needle: &str| sys.trace.iter().position(|t| t.contains(needle)).unwrap_or_else(|| panic!("no {needle} in {:#?}", sys.trace));
    assert!(at("coordinator.stock -> inventory.reserve") < at("-> pricing/line_totals.order"));
    assert_eq!(sys.stock_levels().of("tea"), 9, "the tea was set aside");
    assert_eq!(total(&first), 450 + 37, "priced as plentiful: ten were on hand when the order arrived");
    let second = sys.deliver(RootIn::PlaceOrder(order(2, "tea", 1)));
    assert_eq!(total(&second), 500 + 41, "priced in full: nine were on hand when this order arrived");
}

/// The view and the same question asked by message agree, through the real wiring.
#[test]
fn what_is_published_is_what_is_answered_by_message() {
    let mut sys = System::new();
    let both = |sys: &mut System| -> StockLevels {
        let seen = sys.stock_levels();
        let out = sys.deliver(RootIn::Count(StockQuestion));
        assert!(matches!(out.as_slice(), [RootOut::CountReply(told)] if *told == seen), "seen {seen:?}, told {out:?}");
        seen
    };
    assert!(both(&mut sys).on_hand.is_empty());
    sys.deliver(RootIn::Restock(Restock { item: "tea".into(), quantity: 4 }));
    sys.deliver(RootIn::Restock(Restock { item: "cup".into(), quantity: 2 }));
    assert_eq!(both(&mut sys).of("tea"), 4);
    sys.deliver(RootIn::PlaceOrder(order(1, "tea", 3)));
    sys.deliver(RootIn::PlaceOrder(order(2, "cup", 5)));
    let seen = both(&mut sys);
    assert_eq!((seen.of("tea"), seen.of("cup")), (1, 2), "the refused order took nothing");
}

/// A second reader of the same view. It could have asked inventory by message; it only looks.
#[test]
fn reordering_lists_what_is_running_low() {
    let mut sys = System::new();
    sys.deliver(RootIn::Restock(Restock { item: "tea".into(), quantity: 4 }));
    sys.deliver(RootIn::Restock(Restock { item: "cup".into(), quantity: 12 }));
    let out = sys.deliver(RootIn::StockCheck);
    assert!(matches!(out.as_slice(), [RootOut::Reorder(list)] if list.items.is_empty()), "{out:?}");
    sys.deliver(RootIn::PlaceOrder(order(1, "tea", 2)));
    let out = sys.deliver(RootIn::StockCheck);
    assert!(matches!(out.as_slice(), [RootOut::Reorder(list)] if list.items == ["tea"]), "{out:?}");
}

/// Pricing run on its own. What it sees comes from beyond its border, so the test gives it.
/// Until something is given, it is shown the empty default: nothing is plentiful.
#[test]
fn a_group_on_its_own_is_given_what_it_sees() {
    use g_pricing::{RootIn, RootOut, System};
    let mut pricing = System::new();
    let out = pricing.deliver(RootIn::Price(order(1, "tea", 2)));
    assert!(matches!(out.as_slice(), [RootOut::PriceReply(p)] if p.subtotal_cents == 1000), "{out:?}");
    pricing.show_stock_levels(StockLevels { on_hand: [("tea".to_string(), 25)].into_iter().collect() });
    let out = pricing.deliver(RootIn::Price(order(2, "tea", 2)));
    assert!(matches!(out.as_slice(), [RootOut::PriceReply(p)] if p.subtotal_cents == 900), "{out:?}");
    let out = pricing.deliver(RootIn::Price(order(3, "tea", 2)));
    assert!(matches!(out.as_slice(), [RootOut::PriceReply(p)] if p.subtotal_cents == 900), "it stays as given: {out:?}");
}
