# last

Diagram-first programming: software a person can understand without reading code.

The person reads a diagram of interacting parts and the plain-language text attached to it. An agent writes all the code. Every view is a small graph, every view is a tree, and parts affect each other only through the wires drawn.

This is an experiment in progress.

- `STATUS.md`: what the project is, what is done, and what is next. Start here.
- `RULES.md`: the rules a coding agent follows.
- `tool/pow.py`: the checker, code generator and viewer export.
- `examples/`: two small systems.
- `systems/readers/`: a real slice, implemented in Rust.
- `systems/theo/`: the design of a whole application, in progress.
- `repos/theo/`: a snapshot of the application being rewritten. It has its own licence.

To look at a design, run `python3 tool/pow.py view systems/theo` and open `systems/theo/generated/view.html`.
