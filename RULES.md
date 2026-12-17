# Rules for building a system with pow

These are the instructions for a coding agent. The checker (`python3 tool/pow.py check <system_dir>`) is the authority: work is finished when it prints `PASS`, and not before. If these rules and the checker disagree, the checker wins.

## The model

A system is a tree of components. A person reads it as a diagram and never reads the code, so everything they need must be in the manifests.

- **A parent** is a directory containing only `component.toml` and one sub-directory per child. It has no code. It names its children and declares the wires between them.
- **A leaf** is a small Rust crate with one pure function, `step`. All computation lives in leaves.
- **A wire** carries typed messages. Wires are the only way one component changes another. A wire is either one-way, or request-reply: a request one way and its reply back.
- **A read** lets one component look at a view that another publishes. Nothing can be changed through it. It is the only other kind of connection, and a parent must grant it (see "Seeing what another part publishes").
- **The shared crate** (`shared/`) holds message types and pure helper functions. Any leaf may use it.
- **Effects** (database, network, clock, randomness, files) live outside the root. The system asks for them through the root's `out` ports and receives the answers on its `in` ports.

## Directory layout

```text
<system>/
  pow.toml                 name, budgets, extra workspace members
  shared/src/lib.rs        shared types and pure functions       (you write)
  root/component.toml      the top component                     (you write)
  root/<child>/...         one directory per child, recursively  (you write)
  acceptance/              ordinary Rust crate, end-to-end tests (you write)
  generated/               runtime and viewer                    (never edit)
  shared/src/stored.rs     how state is kept as bytes, when storage is on (written by the tool; never edit)
  Cargo.toml               workspace                             (never edit)
```

In a leaf you write `component.toml`, `src/lib.rs` (plus other `src/*.rs` modules if needed) and `tests/contract.rs`. The checker writes `Cargo.toml` and `src/ports.rs` and overwrites them every run.

## Manifests

Parent:

```toml
purpose = "One or two plain sentences: what this does for its parent."
children = ["coordinator", "inventory", "pricing"]

[ports]
place_order = { dir = "in",  type = "Order",   about = "A customer order to fulfil" }
receipt     = { dir = "out", type = "Receipt" }

[[wires]]
from = "self.place_order"        # one of my in ports, or child.out_port
to   = "coordinator.place_order" # a child's in port, or one of my out ports
```

Leaf:

```toml
purpose = "Keeps the count of each item in stock and sets stock aside for orders."
leaf = true

[ports]
reserve  = { dir = "in",  type = "Order" }
reserved = { dir = "out", type = "Reservation" }

[[contract]]
text = "A count never goes below zero."   # read by a person
test = "never_negative"                    # a #[test] fn in tests/contract.rs
```

- Names are `lower_snake_case`. A child's directory name is the role its parent gives it; choose it from the parent's point of view.
- `type` is the name of a type in `shared`. Omit it for a signal that carries no data.
- A wire may only mention `self` and direct children. To reach deeper, the child must expose a port.
- Every port must be wired, on both sides.

### Request-reply ports

Use a provided or required port for a request and its reply. It counts as one port and is drawn as one wire.

```toml
requests = { dir = "provides", request = "AccountRequest", reply = "Reply" }        # others send requests, I reply
hasher   = { dir = "requires", request = "HasherRequest",  reply = "HasherAnswer" } # I send requests, I get the reply
```

- Write the wire from the requiring side to the providing side: from one of my own `provides` ports or a child's `requires` port, to a child's `provides` port or one of my own `requires` ports.
- A request-reply port takes exactly one such wire on each side, so every reply returns to whoever sent the request.
- In leaf code a request-reply port `p` appears as two variants. For `provides`: `In::P(request)` and `Out::PReply(reply)`. For `requires`: `Out::P(request)` and `In::PReply(reply)`.
- A parent may split its own provided port between children: wire `self.p` to the child that receives the request and wire another child's out port to `self.p_reply`.
- Put an id in the request and repeat it in the reply, because replies can arrive later and in any order.

### Aim for a tree of messages

In every view, the parts and ports, joined by the wires, should form a tree when arrow direction is ignored: no loops. The tree is of messages, because a message is how one part changes another, and the tree is what lets a reader answer "who can change this?". The viewer reports the loop count. Reads are left out of it: a part that only looks at what another publishes is granted a read, which is drawn as a second, lighter layer and counted against a budget of its own (see "Seeing what another part publishes"). Ways to get to a tree:

- Use request-reply ports, so that a request and its reply are one connection and parts do not share a reply port.
- Give each piece of state to the one part that uses it, so nothing has to be announced to several parts.
- When several parts need the same facts and only look at them, have the part that owns the facts publish a view and have the parent grant it to each. Do not wire a part by message to something it only reads: that is what closes loops.
- When a part must change facts another part owns, it sends the owner a message, along the tree.

### The Copy Principle

(David's name for it, 2026-12-15.) Take a shared resource and give each part that uses it an independent copy of its own. If that changes nothing about what the system does, the sharing is an ignorable shared dependence. Drawn as a graph it is a loop, but no signal travels around it: nothing one user does through the resource can reach another user. The sharing is merely a convenience, such as one client, one process or one bill, and it does not count as coupling.

The test is the copying, not the kind of resource. Whether two AI parts use the same client class does not matter, because two clients would answer the same. A database that one part writes and another reads fails the test: if each had a copy, the reader would stop seeing the writes, so the sharing carries a signal and must be drawn as a wire. The same test explains three things already in these rules:
- **Reference data** passes it, because nothing can change it, so a copy for each reader is the same. That is why it is not drawn as a wire.
- **A store** passes it, because each part reaches only its own state there. Giving each part its own store would change nothing.
- **An outside service** such as the hasher or a model passes it when it keeps nothing between calls. That is why separate root ports are the honest drawing (see "A port with several callers"). Sharing one port is a convenience, and it shows up in the view as a loop that does not mean anything.

When the test fails, because a copy would change what the system does, the resource is carrying something between its users, and the design must show that.

## Leaf code

```rust
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ports;
pub use ports::{In, Out};

#[derive(Default)]
pub struct State { /* private fields */ }

pub fn step(state: State, msg: In) -> (State, Vec<Out>) { /* ... */ }
```

- `In` and `Out` are generated from the manifest: one variant per port, in CamelCase.
- `State::default()` is the starting state. Use `pub struct State;` when the leaf remembers nothing.
- `step` must be a pure function of its two arguments. It should not panic; turn bad input into an `out` message.

Not allowed in leaves or the shared crate: `unsafe`, `static` items, atomics, cells (`Cell`, `RefCell` and the like: a value that can be changed through a read-only reference), `std`, any `extern` other than `extern crate alloc;`, `include!`/`env!` macros, linker or `#[path]` attributes, extra crate-level attributes, build scripts, and dependencies other than `shared`.

## Contracts

- A leaf's contract is a list of clauses. Write each one so a non-programmer can read and judge it. State what is guaranteed, not how.
- Each clause names a test in `tests/contract.rs` that exercises `step` directly. The test must really check the clause.
- Prefer a few strong clauses to many weak ones.

## Size budgets

Aim for at most 6 children and 8 ports per component. The checker warns beyond that. If a component is over budget, split it or group related ports; do not raise the budget. What a component publishes and sees is not counted among its ports; what it sees has a budget of its own, 4 (see "Seeing what another part publishes").

## Working method

1. Read the component's manifest and its parent's wires. That is the whole of your context for this component.
2. If the job is too big for one leaf (roughly more than 150 lines), make it a parent: choose children, write their manifests, wire them.
3. Otherwise implement `step` and the contract tests.
4. Run the checker. Fix every error. Repeat until `PASS`.
5. Stay inside the subtree you were given. If you need a port changed, change the manifest of the component that owns it and say so in your report.

## Commands

```text
python3 tool/pow.py check <system_dir>   validate, generate, build, test, export the viewer
python3 tool/pow.py view  <system_dir>   validate structure and export the viewer only
python3 tool/selftest.py                 confirm the checker still rejects known cheats
```

The viewer is written to `<system_dir>/generated/view.html`.

## Bundles, shared ports and reference data

### Bundles

When several ports on one border belong together, gather them under one name. The viewer draws a bundle as a single pill that the reader can expand. A bundle counts as one against the port budget.

```toml
[bundles]
chat = { ports = ["chat_requests", "chat_events"], about = "The chats: requests going in, and each answer coming back" }
```

Use a bundle only when you can say what the ports have in common without listing them. A bundle changes how the border is drawn and nothing else: the ports inside it keep their own types and wires.

### A port with several callers

A provided port normally has one caller. To let several parts send requests to the same port, mark it `many = true`.

```toml
next = { dir = "provides", request = "NumberRequest", reply = "Number", many = true }
```

- In leaf code such a port carries a `Caller` with each request: `In::Next(who, request)`. Return it unchanged with the reply, `Out::NextReply(who, reply)`, and the reply goes to that caller only.
- A parent's own port must also be `many` if several children wire to it, or if it passes requests on to a `many` port.
- Several parts sharing one part this way is still a tree. Several parts sharing an outside service through one root port makes a loop in the view, so give each its own root port unless the sharing matters.

### Reference data

Fixed material that parts read and nothing changes is declared once in `pow.toml`, and each part that reads it says so. It is not a wire, because nothing can be passed through it.

```toml
# pow.toml
[reference]
library = "The books and their search index. Built beforehand; never changed here."

# component.toml
reads = ["library"]
```

What can be looked up in it is a trait in the shared crate, named after it in CamelCase (`library` is `shared::Library`). Every method takes `&self`: reference data can be looked at and never changed. A leaf that reads it is handed it with every message, as an extra argument to `step`, in the order of its `reads`:

```rust
pub fn step(state: State, msg: In, library: &dyn shared::Library) -> (State, Vec<Out>) { /* ... */ }
```

- `step` must still be a pure function: the same state, message and reference data give the same result.
- A leaf that does not list it under `reads` is not handed it and has no other way to reach it. The checker refuses a `step` that takes reference data the manifest does not name, and one that omits what it names.
- The real thing behind the trait is supplied from outside when the system is made (`System::new(library)`). In a contract test, write a small stand-in that implements the trait.
- Keep a leaf's own rules in the leaf. The trait is for finding things; who may see what was found, what is kept and what is refused belong to the part.

### Reference data finds; parts decide

Reference data is outside the diagram, so nothing a reader of the diagram needs to trust may be decided inside it. A lookup is never told who is asking. It returns what it finds, marked with whatever a part needs in order to decide (who may see it, where it may be sent), and the part that asked does the withholding. A promise such as "a reader sees nothing from a work kept from them" then belongs to a part, with a contract clause and a test, and the test can use a stand-in that hands back everything.

A sign this rule is being broken: a part whose contract test can only check that it passed the right argument to a lookup.

## Seeing what another part publishes

There are two kinds of connection. A **wire** carries messages: it is how one part changes another, or asks it something that must be answered from now. A **read** lets one part look at facts another part owns. The owner publishes a **view**; a parent **grants** it to a reader; the reader is handed it, read-only, with every message. Nothing can be changed through a read, and nothing comes back along it.

Do not confuse this with reference data. Reference data (`reads = [...]`) is fixed material from outside the system that nothing in the system changes. A view is made from the state of a part inside the system, and changes as that part's state changes.

### When to use a read, and when a message

- **A read**, for facts another part owns that you only look at: who a reader is, what is in stock, which orders are open.
- **A message**, for anything that changes something, and for a question that must be answered from now. A read shows the owner as it stood when the current outside message arrived (see "One moment" below). If the answer must include what has happened since, inside the same outside message, ask by message.
- A read is not free. It is a dependency: when a part changes what it publishes, every reader is affected. That is why each part has a budget of reads, and why every grant is drawn.

### Publishing a view

A leaf that owns facts may publish one or more views. For each it declares a port and writes one pure function, named after the port, from its state to a value of a shared type:

```toml
[ports]
stock_levels = { dir = "publishes", type = "StockLevels", about = "How many of each item are on hand" }
```

```rust
pub fn stock_levels(state: &State) -> shared::StockLevels { /* ... */ }
```

- The type lives in `shared`, like a message type, and needs a glossary entry. Give it methods for looking things up in it (`levels.of("tea")`); that is the only way a reader can ask it a question.
- Publish a shape made for readers, not the state itself. The part can then still rearrange what it holds.
- The function is worked out from the state alone. It is called by the generated runtime, never kept by the store, and must give the same value for the same state.
- The value is made whole each time it is needed: at most once for each outside message, and only when the publisher or one of its readers runs. Keep it small. A view of everything a large part holds is the wrong shape.

### Seeing a view

A reader declares what it sees. It is handed each view with every message, read-only, after any reference data, in the order declared, each argument named after its port:

```toml
[ports]
stock_levels = { dir = "sees", type = "StockLevels", about = "How many of each item were on hand when the order arrived, to tell which are plentiful" }
```

```rust
pub fn step(state: State, msg: In, stock_levels: &shared::StockLevels) -> (State, Vec<Out>) { /* ... */ }
// with reference data as well:
pub fn step(state: State, msg: In, library: &dyn shared::Library, stock_levels: &shared::StockLevels) -> (State, Vec<Out>) { /* ... */ }
```

- `step` is still a pure function: the same state, message and views give the same result.
- The checker refuses a `step` that takes a view the manifest does not name, one that omits a view it names, and a leaf that declares `publishes` without the function. A reader that tries to change what it sees does not compile.
- In a contract test, make the view by hand and pass it in.

### Granting

A read crosses borders exactly as a message does. A parent has `publishes` and `sees` ports of its own, and grants with `[[wires]]`, written from the publishing side to the seeing side: from a child's `publishes` port or one of the parent's own `sees` ports, to a child's `sees` port or one of the parent's own `publishes` ports.

```toml
[[wires]]
from = "inventory.stock_levels"
to = "pricing.stock_levels"
why = "Pricing sells plentiful items cheaper, so it has to know how many of each are on hand. It only looks."
```

- The types must match. Every grant needs `why`; every `publishes` and `sees` port needs `about`.
- One published view may be granted to several readers. A `sees` port takes exactly one grant.
- A parent cannot grant what was not published, and a view cannot be wired to a message port.
- Every `publishes` and `sees` port must be connected, on both sides, as for message ports.
- In messages from the checker a wire between message ports is called a wire and one between views is called a grant. The summary line counts them apart.

### One moment

A reader sees the publisher as it stood when the current outside message arrived, whatever has run since inside `deliver`. If, within one outside message, the publisher runs and changes and a reader runs afterwards, the reader is still shown the earlier value; in the next outside message it is shown the new one. This is what makes a read safe to leave out of the loop rule: nothing can travel round a loop of reads within one message.

So a part must not use a read to learn what another part has just done for the same outside message. That is a message's job.

### The standing test

Asking the owner by message is what a view means; the read is the same answer, handed over without the asking. Wherever the owner also answers the question by message, its contract must hold a clause that the two agree, with a test that compares them after several changes (`examples/orders`, `inventory`: "What it publishes about stock is exactly what it answers when asked by message."). Where there is no such message, a contract clause says what the view shows, with a test (`examples/numbering`, `counter`). The checker does not yet check that such a clause is there.

### At the edge

- A root or group whose own border has a `sees` port is given the value by whatever drives it. The generated `System` has a setter for each, `show_<port>(value)`, and uses the default value of the type until it is set, so such a type needs `Default`.
- A root or group border `publishes` port gets a getter named after the port, `System::<port>()`. It returns the view as of the last outside message handled to the end.
- A view may not take a name the generated `System` already uses (`new`, `deliver`, `kept`, `trace` and so on). The checker says so.

### What the checker does with reads

- **Not in the loop rule.** The viewer's loop count ignores reads.
- **A budget.** `max_sees` in `pow.toml`, 4 unless set. A component with more `sees` ports than that gets a warning. `publishes` and `sees` ports are not counted against `max_ports`. These numbers are provisional.
- **Loops with a direction.** Reads and messages together can still make real feedback over several messages: A's messages change B, C sees B, and C's messages reach A. The checker looks for these among the leaves (an arrow from A to B when A can send B a message, a request and its reply being two arrows; an arrow from P to R when R sees what P publishes) and gives a warning for every loop through three or more parts that needs at least one read, naming the parts in order. It does not refuse them. For each one, be able to say why it is wanted. Loops made of messages alone are only counted, in one line of the summary. This treatment is provisional too.

The viewer draws reads as dotted lines of their own colour, from publisher to reader, over a picture that was laid out without them. One switch hides them; hovering a part shows its own either way. The side panel of an opened part says what it publishes and what it sees.

## Keeping state across a stop

A system whose state must outlive a stop and a start says so in `pow.toml`:

```toml
storage = true
```

The parts still read and write nothing. Each one says how its state becomes bytes; something outside the system keeps the bytes and hands them back at a start.

- The tool writes `shared/src/stored.rs`: the trait `Stored`, and the macro `stored!`. The shared crate's `lib.rs` must contain `pub mod stored;` and `pub use stored::Stored;`.
- Every leaf says how its state is kept, by naming its fields next to the definition. So does every type the state is made of. Leave a field out and it does not compile.

```rust
#[derive(Default)]
pub struct State { records: BTreeMap<u64, Record>, last_id: u64 }
shared::stored!(struct State { records, last_id });

struct Record { name: String, role: Role }
shared::stored!(struct Record { name, role });
shared::stored!(enum Waiting { Create { asker, now }, Outside(a), Nobody });
```

- The generated `System` then has `kept(part)` (a part's state as bytes), `put_back(part, bytes)`, `take_changed()` (the parts that have run since last asked) and the list `PARTS`. A caller token (`Caller`) is made from the caller's place in the diagram, so one that a part is holding means the same caller after the wiring changes.
- `check` runs every test in `acceptance/` a second time, with every part's state kept as bytes and brought back before every message. A state that does not come back as it was fails there.

The kept bytes are meant to outlive the code that wrote them, so change a state with this in mind:

- **Adding a field** is safe when it can start empty: a number, a text, a list, a map, an `Option`. Old bytes load with it empty.
- **Removing a field** is safe. Old bytes load and the field is dropped.
- **Adding a variant** to an enum, or reordering variants, is safe.
- **Renaming a field or a variant, removing a variant, changing a field's type, or adding a field that cannot start empty** makes old bytes fail to load, with a reason naming the type and the field. That is deliberate: it never loads as something else. Such a change needs a step that rewrites what was kept, written for that change.
- **Renaming or moving a part**: its state is kept under a name, which is its path unless its manifest says another. So when a part that holds state is renamed or moved, give it the name it had, in its `component.toml`, and what it held follows it:

  ```toml
  kept = "orders/drafts"      # where this part was when its state was first kept
  ```

  Caller tokens are made from this name too, so a token another part is holding still means this part. Two parts may not be kept under one name. Without the line, the state stays under the old name and the part starts empty: whatever keeps the bytes must report what it could not place, and not start quietly without it. The generated `System` lists the names as `KEPT`, beside `PARTS`.

### One outside message at a time

`System::deliver` takes one message from outside and handles it to the end: every message it causes inside is delivered, in order, before `deliver` returns, and nothing else can be delivered meanwhile. So when one part asks another and combines the answer with what it holds, nothing has changed in between. A part may rely on this within one outside message, and on nothing across two: an answer that must come from outside (a model, the hasher) arrives as a later outside message, and anything may have happened before it.

### A state too large to keep whole: tables

A state is kept whole: one change, and all of its bytes are written again. That is right for most parts. A part whose state grows with use (every piece of every answer, every saved conversation) may instead hold some of its data in **tables**, whose rows are kept one at a time.

```rust
use shared::stored::Table;

#[derive(Default)]
pub struct State {
    last_id: u64,
    answers: Table<ChatId, Latest>,
    pieces: Table<(ChatId, u32), ChatEvent>,
}
shared::stored!(struct State { last_id } tables { answers, pieces });
```

- A `Table<K, V>` is a map (`get`, `get_mut`, `insert`, `remove`, `retain`, `iter`, `range`, `len`) that remembers which rows were put in, changed or taken out. It is a value like any other: the part stays pure, reads and writes nothing, and never names where a row is kept. `step` is written as before.
- Only a state may hold tables, and only as its own fields. A table inside another kept type does not compile.
- The generated `System` has `take_rows(part)` (the rows that changed since last asked; one with no value was taken out), `rows(part)` (all of them) and `put_row(part, table, key, value)`. `kept(part)` leaves the tables out. Whatever keeps the bytes writes, for each part that ran, its `kept` bytes and its changed rows, in the same one piece; at a start it calls `put_back` and then `put_row` for every row.
- Choose the rows so that one message changes few of them. A row is still written whole: a list that grows inside one row has only moved the problem. Give each thing that is added its own row (a key of two parts, such as chat and number, and `range` to read them back together).
- `get_mut` counts the row as changed whether or not anything is then changed. Read with `get`.
- Say in the contract what is kept a row at a time, with a test that asks the state for its changed rows (`shared::Stored::take_rows`), as for any other promise.
- A field that was kept whole and is made a table under the same name refuses to load ("was kept whole and is now a table"): its rows would otherwise be quietly lost. A table under a new name starts empty, and the old field is dropped like any removed field. A row kept for a table the state no longer has refuses to load. Within a row, the rules above for changing a type hold.
- Everything is still held in memory and loaded at a start. Tables change what is written, not what is held.

### How tables are laid out in the store

A part says only that something is a table. How its rows are laid out in the store is said apart from the part, in `pow.toml`, and can change without the part changing:

```toml
[[layout]]
part = "conversations/answering/delivery"   # the name the part is kept under
table = "pieces"
how = "rows"                 # "rows": each row kept on its own (the default). "whole": the table kept as one piece.
into = "answer_pieces"       # optional, with "rows": a table of the store for these rows alone
about = "Pieces are by far the most rows kept, so they have a table of their own."
```

- A table not named is kept a row at a time in the store's common table.
- The checker refuses a layout for a part or a table that is not there, and one with no `about`.
- The generated `System` carries the declaration as `LAYOUT`. Whatever keeps the bytes follows it, records in what it keeps which layout that is in, and, when the declared layout differs at a start, moves what is kept to the new one, all of it or none, before anything is loaded.
- This is the first piece of a wider rule (see `PersistenceIdea.md`, "A change of direction"): the tree says who owns each fact; where and how it is kept is free, behind a mapping that is checked.

Whatever keeps the bytes is an adapter outside the system. It must: load before the first message; after each `deliver`, write what changed in one piece (all of it or none) before any reply is sent out; and stop if a write fails.

### Stores

A store is where a branch's parts have their state kept. It is a property of the branch, not a wire: each part reaches only its own state there, so a store carries nothing from one part to another (see `PersistenceIdea.md`, "pooling"). With `storage = true` and nothing more said, one store covers the whole system. To name it, or to give branches their own, declare stores in `pow.toml`:

```toml
[stores]
ledger = { branch = "", about = "One file on the machine the system runs on." }          # "" is the whole tree
drafts = { branch = "orders/drafts", about = "Kept apart, because it is cleared nightly." }
```

- A part's store is the one on its nearest ancestor that has one. A branch has at most one store.
- With stores declared, every leaf that keeps state must be covered by one. `check` fails otherwise.
- The declaration describes; it does not yet change how state is kept. Whatever keeps the bytes outside the system should follow it.

The viewer shows, on each box: a dot when it (or a part inside) keeps state, a bar along the bottom when a store belongs to that branch, and a diamond when it reads reference data (solid on the part that reads, hollow on a parent with such a part inside). The opened component's frame says, beside its name, where its state is kept and what it reads. None of these are lines, because nothing travels along them.

## Testing a group on its own

A parent can be run as if it were the whole system. List it in `pow.toml`:

```toml
groups = ["conversations/saved"]
```

The tool then writes a crate `generated/groups/<path>` (named `g_` plus the path joined by double underscores) with the group's own border as `RootIn` and `RootOut`. A test in `acceptance/tests/` drives it and plays everything beyond that border. Use this to check that the parts of a group work together through their real wiring before the rest of the system exists. Nothing is wired by hand in such a test: if the wiring is wrong, the test shows it.

## Explanations for the reader

The person reading the diagram does not read code. Everything they see when they hover or click comes from text you write, so the checker requires all of it. Write for someone who knows the product but not software: plain words, full sentences, no type names or jargon unless the glossary explains them.

| Where | Field | What to write |
|---|---|---|
| Every component | `purpose` | What it is and does, on its own terms |
| Every component except the root | `role` | What it does for the parts around it: its place in the parent's picture |
| Every port | `about` | What crosses here and what it is for |
| Every wire | `why` | Why these two are connected: what one needs from the other |
| Every `publishes` and `sees` port | `about` | What is published here, or what the part sees here and what for |
| Every grant | `why` | Why this part may see that |
| `glossary.toml`, `[types]` | one entry per message type | What this kind of message is, in plain words |
| `glossary.toml`, `[terms]` | as needed | Any other word a reader may not know (for example "hash" or "token") |

```toml
[[wires]]
from = "joining.new_account"
to = "accounts.new_account"
why = "Joining decides whether someone may come in, but only accounts can make an account."
```

When you change a wire or a port, update its explanation in the same change. An explanation that no longer matches the wiring is worse than none.

## Terms

These follow common usage where there is one.

| Term here | Meaning | Also known as |
|---|---|---|
| Component | A node in the tree: a parent or a leaf | Composite and primitive component |
| Port | A named, typed point where messages cross a component's boundary | Port (UML, SysML, AUTOSAR) |
| Provided port | Others send requests; this component replies | Provided interface, export, server port, inbound port |
| Required port | This component sends requests; someone else replies | Required interface, import, client port, outbound port |
| In and out ports | One-way messages with no reply | Sender and receiver ports, events |
| Wire | A connection between two ports, declared by the parent | Connector |
| View | A value a part publishes from its state for others to look at | Read model, projection, materialised view |
| Read, grant | A parent's permission for one part to see a view another publishes | Snapshot read |
| Reference data | Fixed material from outside that parts read and nothing changes | Static data, configuration |
| Contract | The testable clauses a leaf guarantees | Postconditions and invariants |
| Shared crate | Types and pure functions any leaf may use | Shared kernel, common schema |
| `step` | The pure function from state and one message to new state and messages | Transition function, reducer |
