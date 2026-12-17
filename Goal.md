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
