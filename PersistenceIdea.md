# One tree for computing and for keeping

A first write-up, 2026-12-15, of an idea reached in conversation while trying the Theo rewrite. It is a design, not a description of what is built: the last two sections say what exists today and what is still open. It is expected to change.

## The idea

A system in this project is a tree of components. The idea is to use **the same tree for what the system keeps as for what it computes**, and to hold the data to the same standard as the wiring: **loop-free in every view**.

A branch of the tree is then three things at once:

- a unit of logic (its parts and their steps),
- a unit of data (what those parts keep),
- a unit of contract (its entry points and their clauses).

There is no separate data model beside the diagram. Where a part sits says where its data is, and the part's contract is the only way to that data.

## A change of direction: own the facts, not the layout

Added 2026-12-15, after step 1 of the plan was built and judged. David agreed to change over to this. Where the rest of this note says storage follows the tree, read it in this light.

**What step 1 showed.** Keeping a part's data under the part's place in the tree couples storage to computing almost exactly. The part's inside began to be shaped by the store (two tables and a key chosen for writing), and the first change to a kept shape dropped data quietly. A data platform wants the opposite: storage that can be made efficient, and rearranged, without touching the code that computes.

**The more common answer** is data domains at the large branches only: free inside a domain, contracts between them. That decouples the domains, and leaves the original worry inside each one: two parts of a domain can talk through its tables with nothing in the diagram to show it.

**What the rule needs.** The back-channel rule never needed storage to be shaped like the tree. It needs only this: nothing one part writes can reach another part except by a path the diagram shows. That is a rule about who may reach a fact, and it leaves where the fact is kept free.

**The constraint, in three parts.**

1. **One writer for every fact.** Each fact that can change is declared as owned by one part. This is ownership at the fine grain, but it is said of the logical data and costs nothing in the store.
2. **Every read across owners is declared and drawn.** A part that needs another's fact asks by message, or is granted a view the owner publishes. Either way it is a dependency in the diagram. A request by message is a wire and is held to the wires' rule: loop-free in every view. A granted read is drawn and budgeted but left out of the loop rule (agreed 2026-12-17; see MissingIdeas.md, idea 1); this sentence first held both to the same rule.
3. **No part touches the store.** The tool generates the only access there is, from the declarations. A back channel then cannot be written, by accident or on purpose, even inside one domain.

**What becomes free.** The physical schema is designed for each domain on ordinary database principles: tables, indexes, splits and merges that follow no part's boundary. A declared **mapping** joins the two: these facts of this part are kept there, keyed so. Rearranging storage changes the mapping and moves data, and no part changes. Rearranging the parts changes who owns a fact, and the tables stay. Storage that matches the tree is the special case where the mapping says nothing, which is what is built today.

**The check** is a round trip: what the store gives back is what the parts hold. That is the test already run (a stop and a start before every message), made to go through the mapping.

**Permissions travel the graph; data need not.** The diagram has to show who may read what. It does not have to carry the bytes. Once a read is granted and drawn, the data can go straight from the store to the reader, with no chain of messages through the parts between. What keeps this honest:

- **Reads only.** Every change still goes to its owner as a message. One writer is what makes the rest safe.
- **A view, not the owner's tables.** What is granted is a shape the owner publishes and promises. The owner can then still rearrange what is underneath.
- **The writer publishes; parents grant.** Only the owner can say what shape it promises. Who may read it is wiring, and wiring belongs to parents: each parent on the way up decides whether a child's view shows at its border, and may pass it on, narrow it or withhold it. A parent cannot grant what the writer never published, nor reach the writer's tables. This is how ports and wires already work.
- **A granted read is a dependency.** It carries influence from the owner to the reader, so it is drawn, and each part has a budget of what it may read. It is left out of the loop rule (agreed 2026-12-17; see MissingIdeas.md, idea 1); this bullet first said it counts in the loop count like a wire. The reason: a reader sees a snapshot taken before any part ran, so nothing travels around such a loop within one message. A grant is declared at the lowest parent the two share, which is where a relationship between them already belongs.
- **The part stays pure.** A reader is handed the view as an argument to its step, read-only, the way a part is handed reference data today. It never opens anything.
- **One moment.** A reader sees the owner's data as it stood when the current outside message arrived. Several parts run in turn for one outside message, and the store is written only when the message has been handled to the end; so what the store holds during a message is exactly that moment, for every owner at once. The count of messages is the version. (Databases call this a snapshot read.)
- **The meaning is still the message version.** Asking the owner and being answered is the reference; the direct read is the same thing done faster, and a test requires the two to agree.

**The yardstick (David, 2026-12-15).** What all of this is for: a local change must not have a surprising effect far away, outside what the person or agent making it has in view. That is the load on understanding the project sets out to remove. Judge every persistence idea by it: when this is changed, what else can change, and can all of it be seen from one view?

**A join lives on the path between its owners** (found in step 3). The join the edge did was people with what they cost: `usage` keeps the questions, `costs` the money, and the two were already wired. A new part that asked both would have closed a triangle, a loop in the view. In a tree two parts have exactly one path between them, so a third part wired to both makes a loop whenever they are already connected. The join therefore belongs to one of the two, or to a part already between them. Here `usage` asks `costs` along the wire they share. This was first said of a granted read as well (a grant of both to a third part "would be the triangle again"). Since 2026-12-17 it holds for joins by message only: a third part may be granted reads of both, because reads are outside the loop rule. This narrows rule 5 below: the lowest shared parent is where the relationship is *declared*, but what carries it out sits on the path.

**One rule, several mechanisms.** The three-part rule is the same everywhere; it is what a reader of the diagram relies on. How data is kept varies with the kind of data, and no one way fits all of it:

- **Small state** (settings, sessions, counters): kept whole. Most parts need nothing more.
- **Collections that grow** (pieces, saved conversations, accounts): a row at a time.
- **Records that are only added to** (costs, a log, feedback): added to and never rewritten, with totals worked out from them.
- **Data too large to hold or search in memory:** the store answers a question and the part is handed only the answer. Not built, and the weak point: it changes what a part is.
- **Reference data:** built elsewhere, read-only.

A part says only the logical kind (a value, a keyed collection, a record that grows). The mapping names the mechanism and can change it later without touching the part.

**On mutability.** No data is shared and mutable: a part is given its state and returns a new one, and only its owner does that, one message at a time. The store, though, overwrites: it holds the latest state, not a history. The same ideas are well known in distributed databases: an ordered record of inputs fed to a deterministic machine (replicated state machines; Raft, Paxos), ordering first and then running each partition serially (Calvin, VoltDB), one writer for each partition (Kafka, actors), snapshot reads over versions that never change (multi-version stores, Datomic), and read models derived from the writer's data (materialised views).

**A more radical alternative, kept in mind: keep only the messages.** The system is already a fixed function of the messages delivered to it. The record of those messages could be the one true store, and everything else a copy that can be rebuilt in any shape. Back channels are then impossible by construction, and reshaping the tree is replaying the record. It costs replay time and a record that grows without end, and old messages replayed through new code give a different state. It may be the answer to "changing the tree means moving data". It also makes deleting someone's data for good awkward, and a start slower as history grows. So it is not the base; it may be worth having beside the store, for rebuilding and for audit.

**What stays hard either way.** A part that must look through more data than fits in memory needs to be handed only what it asks for, which is a change to what a part is. Tables (step 1) are kept as built: a keyed collection that knows what changed is a fair thing for a part to say. What should move out of the part is the choice of how it is laid out in the store.

## The rule underneath

**Every fact that can change has exactly one owner on the tree. Anyone else who wants it asks the owner.**

What this forbids is the outside world becoming a second path of communication: part A writes something somewhere, part B reads it, and the diagram shows no line between them. If B needs what A keeps, B sends A a message, and A answers from its own storage, wherever that is.

## Two ways to live with something that is not a tree

Real systems are not pure trees, in code or in data. There are two different ways to set a loop aside, and most of what follows is one or the other.

**The test that tells them apart: does anything travel round the loop?**

### Bundling: a real loop, kept private

Things inside do affect each other in a way that is not a tree. We draw one boundary round them and treat the bundle as a single node. A handful of functions sharing scope in one file is the case in code. A group of tables that join in a cycle, kept by one owner, is the case in storage.

- **Safe because** it is private: nothing outside can see or depend on the tangle.
- **Costs** the size of the bundle. Someone has to hold all of it in mind at once.
- **Scale:** small and local, at the leaves or just above them.
- **The tool needs** a size limit, as it already has for leaves.

### Pooling: an apparent loop that carries nothing

Many nodes touch one shared thing, and nothing travels between them through it. Logically each has its own private store and the tree is pure. Physically the stores are put in one place, for performance or convenience.

- **Safe because** the separation is kept by construction: no node can reach another's portion. Or because nobody writes at all.
- **Costs** nothing in understanding while that holds. All the risk is in whether it is enforced.
- **Scale:** large, across the whole tree or a big branch.
- **The tool needs** a proof of separation.

If something does travel round the loop, pooling is not allowed: the loop must be bundled, or designed away.

## Relations to the outside

**A store** shared by many parts, each reaching only its own keys, is pooling. Drawn as lines it would be a hub with a loop through every part, but the loops carry nothing: it is many private drawers in one cabinet. So a store is not drawn as lines. It is a **property of a branch**: "this branch is kept in store X". Several stores are marks on several branches.

**A source nobody writes**, such as reference data (in Theo, the library) or the clock, is pooling of the second kind. These are **badges on the parts** that read them, not lines.

**Something that acts**, such as a browser or an AI program that remembers a conversation, is neither. It sends and receives, so things do travel. These are **boxes at the rim of the tree with ordinary wires** to the part that owns the dealings with each one.

## Joins

A relational database lets any query join any tables. Under the rule, a join across two owners' data cannot be done behind their backs.

**Inside one owner** a join is private business. An owner may keep tables and indexes and join them as it likes. This is bundling.

**Across two owners** the meaning of a join is: a part asks each owner for what it needs, by message, and combines the replies. Any join can be done this way, in software. The rules hold exactly, every dependence is a drawn wire, and each owner's contract shows what others may ask of it. The cost is speed and some hand-written code.

**Letting the database do the work** is then pooling: the same operation, logically, carried out in one place for speed.

- Each owner **publishes views** in its contract: named table shapes it promises to others, saying nothing about how it stores things inside.
- A part that needs a join **states it as data**, over views of owners it has a wire to.
- The meaning of that statement is fixed as the software version: ask each owner, then combine.
- **The tool picks the mechanism.** If the views live in one database it generates a SQL join; otherwise it generates the messages and the combining code. The part cannot tell which.
- The software version is the reference. A test runs both on the same data and requires the same rows.

Only reading crosses a boundary this way. Every change still goes to its owner as a message, and an owner stays free to restructure its insides as long as its views hold.

## Keeping the schema a tree

The wiring rule of this project is that in every view the parts and wires form a tree, and the viewer counts the loops that remain. The schema is held to the same rule. A pure tree schema is always reachable without copying data; what varies is the price. In the order to try them:

1. **Containment follows the tree.** Each thing lives inside exactly one owner: the one it cannot exist without, or the one it is most often read with.
2. **A key that nearly everything shares is a scope, not a link.** In Theo almost everything relates to the reader. Each part keeps its own data per reader, and the reader's identity is passed down in every message. "Everything about this reader" is then asking each part for that reader's slice. Nothing is matched, so there is no link.
3. **A reference to data nobody writes is a badge, not a link.** A conversation that cites a passage in the library does not relate two owners.
4. **A relationship that follows from others is not stored.** This is ordinary normalisation.
5. **A relationship between two owners belongs to their lowest shared parent.** A parent here is already "the wiring between its children" and already sees their contracts; knowing that a key of one child relates to a key of another is the same kind of knowledge. The tree gives exactly one such parent for any two parts, so where a relationship lives is never a design argument. Parents stay wiring, with no code: the parent **declares** the relationship ("each conversation belongs to one reader") and the tool generates the link and the join.
6. **A loop that is still there is bundled.** Draw a boundary round the things in the loop and make them one owner. From outside it is a single node and the schema is a tree again; inside, the tables join freely in that owner's store.

Step 6 is the same move database theory makes: a schema with a "join tree" is called acyclic, and a cyclic one becomes acyclic by merging the tables of each cycle into one node. So the measure of how well a system's data fits a tree is **the size of the largest bundle it needed**, together with how many relationships each parent carries and how high they sit. A parent with many, or one large bundle, says the branches are cut in the wrong place, or that the data really is that tangled.

## Domains

This is close to a data mesh: inside a domain, tables may be joined freely; between domains, only contracts. A domain can then change its insides without affecting the others. In the terms above, a domain with its own database is a bundle, and it is what a loop turns into when the schema is kept a tree.

Here the rules are the same at every level, so **every parent is a domain at its own scale**. Naming some branches "domains" helps a reader find their way, and the viewer could fold those shut by default. There need be no technical difference between a domain and any other branch.

Stated once, for any node:

- It owns its own data, reachable only by its contract.
- It carries the scope it was given down to its children.
- If it is a parent, it owns the relationships between its children, and nothing else.
- A store may be attached at any level, and covers the branch below it.

## The edge

"The edge" is the code between the tree and the world. It does two things that are today mixed together:

- **Deciding:** which web address means which message, what a reply must contain, when a stream waits and ends. This touches nothing. It is given something and returns something, like any part.
- **Touching:** reading bytes from a socket, starting a program, reading a file or the clock.

The deciding can be parts on the tree, with contracts and tests. What is left outside is then small, knows nothing about the particular system, and could be written once for every system.

The first fault found when Theo was tried in a browser is the example. Every part was correct. One web address answered with an empty reply where the page needed two values, and no contract anywhere said what that reply had to contain.

## What is built today

- **Storage is the simplest case of pooling.** Each part says how its state becomes bytes; the runtime saves it under the part's place in the tree. A part never calls the store or names a key, so it cannot reach another part's data.
- **A part's data can be kept piece by piece** (step 1 of the plan, 2026-12-15). A state may hold tables: maps that remember which rows changed. After a message the store writes only those rows, under the part's place in the tree, the table's name and the row's key. The part is still pure and still names no key. Tried on `conversations/answering/delivery`. The rules are in `RULES.md`, "A state too large to keep whole: tables".
- **Reference data is read directly** by the parts that need it, without a wire, on the principle that it is fixed.
- **Leaves are bundles** with a size budget.
- **A part's data is kept under a name, not a place** (step 2, 2026-12-15). The name is the part's path unless its manifest says another, so a part that is renamed or moved finds what it held.
- **Layout is declared apart from the parts** (step 2). `pow.toml` says how a part's table is laid out in the store: a row at a time in the common table, a row at a time in a table of its own, or as one piece. The store records which layout its file is in and moves the data when the declaration changes. No part changes.
- **Not built:** published views, declared relationships, joins compiled to SQL, bundles of tables, a loop count for the schema, store marks and reference-data badges in the viewer, and the edge's deciding as parts.
- **A join across two owners, by messages** (step 3, 2026-12-15): the owner's table of people. `usage` asks `costs` and combines; the edge no longer merges anything. The direct, granted read is not built.
- **Known break of the rule at the edge:** the AI program's own memory of a chat has no owner on the tree.

## Open questions

- **Changing the tree means moving data.** If a part is split, merged, renamed or moved, what it kept must follow. Code and database can no longer be rearranged separately. This decides whether the tree can keep being reshaped once real data is in it, and there is no answer yet beyond "the store must report state it could not place".
- **Large data.** Saving a part's whole state after every message does not scale. A part with a lot of data needs a store it can query and change piece by piece. Changing piece by piece is built (tables). Querying is not: a part's tables are all in memory and all loaded at a start, so what a part may hold is still bounded by memory, and a part that looks through its rows still looks through all of them. A table the store could answer from without loading it would need `step` to say what it wants and be given it, which is a change to what a part is.
- **How big may a bundle be?** Leaves have a size budget in lines. What is the budget for a bundle of tables?
- **Things that act.** The picture covers things that hold data. An AI program with its own memory needs a part that owns the dealings with it, and a way to say whose copy of the conversation is the true one.
- **Parents that own relationships.** Does a declared relationship keep a parent "wiring only", or is it the start of state and logic in parents?
- **The query form.** How small can it stay: select, match and sort over views, and no more?
- **Rules that span owners.** A database's foreign keys are gone between owners. "Every conversation belongs to an existing reader" has to be upheld by messages and stated in a contract. Is that enough?
- **A consistent picture.** A join by messages is consistent only if nothing else runs between asking the first owner and the second. This is believed to hold, since one outside message is handled to the end before the next; it should be confirmed and then stated as a rule.
