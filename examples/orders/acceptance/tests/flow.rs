use system::{RootIn, RootOut, System};
use shared::{Line, Order, Restock};

fn order(id: u32, item: &str, quantity: u32) -> Order {
    Order { id, lines: vec![Line { item: item.into(), quantity, unit_price_cents: 500 }] }
}

#[test]
fn an_order_in_stock_gets_a_receipt_with_tax() {
    let mut sys = System::new();
    assert!(sys.deliver(RootIn::Restock(Restock { item: "tea".into(), quantity: 3 })).is_empty());
    let out = sys.deliver(RootIn::PlaceOrder(order(1, "tea", 2)));
    assert!(matches!(out.as_slice(), [RootOut::Receipt(r)] if r.order_id == 1 && r.total_cents == 1082), "{out:?}");
}

#[test]
fn an_order_out_of_stock_is_rejected_and_stock_is_kept() {
    let mut sys = System::new();
    sys.deliver(RootIn::Restock(Restock { item: "tea".into(), quantity: 1 }));
    let out = sys.deliver(RootIn::PlaceOrder(order(1, "tea", 2)));
    assert!(matches!(out.as_slice(), [RootOut::Rejected(_)]), "{out:?}");
    let out = sys.deliver(RootIn::PlaceOrder(order(2, "tea", 1)));
    assert!(matches!(out.as_slice(), [RootOut::Receipt(_)]), "{out:?}");
}

#[test]
fn the_trace_shows_reserve_before_price() {
    let mut sys = System::new();
    sys.deliver(RootIn::Restock(Restock { item: "tea".into(), quantity: 1 }));
    sys.deliver(RootIn::PlaceOrder(order(1, "tea", 1)));
    let at = |needle: &str| sys.trace.iter().position(|t| t.contains(needle)).unwrap_or_else(|| panic!("no {needle} in {:#?}", sys.trace));
    assert!(at("coordinator.stock -> inventory.reserve") < at("coordinator.pricing -> pricing/line_totals.order"));
    for line in &sys.trace { println!("{line}"); }
}
