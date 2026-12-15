# Writing a part of Theo: brief for an agent

You are writing ONE part (a "leaf") of a larger system. Read this whole file first.

## What is going on

- The project is `/Users/david/code/last`. It is an experiment: a person reads only a diagram of parts and the plain sentences attached to it, and agents write all the code. Read `/Users/david/code/last/RULES.md` (the rules for a part) before anything else.
- The system is `/Users/david/code/last/systems/theo`: 20 parts. The design (every `component.toml`), the message types (`shared/src/*.rs`) and a generated skeleton for each part already exist, and the workspace builds. Ten parts are already written and tested together; you are in the second round, writing one of the rest.
- **Nine agents, you among them, are each writing a different part at this moment, in this same folder.** Things are moving everywhere around you. A coordinator (the agent that started you) reads every report, resolves anything that touches more than one part, and makes all shared changes. You cannot talk to the other agents and you do not need to: a part depends only on its own `component.toml` and on the shared types, never on another part's code.

## Staying off each other's toes

- **Write only inside your own part's folder**: `src/lib.rs` (and other `src/*.rs` if you want), and `tests/contract.rs`. Nothing else, anywhere.
- **Never edit**: `shared/` (any file), any `component.toml` (yours included), `glossary.toml`, `pow.toml`, any `Cargo.toml`, `Cargo.lock`, `src/ports.rs`, anything under `generated/`, or any other part's folder. These are either shared or generated.
- **Never run** `tool/pow.py` in any mode (it regenerates files under everyone), `cargo build --workspace`, `cargo test --workspace`, `cargo clean`, `cargo fmt`, or any git command that changes anything.
- **Build and test only your own crate**: from `/Users/david/code/last/systems/theo`, run `cargo test --offline -p <your crate>`. If cargo says it is waiting for a lock on the build directory, another agent is building; just wait. Other parts may be half-written and broken at any moment; `-p` keeps you from compiling them. If the `shared` crate itself fails to compile, the coordinator is mid-change: wait a minute and retry, a few times, before reporting it.
- **The library.** If your manifest says `reads = ["library"]`, everything you may look up is in `shared/src/library.rs` (the `Library` trait). It is deliberately small and some of its records are loose. If a lookup you need is not there, or a record lacks a field, do not edit the trait: use the nearest lookup, and say exactly what you need added in your report. In tests, write a small stand-in that implements only the lookups you use (the trait's defaults find nothing). `root/conversations/answering/directing` is a finished part that reads the library; see its `tests/contract.rs`.
- **Also never touch** `acceptance/` (tests that run several parts together; the coordinator owns them).
- **If something outside your folder is wrong or missing** (a shared type lacks a field you need, a port is missing, the contract cannot be met as worded, two rules conflict): do NOT fix it and do NOT work around it by guessing silently. Finish everything you can, make the most reasonable assumption so your part still compiles and its tests pass, and state the problem precisely in your report: what you need changed, in which file, and why. The coordinator will make the change and come back to you.

## What to write

1. Read your part's `component.toml`: its `purpose`, `role`, ports and contract. Read its parent's `component.toml` for the wires and their `why`. Read `src/ports.rs` (generated: the `In` and `Out` enums). Read the shared types your ports use, in `shared/src/`. `shared/src/lib.rs` lists the files and the conventions.
2. Replace the stub in `src/lib.rs` with the real part. Keep the header exactly:
   ```rust
   #![no_std]
   #![forbid(unsafe_code)]
   extern crate alloc;

   mod ports;
   pub use ports::{In, Out};      // plus `Caller` if ports.rs defines it
   ```
   Remove the `POW-STUB` comment line. `step(state: State, msg: In) -> (State, Vec<Out>)` must be a pure function and must not panic. If your manifest says `reads = ["library"]`, `step` takes one more argument, `library: &dyn shared::Library` (the stub already has it); see `shared/src/library.rs` for what can be looked up and how a test stands in for it. `State` must derive `Default` and have private fields. No `std`, no statics, no unsafe, no dependencies but `shared`.
3. Write `tests/contract.rs`: one `#[test] fn <name>()` for every `[[contract]]` clause, with exactly the `test` name given in `component.toml`. Each test drives `step` directly and must really check its clause. Add other tests as you see fit. Tests may use `std`.
4. Aim for about 150 lines in `lib.rs`; up to roughly 250 is acceptable if the part needs it. If it truly cannot be done in that, say so in the report.

## Conventions (follow them; they keep the parts consistent)

- Every request from outside carries `id` (repeat it in the reply) and `now` (seconds). Never invent a time; use the `now` on the message in hand.
- Reply to an outside request with `Reply { id, result }`. `Ok(Answer::...)` on success; `Err(sentence)` when refused, where the sentence is what the person will read. Where the original Python has a sentence for the same refusal, use its wording.
- "The owner only" operations: refuse anyone whose `reader.owner` is false.
- A request that must wait for a reply from another part (a `requires` port) is kept in a map in your state, keyed by your own counter, which you send as the `id` of your request and get back in the reply. Finish the outside request when the reply arrives. See `/Users/david/code/last/systems/readers/root/membership/joining/src/lib.rs` and its `tests/contract.rs` for a finished part written this way; it is the model to follow for style and size.
- A port marked `many = true` gives you a `Caller` with each request; hand the same `Caller` back with the reply.
- If a contract test needs to see inside your state, add a small `pub fn` on `State` for it (as `joining` does).
- The original program is Python, a read-only snapshot in `/Users/david/code/last/repos/theo/` (`src/` and `tests/`). Use it for behaviour, limits, default values and wording. Do not copy its structure: there, everything shares a database; here, your part owns its own state as plain values and nothing else can touch it. Never modify anything under `repos/`.

## Your report (your final message)

The coordinator reads it; the person does not. Keep it short and exact:

1. Result of `cargo test --offline -p <your crate>` (pass counts, or the failure).
2. Lines in `lib.rs`.
3. Every assumption you made where the design or types did not decide the matter.
4. Every change you need outside your folder: file, what, why. Say "none" if none.
5. Anything in the design that looked wrong, awkward or dishonest from where you sat.
