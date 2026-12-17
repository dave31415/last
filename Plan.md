# Plan: change Last, rework Theo's server, then finish Theo

Written 2026-12-17 by Claude at David's request, after the discussion recorded in
[Goal.md](Goal.md), [MissingIdeas.md](MissingIdeas.md) and [Learnings.md](Learnings.md). Nothing in
it is built, and writing it started nothing.

The plan is in stages, and each stage is only as firm as the decisions under it. Where a piece
waits on a decision that has not been made, the plan says so and does not guess. The point is to
finish Theo without sweeping problems under the rug.

## What is decided and what is not

- **Agreed (David, 2026-12-17):** a read ("sees") is drawn on the graph and counted against a
  budget for each part, and is left out of the loop rule.
- **David's, stated in Goal.md:** the developer can follow what happens in order; the paths are
  known at compile time; they are walked one at a time from any place; all at once they show the
  blanket of things an event affects.
- **Proposed by Claude, not agreed:** how each part declares what it may send for what it receives;
  the closed vocabulary of five kinds; how directed loops are treated; the budget of reads; the
  outside declaring its side.
- **David is thinking it over:** the door as a declared table (idea 2).
- **Not yet discussed:** a system that changes over time (idea 3), work that spans several
  messages (idea 4), who owns the shared types (idea 5), several parts reporting to one ledger,
  the library's computation, batch work, and the web pages.

## Stage 0: the baseline, before anything changes

Record today's numbers for Theo so that each later stage can be compared with them.

- From `Learnings.md`: 31 leaves, 9 parents, 141 wires; 4 loops when flattened, sorted into two
  from reads, one fan-out of reports and one real feedback loop; 9 ports or bundles on the root's
  border against a budget of 8.
- The door: 11 files, about 2,250 lines. Still to count: for each of the 91 addresses, how many
  messages the door sends and whether it joins, orders or decides. The first check read one file
  in full and sampled the rest.
- The loose blanket of each way in: how many parts an event can reach, from the wires alone.
- The addresses: 82 done, 5 rough, 4 missing (`systems/theo/ADDRESSES.md`).

Waits on nothing. It is counting, and changes no code.

## Stage 1: change Last

Fable for this work, by David's choice.

**1a. The loose blanket in the viewer.** Pick a way in or a part; everything it can reach, or
everything that can reach it, lights up. Needs no change to Last's rules or to any part.
Waits on: David's word to build.

**1b. "Sees".** In order:

1. Split the ports that mix asking and changing (`usage.requests` is the example), so that the
   tool can tell a read from a change.
2. A part declares what it publishes; a parent grants it to a reader; the reader is handed it
   read-only, as it stood when the outside message arrived.
3. The tool draws reads as a second layer, counts them against a budget, and leaves them out of
   the loop rule.
4. The test from `PersistenceIdea.md`: a granted read and the same question asked by message must
   give the same answer.

Waits on: the size of the budget, and what the tool does about a loop with a direction (report it
and ask for a reason, or refuse it across branches). Both are proposals.

**1c. Each part declares what it may send for each thing it receives.** The generated types allow
only what is declared, so the compiler refuses the rest. From this the tool works out the paths,
the forks with their clauses, and the tight blanket.
Waits on: David's agreement to the mechanism.

**1d. The walk in the viewer.** Step forward or backward from any place; choose at each fork.
Needs 1c.

Done means: Last's own examples and Theo still pass `check`; the viewer's new views have been
looked at in a browser before David is told they are ready.

## Stage 2: rework the Theo server that exists

Opus for this work, by David's choice. The purpose is to test stage 1 on something already known,
and to bring into the diagram what the door does today.

1. `readers/overview` reads by "sees" what it now asks for by message. Expected: the two loops
   that come from reads leave the tree.
2. The joins the door makes move into parts: the owner's limits (six parts), `/api/me`, the
   export's byline.
3. Measure again and set beside stage 0: loops, wires, the root's border, the door's lines, the
   blankets.

The check that nothing broke: every address marked done in `ADDRESSES.md` stays done, by the same
comparison with the original's own code.

Not fixed by this stage, and to be said plainly in its report:

- **Sequences the door orders** (signing in; the first owner's account; asking a question). They
  need a part that owns the order, or idea 4.
- **The door's writes** (the list of sign-ins, the developer's `feedback.md`). "Sees" does not
  reach them.
- **Deciding in the door** ("only the owner", refusals the door words itself). Waits on idea 2.
- **Several parts reporting to `costs`.** A loop in shape made of changes.

**What happens to stored data.** Reworking parts changes what they keep, which is where data was
dropped three times. Theo has no live data, so this stage may throw stored state away, and should
say so when it does. That is a debt against idea 3, not an answer to it.

## Stage 3: finish Theo

Each remaining piece, with the decision it waits on. No piece should start while its decision is
open; if one is started anyway, its report must name what it left outside the diagram.

| Piece | Waits on |
|---|---|
| The library's lookups, now in an adapter (the lookup tool alone is about 2,300 lines) | How heavy computation and data too large for memory fit a part. Not discussed. |
| Building the library (fetching, parsing, indexing, publishing) | Whether batch work fits Last. Never tried. The largest piece left. |
| Cross-references and the harmony of the Gospels | The tables the building step makes. |
| The owner's terminal commands and the book queue | The edge (idea 2): they are a second way in. |
| The `/llm` proxy | The outside declaring its side. |
| The web pages (14,700 lines, served unchanged today) | Whether a browser app fits Last. Open; may stay outside by decision. |
| Deployment | Nothing in Last. Ordinary work. |

Then the comparison with the original, with the adapters counted, which David wants done with the
most care.

## Decisions, in the order they are needed

1. The mechanism of 1c (what a part may send for what it receives).
2. For 1b: the budget of reads, and the treatment of directed loops.
3. The door (idea 2), before the door's deciding and the terminal commands.
4. Work that spans several messages (idea 4), before the door's sequences.
5. Computation and large data in a part, before the library.
6. Whether batch work fits, before building the library. Trying it small may be the way to decide.
7. A system that changes over time (idea 3), before Theo holds data anyone wants to keep.
8. Who owns the shared types (idea 5), and the ledger pattern: no stage waits on them, and each
   stage should report what they cost it.

## What this plan does not claim

- That Last can hold all of Theo. Stages 1 and 2 test the ideas on a web server, the shape Last
  already fits. The evidence for "all software" comes only in stage 3.
- That the rework will remove the door's bulk. Most of the door's lines put replies into the shape
  the original's pages expect, and that work remains somewhere.
- Any estimate of time or cost. The first run cost about $280 and 42 hours of calendar time for a
  build that followed patterns already set; stage 1 sets new patterns.
