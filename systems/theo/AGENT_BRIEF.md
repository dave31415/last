# Common brief for agents working on the Theo rewrite in `last`

(Kept in the repo since 2026-12-16, after a restart cleared the scratch copy. Bring the "State of main" section up to date before sending agents out.)

## What this is

`/home/ubuntu/code/last` is a project about diagram-first programming. Its test case is a rewrite of David's app Theo under `systems/theo`. Read `README.md`, `RULES.md` and the top of `STATUS.md` before you start. The aim of this run is the original's full functionality, so that the two can be compared fairly: do not build less and call it simpler.

- A system is a tree of components. Parents are wiring only. Leaves are pure `step(state, msg) -> (state, outs)` in restricted Rust (`#![no_std]`, only the `shared` crate). Contracts are plain clauses, each with a named test. Every view must stay a loop-free tree. Budgets: 6 children, 8 ports.
- "The library finds, the parts decide": a lookup is never told who is asking; what a reader, a visitor or the AI may be given is decided in a part, with a contract clause and a test using a stand-in library that hands back everything. Never in the door or an adapter.
- Adapters (`systems/theo/adapters`: `library`, `store`, `host`) are a separate cargo workspace. The door only translates HTTP to messages and back.
- The yardstick: avoid a local change with a surprising effect far away. Where you meet one, say so in your report; it is a finding.

## Hard rules

1. FIRST, in your worktree: `git merge --ff-only main`, so that you start from the local main (a worktree may begin from an older commit).
2. A build folder of your own: `export CARGO_TARGET_DIR=/home/ubuntu/code/last-target-<a short name of your own>`. Never one another agent uses: a shared one gave wrong builds. Delete it when you have reported. Run `. ~/.cargo/env` first. Theo's workspace builds with `--offline`.
3. The library data: make a link in your worktree, `ln -s /home/ubuntu/code/last/data data` (it is git-ignored only as a folder: never commit the link).
4. NEVER `git add -A` or `git add .`: name the folders you add (for example `git add systems/theo`). A private file and the `data` link sit in the top folder and must never be committed. Do not open or read `temp_data.tar.gz`.
5. The original Theo, `/home/ubuntu/code/theology` (live checkout) and `repos/theo` (older snapshot in this repo): READ ONLY. Never write, build or run inside them. To run the original's Python, copy what you need to a scratch folder and run it there against `/home/ubuntu/code/last/data`.
6. Do not touch `tool/`, `examples/`, `figures/`, `viewer/`, `STATUS.md`, `PersistenceIdea.md`, or the store adapter (`systems/theo/adapters/store`), unless your task says so.
7. Avoid adding a port to the root border: the store's test names every root OUT port and would stop building. If the honest design needs one, build it, leave that test alone, and say so first in your report.
8. Generated files (`systems/theo/generated/**`, each leaf's `src/ports.rs` and `Cargo.toml`, `systems/theo/Cargo.toml`) are written by `python3 tool/pow.py scaffold systems/theo`. Never edit or merge them by hand.
9. Do not run the real AI (`claude`) unless your task says so; it costs money. The host has a stand-in model for tests.
10. Do not push. Commit on your worktree's branch only.
11. Scratch files: only in a folder of your own, `/tmp/claude-1000/s/117263570733/scratchpad/<your short name>/`. Never move, replace or delete another agent's folder there.
12. If the permission system refuses something, do not look for another way. Say so in your report.

## Finishing

1. `python3 tool/pow.py check systems/theo` prints PASS (structure, source rules, build and tests).
2. `cargo test` in `systems/theo/adapters` passes.
3. You wrote nothing in `/home/ubuntu/code/theology`.
4. Commit on your branch, naming the folders you add.
5. Delete your build folder.
6. Report, plainly, for a reader who does not read code: what is done and tested, what is rough, what is not done; numbers from any comparison with the original; parts, ports, wires and shared types added; design findings (loops, relays, oversized parts, decisions that ended up outside the diagram, far-away effects); departures from the original and what you could not check. Do not flatter the result.

## State of main when you start (2026-12-17)

Main is at commit 7f3e77b or later. Search by meaning needs `data/models/` (reached through your `data` link). After `git merge --ff-only main`, check that `systems/theo/root/conversations/answering/briefing` exists.

On main: public links and the public page with a person, place and events (`conversations/public_links` = `pages`, `showing`, `lookups`; `door_public.rs`, `door_pictures.rs`); people, places and events (`browsing/names`); the owner's pages (`readers/overview`, `door_owner.rs`); the library pages (`browsing/books`, `scripture`, `search`; `door_books.rs`); the AI agent's lookups through `conversations/answering/briefing` (host `lookups.rs`, library `st*.rs`). `tool/pow.py scaffold` now also writes `generated/tree.html`.
