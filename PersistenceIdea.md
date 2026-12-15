# One tree for computing and for keeping

A first write-up, 2026-12-15, of an idea reached in conversation while trying the Theo rewrite. It is a design, not a description of what is built: the last two sections say what exists today and what is still open. It is expected to change.

## The idea

A system in this project is a tree of components. The idea is to use **the same tree for what the system keeps as for what it computes**, and to hold the data to the same standard as the wiring: **loop-free in every view**.

A branch of the tree is then three things at once:

- a unit of logic (its parts and their steps),
- a unit of data (what those parts keep),
- a unit of contract (its entry points and their clauses).

There is no separate data model beside the diagram. Where a part sits says where its data is, and the part's contract is the only way to that data.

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
- **Not built:** published views, declared relationships, joins compiled to SQL, bundles of tables, a loop count for the schema, store marks and reference-data badges in the viewer, and the edge's deciding as parts.
- **Known breaks of the rule at the edge:** the AI program's own memory of a chat has no owner on the tree; and one merge of two owners' data is done by the edge, not by a part.

## Open questions

- **Changing the tree means moving data.** If a part is split, merged, renamed or moved, what it kept must follow. Code and database can no longer be rearranged separately. This decides whether the tree can keep being reshaped once real data is in it, and there is no answer yet beyond "the store must report state it could not place".
- **Large data.** Saving a part's whole state after every message does not scale. A part with a lot of data needs a store it can query and change piece by piece. Changing piece by piece is built (tables). Querying is not: a part's tables are all in memory and all loaded at a start, so what a part may hold is still bounded by memory, and a part that looks through its rows still looks through all of them. A table the store could answer from without loading it would need `step` to say what it wants and be given it, which is a change to what a part is.
- **How big may a bundle be?** Leaves have a size budget in lines. What is the budget for a bundle of tables?
- **Things that act.** The picture covers things that hold data. An AI program with its own memory needs a part that owns the dealings with it, and a way to say whose copy of the conversation is the true one.
- **Parents that own relationships.** Does a declared relationship keep a parent "wiring only", or is it the start of state and logic in parents?
- **The query form.** How small can it stay: select, match and sort over views, and no more?
- **Rules that span owners.** A database's foreign keys are gone between owners. "Every conversation belongs to an existing reader" has to be upheld by messages and stated in a contract. Is that enough?
- **A consistent picture.** A join by messages is consistent only if nothing else runs between asking the first owner and the second. This is believed to hold, since one outside message is handled to the end before the next; it should be confirmed and then stated as a rule.
