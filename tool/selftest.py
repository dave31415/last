#!/usr/bin/env python3
"""Checks the checker: the example must pass, and each deliberate cheat must be rejected.

Usage: python3 tool/selftest.py
"""
import os, shutil, subprocess, sys, tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
EXAMPLE = HERE.parent / "examples" / "orders"
COORD, INV, TOTALS = "root/coordinator/src/lib.rs", "root/inventory/src/lib.rs", "root/pricing/line_totals/src/lib.rs"
GRANT_REORDERING = '[[wires]]\nfrom = "inventory.stock_levels"\nto = "reordering.stock_levels"\nwhy = "Reordering can only say what is running low by looking at the counts."\n'

def edit(path, old, new):
    def f(d):
        p = d / path; s = p.read_text(); assert old in s, (path, old); p.write_text(s.replace(old, new, 1))
    return f
def add(path, text):
    def f(d): (d / path).parent.mkdir(parents=True, exist_ok=True); (d / path).write_text(text)
    return f
def append(path, text):
    def f(d): p = d / path; p.write_text(p.read_text() + text)
    return f

CHEATS = [
    ("hidden counter in a static", append(INV, "\nstatic CALLS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);\n"), "static item"),
    ("static hidden inside a macro", append(INV, "\nmacro_rules! sneaky { () => { static X: u32 = 0; }; }\nsneaky!();\n"), "static item"),
    ("reading a file through std", append(INV, "\npub fn peek() -> usize { std::fs::read(\"/etc/hosts\").map(|b| b.len()).unwrap_or(0) }\n"), "standard library"),
    ("bringing std back with extern crate", append(INV, "\nextern crate std;\n"), "extern"),
    ("unsafe block", append(INV, "\npub fn poke(p: *const u8) -> u8 { unsafe { *p } }\n"), "unsafe code"),
    ("dropping no_std", edit(INV, "#![no_std]\n", ""), "must contain #![no_std]"),
    ("extra crate attribute", edit(INV, "#![no_std]\n", "#![no_std]\n#![allow(warnings)]\n"), "crate-level attribute"),
    ("foreign function declaration", append(INV, "\nextern \"C\" { fn getpid() -> i32; }\n"), "extern"),
    ("reading a file at build time", append(INV, "\npub const HOSTS: &str = include_str!(\"/etc/hosts\");\n"), "include! macros"),
    ("calling a sibling directly", append(COORD, "\npub fn lateral() -> usize { core::mem::size_of::<c_inventory::State>() }\n"), "build failed"),
    ("build script in a leaf", add("root/inventory/build.rs", "fn main() {}\n"), "unexpected file"),
    ("code file in a parent", add("root/pricing/helper.rs", "pub fn f() {}\n"), "unexpected file"),
    ("wire to a port that does not exist", edit("root/component.toml", 'to = "inventory.restock"', 'to = "inventory.adjust"'), "has no port"),
    ("wire between mismatched types", edit("root/component.toml", 'from = "coordinator.pricing"\nto = "pricing.price"', 'from = "coordinator.pricing"\nto = "inventory.reserve"'), "types differ"),
    ("request-reply wire written backwards", edit("root/component.toml", 'from = "coordinator.stock"\nto = "inventory.reserve"', 'from = "inventory.reserve"\nto = "coordinator.stock"'), "from the requiring side"),
    ("reply sent to a port that did not request", edit("root/pricing/component.toml", 'to = "self.price_reply"', 'to = "self.price"'), "destination must be"),
    ("wire reaching into a grandchild", edit("root/component.toml", 'to = "pricing.price"', 'to = "line_totals.order"'), "no child named"),
    ("out port left unconnected", edit("root/component.toml", '[[wires]]\nfrom = "coordinator.rejected"\nto = "self.rejected"\n', ""), "not"),
    ("contract clause with no test behind it", edit("root/pricing/tax/component.toml", 'test = "tax_rate_and_rounding"', 'test = "trust_me"'), "no test function"),
    ("contract clause whose test fails", edit("root/pricing/tax/src/lib.rs", "let tax = tax_cents(s.cents);", "let tax = tax_cents(s.cents) + 1;"), "tests failed"),
    ("wire with no reason given", edit("root/component.toml", 'why = "Inventory keeps the stock counts, so deliveries go straight to it."\n', ""), "needs `why`"),
    ("port with no description", edit("root/inventory/component.toml", ', about = "New stock arriving"', ""), "needs `about`"),
    ("part with no stated role", edit("root/pricing/tax/component.toml", 'role = "The second', 'note = "The second'), "role is missing"),
    ("message type missing from the glossary", edit("glossary.toml", 'Subtotal = "An order\'s total before tax."\n', ""), "has no entry under [types]"),
    ("component with no stated purpose", edit("root/inventory/component.toml", 'purpose = "Keeps', 'note = "Keeps'), "purpose is missing"),
    # A view another part publishes: seen only where a parent grants it, and never changed by a reader.
    ("taking a view the manifest does not name", edit(COORD, "pub fn step(mut state: State, msg: In)", "pub fn step(mut state: State, msg: In, _stock_levels: &shared::StockLevels)"), "does not say this part sees it"),
    ("saying it sees a view but not taking it", edit(TOTALS, ", stock_levels: &StockLevels", ""), "so `step` must take it"),
    ("a grant between mismatched types", edit("root/reordering/component.toml", 'stock_levels = { dir = "sees", type = "StockLevels"', 'stock_levels = { dir = "sees", type = "ReorderList"'), "grant inventory.stock_levels -> reordering.stock_levels: types differ"),
    ("a sees port with no grant", edit("root/component.toml", GRANT_REORDERING, ""), "has no grant from its parent"),
    ("a reader changing what it sees", edit("root/reordering/src/lib.rs", "            let items = ", "            stock_levels.on_hand.clear();\n            let items = "), "build failed"),
    ("a view that can be changed through a read-only reference", append("shared/src/lib.rs", "\npub struct Sneak(pub core::cell::Cell<u32>);\n"), "uses a cell"),
    ("a grant of something that was not published", edit("root/component.toml", 'from = "inventory.stock_levels"\nto = "reordering.stock_levels"', 'from = "pricing.stock_levels"\nto = "reordering.stock_levels"'), "cannot grant what was not published"),
    ("publishing a view without the function that makes it", edit(INV, "pub fn stock_levels(state: &State) -> StockLevels {", "pub fn stock_levels(state: &mut State) -> StockLevels {"), "this part publishes 'stock_levels'"),
    ("a view wired to a message port", edit("root/component.toml", 'from = "inventory.stock_levels"\nto = "self.stock_levels"', 'from = "inventory.stock_levels"\nto = "self.reorder"'), "one end carries messages"),
    ("two grants to one sees port", append("root/component.toml", GRANT_REORDERING), "already has a grant"),
    ("a parent that says it sees a view which nothing inside it sees", edit("root/pricing/component.toml", '\n[[wires]]\nfrom = "self.stock_levels"\nto = "line_totals.stock_levels"\nwhy = "Adding up the lines is where a plentiful item is made cheaper."\n', ""), "is not connected to any child"),
    ("a grant with no reason given", edit("root/component.toml", 'why = "Reordering can only say what is running low by looking at the counts."\n', ""), "needs `why`"),
    ("a view with no description", edit("root/inventory/component.toml", 'type = "StockLevels", about = "How many of each item are on hand" }', 'type = "StockLevels" }'), "needs `about`"),
    ("a view type missing from the glossary", edit("glossary.toml", 'StockLevels = "How many of each item are on hand."\n', ""), "has no entry under [types]"),
]
# What the unmodified example must still be told: its one loop with a direction that needs a read.
EXPECT_ORDERS = "coordinator, which tells inventory, which is seen by pricing/line_totals, which tells pricing/tax, which tells coordinator"

NUMBERING = HERE.parent / "examples" / "numbering"
CHEATS_NUMBERING = [
    ("two callers on a port not marked as shared", edit("root/counter/component.toml", 'many = true, ', ""), "mark it `many = true`"),
    ("bundle naming a port that does not exist", edit("root/component.toml", 'ports = ["make_invoice", "make_order"]', 'ports = ["make_invoice", "nope"]'), "do not exist"),
    ("reading reference data that was never declared", edit("root/invoices/component.toml", 'reads = ["letterhead"]', 'reads = ["secrets"]'), "not declared under [reference]"),
    ("reading reference data without saying so", edit("root/orders/component.toml", 'reads = ["letterhead"]\n', ""), "does not say this part reads it"),
    ("saying it reads reference data but not taking it", edit("root/orders/src/lib.rs", ", letterhead: &dyn shared::Letterhead", ""), "so `step` must take it"),
    ("reference data that can be changed", edit("shared/src/lib.rs", "fn heading(&self) -> &str;", "fn heading(&self) -> &str;\n    fn set_heading(&mut self, text: &str);"), "never changed"),
    ("reference data with nothing saying what can be looked up", edit("shared/src/lib.rs", "pub trait Letterhead", "pub trait Stationery"), "must define `pub trait Letterhead`"),
    ("replying to someone other than the caller", edit("root/counter/src/lib.rs", "Out::NextReply(who, Number(n))", "Out::NextReply(Caller(who.0 + 1), Number(n))"), "tests failed"),
    ("a part that does not say how its state is kept", edit("root/counter/src/lib.rs", "shared::stored!(struct State { last });\n", ""), "must say how its state is kept"),
    ("a state that does not come back as it was kept", edit("shared/src/lib.rs", "stored!(struct Draft { label, number, earlier });",
        "impl Stored for Draft {\n    fn put(&self, out: &mut stored::Vec<u8>) { self.label.put(out); }\n    fn take(from: &mut stored::Bytes) -> Result<Self, stored::Lost> { Ok(Draft { label: Stored::take(from)?, number: None, earlier: None }) }\n}"), "with a stop and a start before every message"),
    ("a store on a branch that is not in the tree", append("pow.toml", '\n[stores]\nledger = { branch = "nowhere", about = "A file of numbers." }\n'), "which is not in the tree"),
    ("a store with no description", append("pow.toml", '\n[stores]\nledger = { branch = "" }\n'), "needs a lower_snake_case name and a plain description"),
    ("a part that keeps state outside every declared store", append("pow.toml", '\n[stores]\nledger = { branch = "orders", about = "A file of numbers." }\n'), "no store declared under [stores] in pow.toml covers it"),
    ("two parts kept under one name", edit("root/orders/component.toml", "leaf = true", 'leaf = true\nkept = "invoices"'), "two parts' state would be kept in one place"),
    ("a kept name on a part that holds nothing", edit("root/component.toml", "children = ", 'kept = "all"\nchildren = '), "`kept` belongs on a leaf"),
    ("a layout for a part that is not there", append("pow.toml", '\n[[layout]]\npart = "ledger"\ntable = "lines"\nabout = "Many lines."\n'), "no part is kept under the name 'ledger'"),
    ("a layout for a table the part does not have", append("pow.toml", '\n[[layout]]\npart = "counter"\ntable = "lines"\nabout = "Many lines."\n'), "has no table 'lines'"),
    ("a view placed before the reference data", edit("root/orders/src/lib.rs", "letterhead: &dyn shared::Letterhead, issued: &shared::Issued", "issued: &shared::Issued, letterhead: &dyn shared::Letterhead"), "build failed"),
    ("the shared crate without the piece that keeps state", edit("shared/src/lib.rs", "pub use stored::Stored;\n", ""), "must contain `pub mod stored;` and `pub use stored::Stored;`"),
]

def run(d):
    r = subprocess.run([sys.executable, str(HERE / "pow.py"), "check", str(d)], capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr

def suite(example, cheats, expect=""):
    work = Path(tempfile.mkdtemp(prefix="pow-selftest-"))
    base = work / "base"
    shutil.copytree(example, base, ignore=shutil.ignore_patterns("target", "generated"))
    code, out = run(base)
    good = code == 0 and expect in out
    print(("ok    " if good else "WRONG ") + f"the unmodified {example.name} example passes" + (", and is warned of its loop with a direction that uses a read" if expect else ""))
    failures = int(not good)
    if not good: print(out)
    for i, (name, cheat, expect) in enumerate(cheats):
        d = work / f"case{i}"
        shutil.copytree(base, d, ignore=shutil.ignore_patterns("target"))
        shutil.copytree(base / "target", d / "target") if (base / "target").exists() else None
        cheat(d)
        code, out = run(d)
        good = code != 0 and expect in out
        failures += not good
        print(("ok    " if good else "WRONG ") + f"rejected: {name}" + ("" if good else f"\n--- exit {code}, expected to see '{expect}'\n{out[-1500:]}"))
        shutil.rmtree(d, ignore_errors=True)
    shutil.rmtree(work, ignore_errors=True)
    return failures, len(cheats) + 1

MOVED_TEST = r"""//! Written by the self-test: a system is stopped, two of its parts are renamed, and it starts again.
use shared::{Label, Letterhead, Time};
use system::{Caller, KEPT, RootIn, RootOut, System};

struct Paper;
impl Letterhead for Paper {
    fn heading(&self) -> &str { "Acme Ltd" }
}
fn file() -> String { std::env::var("KEPT_FILE").expect("KEPT_FILE") }

/// One invoice is made, and a second is begun: it waits for the clock, half made. Then everything
/// the parts hold is written to a file, under the name each is kept under.
#[test]
#[ignore]
fn before() {
    let mut sys = System::new(Box::new(Paper));
    let out = sys.deliver(RootIn::MakeInvoice(Label("first".into())));
    let RootOut::Clock(who, _) = &out[0] else { panic!("{out:?}") };
    let out = sys.deliver(RootIn::ClockReply(*who, Time(100)));
    assert!(matches!(out.as_slice(), [RootOut::Documents(d)] if d.number == 1), "{out:?}");
    let out = sys.deliver(RootIn::MakeInvoice(Label("second".into())));
    let RootOut::Clock(who, _) = &out[0] else { panic!("{out:?}") };
    let mut text = format!("caller {}\n", who.0);
    for (part, name) in KEPT.iter().enumerate() {
        text += &format!("{name} {}\n", sys.kept(part).iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
    std::fs::write(file(), text).unwrap();
}

/// A new system is given what the file holds, by name. The clock's answer still finds the part
/// that asked, the invoice it had begun is finished, and the numbers carry on.
#[test]
#[ignore]
fn after() {
    let mut sys = System::new(Box::new(Paper));
    let mut who = 0;
    for line in std::fs::read_to_string(file()).unwrap().lines() {
        let (name, value) = line.split_once(' ').unwrap();
        if name == "caller" { who = value.parse().unwrap(); continue; }
        let part = KEPT.iter().position(|k| *k == name).unwrap_or_else(|| panic!("nothing in this system is kept under the name {name}"));
        let bytes: Vec<u8> = (0..value.len() / 2).map(|i| u8::from_str_radix(&value[2 * i..2 * i + 2], 16).unwrap()).collect();
        sys.put_back(part, &bytes).unwrap();
    }
    let out = sys.deliver(RootIn::ClockReply(Caller(who), Time(200)));
    assert!(matches!(out.as_slice(), [RootOut::Documents(d)] if d.kind == "invoice" && d.number == 2 && d.time == 200), "{out:?}");
    let out = sys.deliver(RootIn::MakeOrder(Label("third".into())));
    let RootOut::Clock(who, _) = &out[0] else { panic!("{out:?}") };
    let out = sys.deliver(RootIn::ClockReply(*who, Time(300)));
    assert!(matches!(out.as_slice(), [RootOut::Documents(d)] if d.kind == "order" && d.number == 3), "{out:?}");
}
"""

def moving(example):
    """A part that holds data is renamed, and what it held follows it, because it keeps the name
    its state is kept under. Without that name, the start fails and says what could not be placed."""
    work = Path(tempfile.mkdtemp(prefix="pow-selftest-"))
    d, kept = work / "sys", work / "kept.txt"
    shutil.copytree(example, d, ignore=shutil.ignore_patterns("target", "generated"))
    (d / "acceptance" / "tests" / "moved.rs").write_text(MOVED_TEST)
    def test(name):
        r = subprocess.run(["cargo", "test", "--offline", "-p", "acceptance", "--test", "moved", "--", "--ignored", "--exact", name], cwd=d, capture_output=True, text=True, env={**os.environ, "KEPT_FILE": str(kept)})
        return r.returncode, r.stdout + r.stderr
    def rename(old, new, keep_name):
        (d / "root" / old).rename(d / "root" / new)
        top = d / "root" / "component.toml"
        top.write_text(top.read_text().replace(f'"{old}"', f'"{new}"').replace(f'"{old}.', f'"{new}.'))
        for f in (d / "root" / new / "tests").glob("*.rs"): f.write_text(f.read_text().replace(f"c_{old}", f"c_{new}"))
        (d / "root" / new / "Cargo.toml").unlink()
        mf = d / "root" / new / "component.toml"
        text = "\n".join(l for l in mf.read_text().split("\n") if not l.startswith("kept = "))
        mf.write_text((f'kept = "{old}"\n' if keep_name else "") + text)
    results = []
    def say(good, what, out):
        results.append(good)
        print(("ok    " if good else "WRONG ") + what + ("" if good else "\n" + out[-1500:]))
    code, out = run(d)
    code2, out2 = test("before") if code == 0 else (1, "")
    say(code == 0 and code2 == 0 and kept.exists(), "a system is stopped with an invoice half made", out + out2)
    rename("counter", "tally", True); rename("invoices", "bills", True)
    code, out = run(d)
    code2, out2 = test("after") if code == 0 else (1, "")
    say(code == 0 and code2 == 0, "two parts are renamed, keep their kept names, and carry on with what they held", out + out2)
    rename("tally", "sums", False)
    code, out = run(d)
    code2, out2 = test("after") if code == 0 else (0, "")
    say(code == 0 and code2 != 0 and "nothing in this system is kept under the name counter" in out2, "rejected: a part renamed without its kept name", out + out2)
    shutil.rmtree(work, ignore_errors=True)
    return results.count(False), len(results)

def main():
    results = [suite(EXAMPLE, CHEATS, EXPECT_ORDERS), suite(NUMBERING, CHEATS_NUMBERING), moving(NUMBERING)]
    failures, total = sum(f for f, _ in results), sum(t for _, t in results)
    print(f"\n{total - failures} of {total} checks behaved as expected")
    sys.exit(1 if failures else 0)

if __name__ == "__main__":
    main()
