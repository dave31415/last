# The goal

Stated by David on 2026-12-17, during the reflection on Last after the Theo run. Lightly edited by
Claude; the last section is Claude's and is marked so. Judge every idea for Last against this page.
The findings it follows are in [Learnings.md](Learnings.md); the proposals are in
[MissingIdeas.md](MissingIdeas.md).

## Why

We want to give AI agents more responsibility for software without walking away from it, throwing
our hands up and saying we just don't know how the software works. So the difficulty of
understanding how a piece of software works has to be made as small as it can be.

## What the developer should be able to do

Look at a tree graph that represents the codebase accurately, and understand at a glance what
connects to what. Then walk the graph and learn about each piece and what it does, going only as
deep as they need:

1. **The name and description** of a piece. This should be enough most of the time.
2. **A chat**, raised by a button, when the name and description do not do it well enough.
3. **The technical signature**: the functions and classes of the piece. If they do not know Rust
   well enough, they can ask what it means.
4. **The actual code files**, with the chat able to explain the code or walk them through it.

**And follow what happens, in order** (David, 2026-12-17). The graph so far shows what connects to
what, and nothing about time or order. The developer should be able to ask: "show me what happens
when I ask Theo a question." The visualization shows where the action enters and the path the
signal takes through the graph.

The graph and the code should be enough to show the paths: they should be known when the system is
compiled, without running it. The one difficulty is branching. There can be several paths, but
they can be listed and each one shown.

The paths are not all shown at once. The developer goes through them one at a time, starting at
any place. In theory there could be thousands; often there will be only a few.

There is also value in showing them all at once: it shows the blanket of things affected by an
event.

The visualization for this is not yet in place. This is the experience we are aiming for.

Two words in the first sentence carry the weight:

- **Accurately.** What the graph shows must be what the code does. A connection the graph does not
  show is a way for a change to have an effect the developer cannot see.
- **At a glance.** The graph must stay simple enough to take in. A graph that is accurate but
  crowded fails as much as one that is clean but incomplete.

## What is still uncertain

Whether we can write a program that writes code in this form, or refactors existing code into it.
And around that:

- What are the limitations?
- Does this mean we cannot write all kinds of software?
- Do we need to back off a bit, because nothing can be that simple all the time?

We want this to work for all software. Where it cannot be fully simple, it should at least minimize
the difficulty of understanding how the software works.

## A closed vocabulary (proposed 2026-12-17, not yet agreed)

Claude's proposal; David asked for it to be written here. Nothing in it is built.

Last needs several mechanisms underneath (a generic runtime at the edge, snapshots for reads,
grants passed down by parents). The developer should not have to learn them. They learn a small,
closed set of kinds of thing the graph can show:

1. **A part:** a box with a name and a description.
2. **Tells:** one part can change another. These are today's wires, and they form the tree.
3. **Sees:** one part can read what another publishes. It cannot change anything.
4. **Keeps:** what a part stores.
5. **Outside:** a way in or out of the system: a web address, the AI, the library, the clock.

The principle:

- **The list is closed.** In an ordinary codebase the kinds of connection are open-ended (a call,
  a global, a shared table, a file, a cache, a setting), and one never knows all have been found.
  Here the tool refuses code that connects in any other way. That is what makes the graph accurate.
- **Every kind costs learning.** A new idea for Last must fit one of the five or justify a sixth.

How the visualization would show it:

- The tree of "tells" stays the main picture, drawn solid. It is the "at a glance" view.
- "Sees" is a second layer: select a part and its read lines light up in a lighter style, with a
  switch to show them all. They never disturb the tree's layout.
- The outside is drawn at the border: the ways in are listed on the root's edge, and outside
  things have a shape of their own.
- Every part answers the same four questions in its panel: what it keeps, who can change it, what
  it sees, and what it reaches outside.

Not sure to fit the five: work that spans several messages (idea 4 in MissingIdeas.md), and the
library's heavy computation, which today sits in an adapter. Either might need a sixth kind.

This proposal rests on one thing that is agreed (David, 2026-12-17): a read ("sees") is drawn and
budgeted but does not count in the loop rule. See idea 1 in MissingIdeas.md. The vocabulary as a
whole is still a proposal.

## Paths, known at compile time (Claude's notes on David's point, 2026-12-17; not agreed)

- **What the graph gives today.** From a way in, every part and port a message could reach. The
  tool already works this out (`routes` in `tool/pow.py`). It does not know which message a part
  sends on after it receives one, because a part is one function from any message to any messages.
- **What the code can add.** For each part: "when this arrives, it may send these". The surest way
  is to declare it for each in port and have the generated types allow only the declared out
  ports, so that the Rust compiler refuses a part that sends anything else. The tool then joins
  these from each way in. The result is exact about what may happen, and needs no run.
- **Branches.** Listed, as David says: each place a part may send one thing or another is a fork,
  and each fork should carry a plain clause saying when ("if the reader has none left: refuse").
- **One at a time, from any place.** Pick any way in, part or port and step forward ("what happens
  next") or backward ("what could have led here"). At a fork the developer is shown the few
  choices there, each with its clause, and picks one. So they never face more than one fork at a
  time, however many whole paths there are. Where the paths from a place are few, they are also
  offered as a short list.
- **The blanket: all at once, without order.** Every part and wire that any path from an event
  can touch, lit together. It does not multiply as paths do: it is the set of things reached, so
  it stays readable however many paths there are. Backward, it is everything that can affect a
  part. This is the yardstick made visible: how far an effect can reach. It is the per-event form
  of "the reach of a change" in MissingIdeas.md. Reads ("sees") belong in it too. The tool can
  draw a loose blanket today from the wires alone. It will be too wide, because it assumes a part
  may send anything after receiving anything. With each part declaring what it may send for what
  it receives, the blanket becomes tight.
- **The size of a blanket is a measure.** A small one can be held in mind whole, by a developer
  or an agent. One that covers most of the graph is a warning, and the tool could count it.
- **The two views together.** The blanket answers "what is involved?". The walk answers "in what
  order, and under which conditions?". A developer would usually look at the blanket first, then
  walk a path inside it. Walking backward ("this part refused; how did we get here?") is likely
  the most used when something has gone wrong.
- **What could be shown now.** The loose blanket needs no change to Last or to any part of Theo.
  It is the one thing in this discussion that does not. The tight blanket and the walk need the
  new declaration; the reads need "sees". None of it is built.
- **Feedback** makes a path that can go round any number of times. Walking it, the developer
  simply arrives back at a part already visited, and the viewer says so.
- **The outside must say its part too.** What the AI agent may send back after an order is not in
  any part's code. It has to be declared for each outside thing.
- **Runs still have a use.** A recorded run (the runtime keeps a trace) is one path through the
  picture. Every recorded run must lie inside it, and a fork no test ever takes is a finding.
- **What it does not show:** which branch is taken for given data. That is in the part's code, one
  level down.

## What this asks of the ideas under discussion (Claude)

Not agreed; written to connect this page to the discussion it interrupted.

- The Theo run showed the tension between the two words. The diagram stayed clean ("at a glance")
  partly by leaving connections out of it, in the door ("accurately" suffered). Any idea for Last
  should say which of the two it improves and what it costs the other.
- "Back off a bit" may not mean giving up the tree. It may mean saying which kinds of connection
  the tree promises to show strictly (who can change what) and which it shows more loosely but
  still shows (who can see what). That is the question in idea 1 of MissingIdeas.md.
- "All software" is untested. Theo's server fits. Batch work (building the library) and a browser
  app have not been tried, and are the nearest tests of the limits.
