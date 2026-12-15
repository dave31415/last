# Prototype Plan: Diagram-First Programming

Companion to `HierarchicalProgrammingStrategy.md`. This plan covers a first prototype only: enough to test the idea, with no new language, no proofs and no runtime isolation.

## 1. What we are testing

A person who never reads the code can correctly reason about what a program does, and what it cannot do, from a generated interaction diagram plus readable contracts, while a coding agent writes all of the code.

Two claims to test:

1. **Human claim:** every view is a small graph (about five or six boxes), and conclusions drawn from it are valid. In particular, two boxes with no drawn path between them cannot affect each other.
2. **Agent claim:** an agent working one subtree at a time, against a checker, builds the system at comparable or lower cost than a conventional build, and the gap improves as the system grows.

## 2. Decisions made so far

| Topic | Decision |
|---|---|
| Structure | Components form a tree. The directory tree is the component tree. |
| Parents | Declarative wiring only. No computation. Coordination logic, when needed, is a child with its own contract. |
| State | No shared mutable state. A stateful component is a pure step function; the runtime stores its state value between events. |
| Pure code | Shared freely as "vocabulary" (types and pure functions). It never appears as an edge. |
| Independence | Components can affect each other only along drawn wires. This is enforced by the checker, not by convention. |
| Naming | A parent names each child by the role it plays. The child's internal name is separate. A flow has one canonical name and a direction; the viewer renders "supplies X" or "receives X" depending on where you stand. |
| Ports | Three kinds: provides (started by the parent side), requires (started by the child), emits (unprompted events). |
| Trust | The checker is trusted for structure. Tests are trusted for behavior. The person judges only whether contracts say what they meant. |
| Leaf language | Restricted Rust. Treated as swappable. |

## 3. Pieces to build

### 3.1 Manifest (the diagram as data)

One `component.toml` per directory, containing:

- Purpose: one or two plain sentences.
- Ports: name, kind (provides, requires, emits), message type.
- Children: role name and the directory that implements it.
- Wires: which port connects to which, among the children and the component's own ports.
- Contract: concrete examples (messages in, state and messages out) and named properties.
- For edge adapters only: the capabilities granted (network, disk, clock).

Prototype simplification: every flow is a one-way typed message. A request and its reply are two flows paired by a correlation id.

### 3.2 Leaf crates

Each leaf is a Rust crate exposing one function:

```rust
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

pub fn step(state: State, msg: In) -> (State, Vec<Out>) { ... }
```

Restrictions, all enforced by the checker:

| Restriction | What it removes |
|---|---|
| `#![no_std]` with `alloc` only | Files, network, clock, threads, environment: all ambient I/O |
| `#![forbid(unsafe_code)]`, edition 2024 | FFI, `static mut`, linker tricks |
| No `static` items, no `core::sync::atomic` | State hidden between calls |
| Dependency allowlist | Crates that reintroduce the above |
| No `build.rs`; proc macros only from an allowlist | Arbitrary code at compile time |
| Clippy denies for `unwrap`, `panic`, indexing (second pass) | Panics as an undeclared effect |

### 3.3 Vocabulary crates

Shared message types, state types and pure helper functions. Same restrictions as leaves. Any component may depend on them.

### 3.4 Checker

One command that passes or fails, with messages an agent can act on.

1. **Structure:** manifests form a tree; children and ports per node are within budget; wires connect ports of matching type; directories match manifests; no stray files.
2. **Leaves:** required attributes present; no statics; dependencies on the allowlist; `step` signature matches the declared ports.
3. **Sandbox proof:** compile each leaf to `wasm32-unknown-unknown` and assert the module has zero imports.
4. **Behavior:** run contract examples and property tests against `step`.
5. **Budgets:** report child count, port count and depth per node.

### 3.5 Runtime

A small trusted program that loads the manifests, holds each component's state value, and delivers messages along the wires in a deterministic order. It records every message, so any run can be replayed.

Real effects live in a few adapter nodes at the edge (HTTP, storage, clock), written in ordinary Rust and declared in the manifest. These are the only code exempt from the leaf restrictions, and the diagram marks them.

### 3.6 Viewer

Generated from the manifests, never written by hand or by the agent.

- **Tree view:** click a box to see its purpose, ports, children, wires and contract; click a child to descend.
- **Trace view:** follow one recorded request through the tree.

### 3.7 Agent setup

- A rules file describing the leaf shape, the restrictions and the workflow: read the contract, decompose or implement, run the checker, repeat until it passes.
- A hook limiting writes to the assigned subtree. A port change requires editing the parent's manifest, which is a separate, visible step.

## 4. Example application

A small order-checkout service, chosen because it includes the three hard cases named in the strategy document:

- **Shared dependency:** pricing and invoicing both need tax rules.
- **State:** a cart and an inventory count.
- **Asynchronous interaction:** a payment adapter that replies later, or not at all.

Build it twice with the same agent and budget: once under this system, once as conventional Rust with the same acceptance tests.

## 5. Order of work

1. Manifest format and structural checks.
2. Leaf restrictions and the Wasm import check.
3. Runtime with message log.
4. Tree viewer.
5. Agent rules and write-scope hook.
6. Build the example application through the agent.
7. Build the conventional baseline.
8. Trace viewer.
9. Run the evaluation.

In parallel, and independent of all of the above: measure two or three existing codebases to see how wide their boundaries get under the best tree decomposition, with pure utilities excluded. This indicates how often real programs fit the model.

## 6. Evaluation

| Question | Measurement |
|---|---|
| Can a person reason from the diagram alone? | Give someone the viewer and no code. Ask them to predict outcomes ("what happens if payment never replies?", "can invoicing change inventory?"). Score accuracy and time. |
| Does every view stay small? | Children, ports and wires per node; contract length per node. |
| Does the checker hold? | Instruct an agent to cheat (hidden state, lateral calls, I/O from a leaf). Count what gets through. |
| What does it cost the agent? | Tokens, time and checker iterations per accepted change, against the baseline. |
| What does it cost at run time? | Latency and throughput against the baseline. |
| How do changes behave? | Apply the same three feature changes to both builds. Compare files touched and manifests touched. |

## 7. Open decisions

Each has a default the prototype will use unless changed.

| Decision | Default | Alternative |
|---|---|---|
| Sibling wires | Allowed, declared by the parent and drawn in its diagram | Star only: every flow goes through a coordinator child, which gives the simplest independence rule |
| Budgets | At most 6 children and 8 ports per node, reported as warnings | Hard failures |
| Contract form | Examples plus property tests | Formal contracts with proofs (later phase) |
| Capability forwarding | Each ancestor lists the requires ports it forwards | Named bundles, so intermediate nodes forward a group under one name |
| Manifest syntax | TOML | A purpose-built composition language (later phase) |

## 8. Deliberately left out

- Running leaves inside a Wasm sandbox (the import check stands in for it).
- Formal verification and proof certificates.
- An optimizing compiler that removes message-passing overhead.
- Concurrency: the runtime is single-threaded.
- Resource budgets and timing guarantees in contracts.
