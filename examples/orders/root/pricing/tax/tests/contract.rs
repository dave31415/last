use c_pricing__tax::{step, In, Out, State};
use shared::Subtotal;

fn price(cents: u64) -> shared::Priced {
    let (_, out) = step(State::default(), In::Subtotal(Subtotal { order_id: 1, cents }));
    match out.as_slice() {
        [Out::Priced(p)] => p.clone(),
        other => panic!("expected one priced message, got {other:?}"),
    }
}

#[test]
fn total_is_subtotal_plus_tax() {
    for cents in [0, 1, 99, 2250, 1_000_000] {
        let p = price(cents);
        assert_eq!(p.total_cents, p.subtotal_cents + p.tax_cents);
        assert_eq!(p.subtotal_cents, cents);
    }
}

#[test]
fn tax_rate_and_rounding() {
    assert_eq!(price(10_000).tax_cents, 825);
    assert_eq!(price(2250).tax_cents, 185); // 185.625 rounds down
    assert_eq!(price(1).tax_cents, 0);
}
