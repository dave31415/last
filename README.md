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
cd systems/theo/adapters && cargo test           # should end: 13 passed, after 8 passed; then 6 passed for the store
```

The store (`systems/theo/adapters/store`) keeps what Theo's parts hold in one SQLite file, so that Theo can stop and start with nothing lost. Its tests need no library data.

`library_data.py` needs PyYAML and a copy of the original Theo with its index built. Without the data the adapter's tests say they were skipped and pass. Never commit `data/`: the text is partly in copyright.

## Looking at a design

To look at a design, run `python3 tool/pow.py view systems/theo` and open `systems/theo/generated/view.html`.
