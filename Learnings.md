# What building Theo taught us about Last

Written 2026-12-16, after the run that took the Theo rewrite from a partial server to most of the
original's server. It records what the run showed, with the evidence, so that the findings outlive
the conversation they came from. The ideas this points to are in [MissingIdeas.md](MissingIdeas.md).
The state of the work is in [STATUS.md](STATUS.md); the list of the original's addresses is in
[systems/theo/ADDRESSES.md](systems/theo/ADDRESSES.md).

The yardstick is David's: avoid "making a local change that has a surprising effect far away from
you, outside your context window. That's the cognitive load problem we are trying to solve."

## The short version

Last's rules held inside the diagram. The problems moved to the places the diagram does not draw:
the door, the shared types, and stored state.

## The run in numbers

- Fifteen agents, up to three at once, each in its own worktree, over about 42 hours of calendar
  time: about 8 hours of the main conversation and 12 hours of agents.
- About $280 at API list prices (about $224 on Fable 5.2, $54 on Opus 5.5), about 410 million
  tokens, nearly all of them cache reads. The build-out followed patterns already set, and Opus
  did that work well: David's conclusion is Fable for changing Last, Opus for building with it.
- Theo went from 27 leaves and 116 wires to 31 leaves, 9 parents and 141 wires. Growth went into
  wires and shared types more than into parts.
- Of the original's 91 web addresses, 82 are done by a strict rule (a comparison with the
  original's own code on the same data, or a test at the door), 5 are rough, 4 are missing.

## How much of Theo is rebuilt

David's aim is the entire Theo. Measured by lines of the original whose behaviour is rebuilt (an
estimate; the split of the library's index code between building and reading is a rough judgement):

| Area of the original | Lines | Rebuilt in Last |
|---|---|---|
| Web server and app logic (`src/theo`) | 8,800 | about 8,000 |
| Library: looking things up (`src/st`) | about 6,400 | about 5,400 |
| Library: building it (`src/st`) | about 5,300 | none |
| Web pages (`web/src`) | 14,700 | none |
| Deployment scripts | 900 | none |
| Total, without tests | 36,200 | about 13,400 (37%) |

Of the Python alone it is about 65%. Remaining: building the library (fetching books, turning each
source format into passages, building the index and the vectors, publishing a release);
cross-references and the harmony of the Gospels, which need tables the building step makes; the
owner's terminal commands and the book queue; the `/llm` proxy; the web pages, which the rewrite
serves unchanged from the original; deployment. The library pipeline is batch work, a shape Last
has not been tried on. Whether a browser app fits Last's model is an open question.

## What worked

1. **Parallel work on one system.** Fifteen agents changed the same system and the merges
   conflicted almost only in generated files, which the tool rewrites. Where two agents' changes
   met in meaning (a reply type reshaped in one branch, used in another), the compiler said so.
2. **A bounded context was enough.** Each agent worked from a brief, the contracts and the check,
   without the whole system in its head. That is the cognitive-load claim, and it held.
3. **Contract tests caught what types could not.** A new test that checks every line of the status
   table against the sentences parts really say caught a stale entry at merge time.
4. **"Own the facts" was confirmed by a fault.** The owner's "Answers at once" setting was kept by
   one part while another enforced its own default; nothing noticed. The fix moved the value to the
   part that enforces it, and needed no new wire.
5. **The original's own code as an oracle.** Running the original from a scratch copy on the same
   data and comparing answer by answer (thousands of addresses and commands) found real faults,
   including a rule on public pages that was too loose. This is a practice, not part of Last, but
   it is what made "done" mean something.
6. **Reports a non-programmer can read.** Because the system is described in parts, ports and
   plain clauses, each agent could say what it did in those terms.

## What did not hold

### 1. The diagram stays clean partly by pushing mess into the door

When a rule made something awkward, the work went to the adapter, where no rule applies:

- The owner's list of sign-ins is written by the door: the part that knows the reason cannot reach
  the log without a loop.
- The owner's settings page is assembled by the door from six parts.
- The export's byline needs the site's address, kept by another part; the door relays it, because
  a drawn wire would add a loop.
- The developer's `feedback.md` is written by the host, outside the diagram; the diagram's way
  would be a root port, which would break the store's test.

So "every view is a loop-free tree" is true and understates the coupling. Flattened, the system
went from 2 loops to 4 while every view stayed loop-free.

### 2. Every far-away effect sat on an undrawn seam

None came from inside a part.

- The store's test names every root out port, so adding a port anywhere breaks it.
- A table in the door gave a status number to any refusal whose sentence began like one of its
  lines; rewording a refusal in a part would change an answer far away. (Narrowed since: only a
  part's refusal is looked up, and a test ties the table to the parts' sentences.)
- Times were given without a zone; every page that shows "how long ago" was off by the browser's
  distance from UTC.
- A setting stored in one part and enforced in another (above).
- A shared build folder gave one agent another's compiled code. (A fault of the run, not of Last.)

Three seams have no net today: the door, the `shared` types that every part sees and every agent
edited, and stored state.

### 3. A join of many owners has no home

"A join lives on the path between its owners" worked for two owners (people and costs). The
settings page has six. The door does the joining.

### 4. Sentences were used as an interface

Parts refused with plain text and the door decided things by reading it: which status number,
whether a failed try was a guess. A typed refusal (the sentence for the person, the reason for the
owner, whether it counts as a guess) removed a whole class of these.

### 5. Changing what a part keeps is unsolved

Three merges dropped or orphaned stored data when a part's fields changed: kept summaries and
introductions; the owner's "Answers at once" value; an untested new field in the log. A far-away
effect in time.

### 6. The budgets strain at the top

The root border has 9 ports or bundles against a budget of 8, and the `chat` bundle holds 10.
Streaming a study aid cost four wires and two extra ports for what is one line of flow. One part
(`directing`) relays every lookup of the AI agent. Relays are the recurring price of the tree.

### 7. One thread, one message at a time, has a cost

A slow lookup (7 seconds once; a search by meaning is about 0.3 seconds) holds everything else.
The original ran such work in a pool of threads.

### 8. The adapters hold more code than the parts

"The library finds, the parts decide" keeps the parts small and puts the bulk of the code in the
library adapter (the lookup tool alone is about 2,300 lines; matching the original's search
needed its exact arithmetic). A fair comparison with the original must count adapters.

## The four loops, sorted (2026-12-17)

Counted to test an idea from the discussion of [Goal.md](Goal.md): that a read ("sees") can be
left out of the loop rule, and that loops with a direction (real feedback) are rare. Method: the
tool's own resolved wires (`load`, `check_wires`, `resolve` in `tool/pow.py`), flattened to the 31
leaves, ignoring direction for the count. Reads were told from changes by the ports' own
descriptions, not by reading each part's code. Only what the diagram draws is counted; the door's
joins are not, and would add loops if drawn.

The flattened system has 30 connected pairs among 31 leaves and 4 loops. All four are in one ring
of nine parts across `conversations` and `readers`: `answering/chats`, `answering/directing`,
`answering/questions`, `saved/record`, `public_links/pages`, `short_versions`, `readers/usage`,
`readers/costs`, `readers/overview`.

- **Two loops come only from reads.** `readers/overview` (the owner's pages) asks `chats`,
  `public_links/pages` and `usage` for facts and changes nothing in them; nothing flows back out
  of it. If reads were a separate layer, both would leave the tree. These are the two loops the
  owner's pages added.
- **One is a fan-out of reports.** `short_versions` tells `saved/record` to keep a short version
  and tells `costs` what it cost. Nothing comes back round, so it has no direction; but it is made
  of changes, not reads, so "sees" does not explain it. The pattern is several parts reporting to
  one ledger (`bible_reader/writing` reports to `costs` too).
- **One is a real directed loop.** Continuing a saved conversation: `record` asks `chats` to open
  it, `chats` orders `directing`, `directing` sends the finished answer to `record`. It is
  inherent (it is the life of a conversation) and fits inside the one parent `conversations`.

Feedback also sits inside single two-way wires, where Last does not count it: `questions` and
`usage` (the question limit, which crosses the root), `chats` and `directing`, `questions` and
`chats`, `usage` and `costs`.

What it shows:

- Directed loops through three or more parts are rare here: one, contained and easy to explain.
- Treating reads apart would take Theo from 4 loops to 2.
- Ports mix asking and changing. `usage.requests` counts a question, sets limits and lists people
  through one port. The tool cannot tell a read from a change until such ports are split.

**A second count that differs (2026-12-17).** The tool now counts loops with a direction itself,
and for Theo it prints 9 through three or more parts, made of messages alone, where the sorting
above found one. The two counts are of different things. The tool takes an arrow wherever one
part can send another a message, a reply included, and does not know whether a reply to one part
has anything to do with a request from another; so its 9 is an upper limit. The sorting above
judged, from the ports' descriptions, what each part does with what it receives; so its one is a
judgement, not a measurement. The true number lies between, and cannot be had until each part
declares what it may send for what it receives.

## The door, counted (2026-12-17)

The baseline for stage 0 of [Plan.md](Plan.md). An agent read every door file in full, at commit
`32cd470`, and classified each address by what the code does. Nothing was built or run. The whole
table is in [systems/theo/DOOR_BASELINE.md](systems/theo/DOOR_BASELINE.md). It replaces the sample
under idea 2 in MissingIdeas.md, which said about 9 of 23 addresses in `door.rs` only translate;
by this count it is 7.

- The door answers 93 addresses: 90 of the original's 91 (not the `/llm` proxy) and three of its
  own (`health`, and `setup` twice).
- **37 of 93 (40%) only translate:** one message, one reply, put into JSON.
- Of the rest (an address can be in several): the door decides something itself on 43; gives an
  answer that is not plain JSON on 18; computes on 17; orders a sequence that changes something
  on 16; joins several answers on 14; keeps or touches the host's own state or files on 11; sends
  no message on 7.
- One request to each address sends 135 to 160 messages, beside one more for each of the 73
  signed-in addresses to find who the reader is. The most: saving the owner's settings (7 to 21),
  signing up (7 to 8), signing in (6 to 8). The six streaming addresses ask Theo for what is new
  at least every 120 ms while an answer is written: hundreds of messages for one answer.
- The 11 files hold 2,250 lines, about 1,680 of code: about a third routing and sending, under a
  third putting replies into JSON, two fifths everything else (good to about 15%).
- Status numbers are chosen from the words of a part's refusal in seven places beside
  `status.rs`. Finding 4 above said this class was removed; it was narrowed in one place.
- The headers of `door_owner.rs`, `door_books.rs` and `door_names.rs` say nothing is decided or
  refused there. The code does both.
- An unknown `/api/` address with no cookie gets 401, not the 404 or 405 `ADDRESSES.md` gives.

## The loose blanket of each way in (2026-12-17)

Also for stage 0. The loose blanket of a way in is every part a message arriving there can reach,
taking a part as able to send anything after receiving anything; so it can be too wide and never
too narrow. The outside is not followed round. Worked out by the viewer's own code and, apart
from it, from the tool's resolved wires; the two agree for all 31 ways in and all 31 parts.

Out of 31 parts:

- **21:** the requests for accounts, sign-ins, joining and the site's settings; the four study
  aids of the Bible reader; and what comes back from the hasher and the small model's writer.
- **17:** short versions, and what comes back from the summarizer.
- **16:** chats, asking, saved conversations, their search and export, public links, feedback,
  usage, the log, costs, the owner's overview, and what the AI agent reports.
- **1:** missed pieces, a reader's settings, and the four parts of browsing.

What it shows:

- One knot of 16 parts: `usage`, `log`, `costs` and `overview` in `readers`, and 12 of the 13
  parts of `conversations` (all but `short_versions`). Loosely, each can reach every other, and
  each can be affected by 25 of the 31 parts. Asking a question lights half the system.
- No way in reaches nearly everything; the widest is 21 of 31.
- Six ways in reach one part only.
- How much of the knot is real and how much comes from the looseness is not known. The tight
  blanket (each part declaring what it may send for what it receives) would tell.

## Smaller things worth keeping

- Jev answers the same question slightly differently each time, so "identical output" cannot be
  the test for anything that asks it; replaying recorded answers can.
- A test that starts the real program inherits the machine's keys. The host's tests now start Theo
  with no Jev key, so no test can spend money.
- `git add -A` in a folder that holds private files will, sooner or later, commit one. Name what
  you add; a pre-push guard is the backstop.
