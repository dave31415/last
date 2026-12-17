# Ideas the concept of Last may be missing

Written 2026-12-16. These follow from what building Theo showed
([Learnings.md](Learnings.md)). They are proposals, in the order Claude would rank them. Idea 1 was
agreed in principle on 2026-12-17 (see below); the others are not agreed, and none is built. The first two would change the concept most. David's question was: "Are we missing
any key ideas in the concept of Last?"

## 1. Asking is different from changing

Last has one kind of wire, so a part that only wants to read a fact must be wired like a part that
changes it. Most of Theo's loops and relays came from reads: the settings page, the export's
byline, the roster of people and their costs.

Changes need the tree: it is what makes "who can alter this" answerable. A read of a snapshot
cannot cause anything, so reads could follow a second, looser drawing: who may see what.

David said this early in the persistence discussion: "the data doesn't have to flow through the
graph but the permissions do". [PersistenceIdea.md](PersistenceIdea.md) holds it as the granted
read (a published view, a grant drawn in the viewer, a snapshot as of when the current outside
message arrived; the writer publishes, parents grant). The run suggests it is a core idea of Last,
not a detail of persistence.

Evidence: findings 1 and 3 in Learnings.md.

**Agreed (David, 2026-12-17).** A granted read ("sees") is drawn on the graph and counted against
a budget for each part, and is left out of the loop rule. The tree of changes ("tells") keeps the
rule: loop-free in every view. This reverses one sentence of PersistenceIdea.md, corrected there.
The count behind it is in Learnings.md, "The four loops, sorted": Theo would go from 4 loops to 2,
and has one real feedback loop through three or more parts, contained in one parent.

Discussed with it, proposed by Claude and not yet agreed:

- The tool finds every loop with a direction across "sees" and "tells" together (real feedback),
  marks it on the picture, and asks for a one-line reason, as a contract clause is asked for.
- Such a loop should fit inside one view (one parent's children). One that crosses branches is
  refused unless it is on a short list with its reason.
- The size of the budget of reads for a part.

Known before building: ports mix asking and changing today (`usage.requests`), so they must be
split before the tool can tell a read from a change. Two of the door's four cases in finding 1
(the sign-in log, `feedback.md`) are writes, which this idea does not fix. Several parts reporting
to one ledger (`costs`) makes loops in shape that are changes, not reads.

## 2. The edge of the system is part of the system

Last models the inside and calls everything else an adapter, with no rules. In Theo the adapters
hold more code than the parts, and every decision found outside the diagram lived there.

The missing idea is a contract for the edge: what a translator may and may not do. For example, it
may not keep state, may not branch on the meaning of a reply, may not join answers from several
parts. Some of this could be checked by the tool (the door may not match on the text of a reply).

Once reads have a drawn home (idea 1), most of what the door does today has somewhere legitimate
to go.

Evidence: findings 1, 2, 4 and 8.

**Not decided: the door as a declared table (proposed by Claude, 2026-12-17).** David: "I can accept that provisionally", by which he means he has to think it over more. Nothing below is agreed. One line for each
way in: the address and method, who may use it, which root port and message it becomes, and how
each reply becomes a web answer. The tool writes the door's code from the table and the viewer
shows it on the root's border. A line can only translate; it has no way to join, keep or decide.
Not built.

A first check against Theo's door (`adapters/host/src/door*.rs`, 11 files, about 2,250 lines;
`door.rs` read in full, the others sampled, so this is not a count of all 91 addresses). What the
door does today, and whether a table line could say it:

- **One address, one message, one reply.** Fits. In `door.rs` about 9 of 23 addresses are this
  and nothing more (the saved conversations, the settings a reader keeps, stopping an answer).
- **Before every message: the time, random bytes, and who the reader is** (a message to
  `sessions` with the cookie's token). Fits, as work of the generic runtime and the "who may use
  it" column.
- **Putting the reply into the JSON the original's pages expect** (renamed fields, money and times
  as text, a conversation as markdown). Most of the door's lines. Fits only if a line may name a
  declared shape, or if parts answer in the pages' shape. Much of this exists because the rewrite
  serves the original's pages unchanged.
- **Several messages for one address.** Does not fit; needs a part. Seen: the first owner's
  account (ask, create, sign in), signing in, `/api/me` (session, allowance, what waits for the
  owner, settings), the owner's limits (six parts), the export's byline, asking a question (the
  pieces so far, then the question, then the stream). The joins among these are what "sees"
  (idea 1) is for; the sequences need a part that owns the order.
- **Deciding.** Does not fit. Seen: "only the owner" decided in the door because some messages
  carry no reader; refusals the door words itself; a default allowance when a part does not
  answer.
- **Other kinds of answer.** Each would be a named kind of line: a stream of pieces, a download, a
  cookie set or cleared, a file of the pages, a public page built as HTML (`door_public.rs`, 390
  lines).
- **Files and state the host keeps.** Outside the table altogether: the developer's `feedback.md`,
  the table of countries, the AI program's `sessions.json`, the tables of lookups waiting. These
  belong to the "outside" kind in Goal.md, not to the door.

## 3. A system changes over time

Last describes a system at one instant. It has no idea of a version: of a message type, of a
contract, of what a part keeps. So changing a part's stored fields silently dropped data, three
times.

"What happens to what already exists when this changes" should be something every part must
answer, as a contract clause is today. The layout work already moves data when the layout changes;
this is the same question for the shape of the data itself.

Evidence: finding 5.

## 4. Work that spans several messages

A leaf handles one message and returns. Real work often does not fit: ask another part, wait, then
answer. Each part hand-builds this with its own table of things waiting, and each streaming
feature rebuilt it again.

The missing idea is a named piece of work in flight, with a start, an end and an owner. It would
give a place to say what happens when it never finishes, and it may be where slow work off the
main thread belongs.

Evidence: findings 6 and 7; the `waiting` tables in `readers/usage` and `joining`; the writing and
following logic repeated in `chapter_summaries` and `verse_explanations`.

## 5. Words belong to someone

All types live in one `shared` crate that every part sees and every agent edited. It is the one
truly global thing in a design built against global things.

The idea: a type belongs to the border it crosses and is visible only along that wire, so the
vocabulary follows the tree as the code does.

Evidence: finding 2; nearly every agent's report lists changes to `shared`.

## A measure, not a model: the reach of a change

The budgets count what is in one view. David's yardstick is about a change: how much must be held
in mind to make it safely, and how far its effects can reach. That can be measured directly: for a
change, which parts, shared types, adapter files and tests it touched outside the part it was
about. Every agent already reported this in words. Counted, it would test the claim Last makes,
and it would count the door and the shared types, which the per-view measures miss.

## Where to start

Claude's recommendation: idea 1, then idea 2. The first explains the most of what went wrong, was
already half agreed, and would remove the pressure behind several of the others. A smaller first
step, if a whole new kind of wire is too much at once: bring the door under rules the tool checks.
