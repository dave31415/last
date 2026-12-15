# last

Diagram-first programming: software a person can understand without reading code.

The person reads a diagram of interacting parts and the plain-language text attached to it. An agent writes all the code. Every view is a small graph, every view is a tree, and parts affect each other only through the wires drawn.

This is an experiment in progress.

- `STATUS.md`: what the project is, what is done, and what is next. Start here.
- `RULES.md`: the rules a coding agent follows.
- `tool/pow.py`: the checker, code generator and viewer export.
- `examples/`: two small systems.
- `systems/theo/`: a whole application, designed and written in Rust. Start with its diagram.
- `systems/readers/`: an earlier slice, now also inside `systems/theo/`.
- `figures/`: pictures setting the original application beside the rewrite. Start with `figures/README.md`.
- `repos/theo/`: a snapshot of the application being rewritten. It has its own licence.

## What you need

- **Rust 1.85 or later.** The code is written in the 2024 edition, which older compilers do not have. Developed with 1.98.
- **Python 3.11 or later.** The tool reads its files with `tomllib`, which arrived in 3.11. Developed with 3.15. It uses only the standard library.
- Nothing else. The Rust code depends on no outside libraries, so there is nothing to download and every build can run with `--offline`.

If the machine has no Rust, install it for your own user with the official installer (no `sudo`; it also needs a C compiler such as `gcc` for linking):

```
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o rustup-init.sh
sh rustup-init.sh -y --profile minimal
. "$HOME/.cargo/env"                       # puts cargo and rustc on the path in this shell
```

To check that everything works after cloning (the first build takes a few minutes):

```
python3 tool/pow.py check systems/theo     # should end: PASS: structure, source rules, build and tests
python3 tool/selftest.py                   # should end: 38 of 38 checks behaved as expected
```

## The real library

Theo's parts read the library through a trait and are tested with small stand-ins, so none of the above needs the real library. The library adapter (`systems/theo/adapters/library`) is what stands behind that trait for real: it reads the index the original Theo builds. It is a separate workspace, because it uses three outside libraries (`rusqlite`, `serde_json`, `regex`), which cargo downloads the first time.

```
python3 tool/library_data.py /path/to/theology   # copies the index into data/ (2.5 GB; git ignores it)
cd systems/theo/adapters && cargo test           # should end: 13 passed, after 8 passed; 6 for the store; 1 for the host
```

The store (`systems/theo/adapters/store`) keeps what Theo's parts hold in one SQLite file, so that Theo can stop and start with nothing lost. Its tests need no library data.

## Running Theo

The host (`systems/theo/adapters/host`) is the program that runs Theo: it takes requests from browsers, delivers them to Theo one at a time, has the store keep what changed, and does what Theo asks the outside for. The AI models are reached through the Claude program (`claude`) installed and signed in on the machine; no key is held by Theo.

```
cd systems/theo/adapters
cargo run -p theo_host -- serve --data ../../../data --state ../../../state --web /path/to/theology/web/dist
```

Then open http://127.0.0.1:8088 on the same machine. `--web` is the original Theo's built front end, which the host serves as it is (add `--instructions /path/to/theology/study/CLAUDE.md` to give the agent the original's instructions); the host answers at the original's addresses (`STATUS.md` lists which, and how closely). In a new Theo, open http://127.0.0.1:8088/api/setup first to make the owner's account. State (accounts, conversations) is kept under `state/`, which git ignores. `cargo test` in that folder also runs the host's test, which uses a stand-in for the AI and calls no model.

`library_data.py` needs PyYAML and a copy of the original Theo with its index built. Without the data the adapter's tests say they were skipped and pass. Never commit `data/`: the text is partly in copyright.

## Looking at a design

To look at a design, run `python3 tool/pow.py view systems/theo` and open `systems/theo/generated/view.html`.
