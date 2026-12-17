# Diagram-first programming: status and handoff

Written 2026-12-13, at the end of the first working session; updated 2026-12-14. Read this first in a new session, then `RULES.md`, then the code.

**Where stage 1 stands (2026-12-17, late).** All three agents reported and their work is on `main`. (1) The door is counted: `systems/theo/DOOR_BASELINE.md`, summary in `Learnings.md`. (2) The loose blanket is in the viewer, pushed, and David has seen it: from most starting places in Theo nearly every line lights, so it is close to useless until parts declare what they may send for what they receive; the buttons on whole branches should come off. (3) "Sees" is merged, NOT pushed: ports `publishes` and `sees`, grants as wires, the view handed as it stood when the outside message arrived, `max_sees` 4, a ban on cells in parts, proved on `examples/orders` and `examples/numbering`; selftest 63 of 63; Theo unchanged and passing. Nobody has seen the reads drawn in a browser. `tree.html` does not show reads. **The disk filled once** (48 GB; one build of Theo with its adapters is about 15 GB): run at most one agent that builds Theo at a time, check `df` first, and run `selftest.py` with `CARGO_TARGET_DIR` unset (a shared folder fails 5 of its checks). `systems/theo/adapters/target/debug` was deleted with David's leave and will be rebuilt by the next adapter test. To do: cut the build's size (debug information off, fewer test programs) and measure. **Waiting on David:** how a part declares what it may send for what it receives (he said he does not understand the proposal yet); the door as a table; applying the decided names.

**Stage 0 and stage 1 begun (2026-12-17, David: "Let's begin this next phase").** Three agents were sent out, each to report before anything is merged: (1) a read-only count of what the door does for each of the 91 addresses (Opus; result in the scratch folder, to be recorded in `Learnings.md`); (2) the loose blanket in the viewer (Opus, own worktree); (3) "sees" in the tool, the generated runtime, `RULES.md` and the viewer, proved on an example and not on Theo (Fable, own worktree). The design given for "sees": a view is a value of a shared type made by a pure function of the publisher's state; ports with `dir = "publishes"` and `"sees"`; parents grant with wires; the reader is handed the view as it stood when the outside message arrived; a budget `max_sees` (provisionally 4); directed loops through a read are reported, not refused. Not started, waiting on David: how a part declares what it may send for what it receives (1c); applying the decided names to Theo before stage 2. If the server stopped: look for the agents' branches with `git worktree list` and `git branch`; nothing of theirs is on `main` until merged.

**A staged plan (2026-12-17).** `Plan.md`: change Last ("sees"; each part declaring what it may send for what it receives; the blanket and the walk in the viewer), rework the Theo server that exists and measure before and after, then finish Theo with each remaining piece listed beside the decision it waits on. Nothing is built and David has not yet read or approved it. The one firm decision is "sees"; the door as a table is being thought over.

**The goal, written down (2026-12-17).** `Goal.md` states what Last is for, in David's words: a tree graph that shows the codebase accurately and can be understood at a glance, walked piece by piece down to the code, so that agents can be given more responsibility without losing our understanding of the software. It also holds the open questions (can a program write or refactor code into this form; the limits; whether to back off a bit). Judge the ideas in `MissingIdeas.md` against it. It also holds a proposed closed vocabulary of five kinds (part, tells, sees, keeps, outside), not yet agreed. **Agreed the same day:** a granted read ("sees") is drawn and budgeted but left out of the loop rule (idea 1 in `MissingIdeas.md`; `PersistenceIdea.md` corrected). The count behind it is in `Learnings.md`, "The four loops, sorted". Nothing is built. Still open: how directed loops are treated, the budget of reads, the vocabulary, and ideas 2 to 5.

**Tried in a browser, and a change of aim (2026-12-15, evening).** Theo runs on the dev server as the service `theo` (port 8088, reached by a port forward) with the original's pages. The first question blanked the page: `/api/typical-times` answered `{}` where the chat page reads two values. Fixed in `5c98918`. David then said the goal is to learn about the approach, not to produce an application to serve; the original Theo will diverge and that is fine. So full parity, the data import and going live are no longer aims in themselves. The conversation that followed, on persistence and the edge, is written up in `PersistenceIdea.md`. The viewer now shows stores and reference data as marks (`97f4908`); David has not yet said how it looks, and nobody has seen it in a browser. The service `theo` is stopped (still enabled, so it starts with the server).

**The viewer looked at, and a second one (2026-12-15, a local session).** Not committed yet.
- David asked whether the side panel's text is out of date with the drawings. The page is current with the tree, and the text of each branch matches its wires, except two sentences: `readers.log` says "Nothing else in **accounts**…" (the old name of `readers`), and `public_links` says it is "the only part that serves people who have not signed in", which joining and signing in also do ("shows content to" would be true). Not fixed yet.
- New page `generated/tree.html` (template `viewer/tree.html`, written by `pow.py view` beside `view.html`, linked both ways): the whole tree at once, one row per part, and an arc for each pair of parts that talk, followed through the ports to the parts at the ends; blue within a branch, orange dashed across branches. Theo: 23 pairs, 15 within a branch, 8 across; `browsing`, `feedback`, `site` and `log` talk to no other part.
- David needs larger text to read. Both pages' words were enlarged; the step-by-step diagram no longer shrinks below 1.3 times its drawn size, and scrolls when it does not fit.
- Other views offered, not made: nested boxes for the whole tree; only the wires that cross branches.
- **The Copy Principle** (David's): if giving each user an independent copy of a shared resource changes nothing, the sharing is an ignorable dependence, a loop no signal travels around. Written up in `RULES.md` under "Aim for a tree". It came up because whether the AI parts share one client does not matter.
- **Naming became a skill and a tool (not committed).** `.claude/skills/naming-parts/SKILL.md` (the naming prompt, tested once by an agent with no context on Theo's unnamed nodes; its proposals are only in `figures/proposed-names/names.json`, shown in `figures/proposed-names/tree.html` and `view.html`). `tool/rename.py` (new file, kept out of `pow.py` because the dev server may edit it): `init`/`check`/`plan`/`apply` over `names.toml`, one record per node (path, name, status open/proposed/decided, override, distinction, reason, alternatives, findings, was). Tried on a scratch copy of Theo with the decided names and one override: everything moved, `kept` lines were added, it builds, and all tests but one pass. **Left to do:** `acceptance/tests/readers.rs:254` checks part paths written inside Rust strings ("membership/accounts.account_events -> readers/usage...") and `apply` does not change paths inside strings; either teach it to, or have it list them like the old-name sentences. Then a self-test for `rename.py`. Theo has no `names.toml` yet: run `rename.py init systems/theo` and fill in the decided names.
- **Problems found while naming (checked by reading the code, not by running):** `log` records only failed sign-ins (the only recording is `door.rs:288`), so sign-ups are never logged and there is no per-address sign-up limit; the door asks `costs` in the owner's name and filters for the reader (`door_library.rs:317`), so the door decides; `usage`'s `RecordChat`, `ChatUsers`, `UseQuestion` and `saved/record`'s `WishedBooks` are sent by nothing outside tests. Not checked: `feedback` keeps a copy of answer text that outlives a deleted conversation.
- New names decided, not applied: `users`, `ai_study_aids`, `library_browsing`, `ai_answering`, `ai_short_versions`, `account_management` (was `membership`), `identity_and_access` (was `accounts`), `active_sign_ins` (was `sessions`), `answer_preferences` (was `preferences`); `site` to be named once its contents are settled (see below); anything using AI starts with `ai_` (open question 5).

**Full functionality is an aim again (2026-12-15, late night).** David: "we need to be able to make fair comparisons in the complexity so we can't implement less and claim it is simpler because of our approach", and then "build it all out". He allowed parallel agents, and commits on this server without asking each time, for this run. The original answers 83 web addresses; about 20 were refused by the new door and about a dozen answered roughly. The run:
- Each agent works in its own git worktree under a common brief (the decisions belong in parts; the door only translates; a join lives on the path between its owners; done means tested; report every loop, relay and oversized part as a finding). The server has 2 processors, so three agents at a time, sharing one build folder (`/home/ubuntu/code/last-target`).
- **Open items when the conversation was cleared (2026-12-16).** Nothing is running; `main` is pushed.
  1. **The discussion to continue:** which of the ideas in `MissingIdeas.md` to take into Last, before building more of Theo. Claude's recommendation: asking differs from changing (idea 1), then rules for the edge (idea 2). Nothing is decided.
  2. **Then, building:** the library pipeline (batch work, new for Last), the terminal commands, and the comparison with adapters counted. All paused by David ("Not now").
  3. **Agent worktrees:** fifteen under `.claude/worktrees/`, all finished and their work on `main`. David said "Not yet" to removing them. Two of them (`agent-a71e0d534dc673ad2`, `agent-a6c556673c4e39a60`) hold the old commits and a checked-out copy of the private archive; never push those branches (the pre-push guard refuses).
  4. **The Theo running on this server** (started at boot, from `state/`) is an old build from before these merges. Rebuild and restart it before anyone looks at the pages; nobody has yet.
  5. **On the server, not in git:** `temp_data.tar.gz` (unopened; David's word needed), `data/models/` (needed for search by meaning), the Jev key at `~/.config/jev/api_key.txt`.
  6. **The brief for agents** is now in the repo: `systems/theo/AGENT_BRIEF.md`.
- **Reflection before building more (2026-12-16).** What the run showed about Last is in `Learnings.md`; the ideas the concept may be missing, ranked, are in `MissingIdeas.md` (proposals, none agreed). David wants the entire Theo rebuilt, and by lines about 37% of the whole codebase is (about 65% of the Python): the library's building side, the terminal commands, the web pages and deployment remain. He paused the comparison and further building to reflect first. He wants Fable for work on Last itself and Opus for building Theo with it.
- **Where things stand (2026-12-16 by the server's clock, `63e3766`).** `main` passes `check` (31 leaves, 9 parents, 141 wires) and the adapters' tests (106 passed, none failed). Merged since the entry below: times with their zone; the owner's "Answers at once" enforced; the eight limits on the settings page; Jev for the agent's `topic` and `search --rerank` (key at `~/.config/jev/api_key.txt`, put there by David; host tests run with no key so they cannot spend money). `ADDRESSES.md`: of 91, **82 done** (46 compared, 36 tested at the door), **5 rough** (three need the real AI to compare; saved-conversation search ranking; one wording that would need a loop), **4 missing** (cross-references and two harmony pages: no tables in our index; the `/llm` proxy). **Left:** optionally a small paid run of the three AI-dependent addresses; someone looking at the pages in a browser; then the comparison with adapters counted (David wants that done with the most care). Spent so far on this server: about $280 at API list prices, about 410 million tokens (mostly cache reads), 8 hours of active main conversation and 12 hours of agents, over 42 hours of calendar time.
- **The rough addresses and search by meaning are merged (2026-12-17, `7f3e77b`).** `main` passes `check` (31 leaves, 9 parents, 141 wires) and the adapters' tests (95 passed, none failed). `ADDRESSES.md`: of 91, **77 done** (46 compared with the original's code, 31 tested at the door), **10 rough**, **4 missing** (cross-references and the two harmony pages: no tables in our index; the `/llm` proxy). Search by meaning needs `data/models/` (the original's ONNX model, 67 MB, downloaded from its own source, and ONNX Runtime copied from the original's environment; not in git): without it search falls back to words and says so. It costs 192 MB of vectors and about 0.8 s at start; a search blocks Theo's one thread about 110 ms longer. **Next:** fix times given without a zone (every address with a time is off by the browser's distance from UTC) and the owner's "Answers at once" setting, which nothing passes on; then the comparison with adapters counted. More findings in the agents' reports: the owner's sign-in list is written by the door (a loop would be needed otherwise); the developer's `feedback.md` is written outside the diagram (a root out port would break the store's test); the judging service the original's `topic` asks (Jev) is not here.
- **Everything built so far is on `main` (2026-12-17, `3b1b7b8`).** The reader's remaining gaps are merged too (item 3 below is done): `check` passes (31 leaves, 9 parents, 139 wires) and the adapters' tests are 80 passed, none failed, in main's own build folders. Flattened loops: 4. `systems/theo/ADDRESSES.md` is the measure of parity: of the original's 91 addresses, **55 done** (28 compared with the original's code, 27 tested at the door), **32 rough**, **4 missing** (cross-references, the two harmony pages, the `/llm` proxy). **Next:** the rough addresses (most lack only a test at the door); search by meaning; then the comparison with adapters counted. New findings: the root border is over budget (9 against 8, from the new bundle `study_writer`); `adapters/host/src/status.rs` renumbers any plain 400 whose sentence begins like a line in its table, which someone editing a door file cannot see from there. The server restarted on 2026-12-17 and the scratch folder was cleared: the agents' brief was rewritten, the earlier comparison harnesses are gone.
- **The AI agent's work is on `main` (2026-12-17).** Items 1 and 2 below are done: `main` passes `check` (31 leaves, 9 parents, 135 wires) and the adapters' tests (77 passed, none failed), run in main's own build folders. Next is item 3, then: the rough addresses in `systems/theo/ADDRESSES.md`, search by meaning, and the comparison with adapters counted (the comparison's conclusions want the most care). David may hand the build-out to another model; the agents' common brief is `/tmp/claude-1000/s/117263570733/scratchpad/BRIEF.md` (a scratch file: if it is gone, its rules are those in this file plus: each agent its own worktree and build folder; first `git merge --ff-only main`; never `git add -A`; never write in the original's folder; never open `temp_data.tar.gz`; report done, rough, not done; no real AI without saying what it costs).
- **Where the run stopped the second time (2026-12-16): usage ran out again.** Pick up here, in order:
  1. `main` is at `0ae9add` plus this note: the five public-page addresses for a person, place and events (1,353 of 1,353 answers identical to the original; a too-loose rule on names fixed). The agent's own checks passed; **my re-check of `main` in its own build folders was running when usage ran out and its result was not read: run `check` and the adapters' tests again.**
  2. Branch `with-agent` (local only) = `main` as of `2f74906` + the AI agent's work carried onto it; verified there (`check` PASS, 31 leaves, 9 parents, 135 wires; all adapter tests pass). **David said "That's fine" on 2026-12-16 to publishing the original's reader wording**, so it may go into `main` and be pushed: merge `with-agent` into `main`, run the checks, then push.
  3. **The reader's remaining gaps: finished, not merged.** Branch `worktree-agent-a1c67970d2a2cf7a1`, commit `fb45afd`, made on `e01458e` (its own checks: `check` PASS, 30 leaves, 138 wires; all adapter tests pass). Summaries and explanations are written as they arrive; the typical time of an answer (2,000 of 2,000 made-up histories identical to the original's); the original's status numbers for refusals; the limit on failed attempts; and `systems/theo/ADDRESSES.md`: of the original's 91 addresses it marks 49 done, 33 rough, 9 missing (five of the nine have since been built, on `main`). **It adds a root in port, `writer_words`** (no new out, so the store's test is untouched). Merge it into `main` after `with-agent`; expect conflicts in `door.rs`, `main.rs`, `outside.rs`, `core.rs` and shared types; then bring `ADDRESSES.md` up to date. Findings: streaming cost 4 wires and two out ports on `writing` for what is one line; the door finds a status number by matching a part's sentence (a reworded refusal silently becomes 400); `chapter_summaries` and `verse_explanations` are near duplicates; several things not built are listed in its report (sign-up limits per day, refusal from abroad, field length limits, cookie renewal).
  4. Then: search by meaning; the comparison redone with adapters counted; prune the old commits that hold the archive (below).
- **The library's pages are merged (2026-12-16, `e01458e`).** `main` passes `check` (30 leaves, 9 parents, 134 wires) and every adapter test. Compared with the original's own code as owner and as reader: 2,322 of 2,322 addresses identical, 420 of 421 searches (the one fixed, then 19 of 19 more). `browsing/reading` is now `browsing/books` and `browsing/scripture`; `/api/standards` and `/api/proofs` built; `/api/crossrefs` and the two harmony addresses not built (our index has no tables for them). `tool/library_data.py` now carries each shelf's wording and each Bible's note into `data/catalog.json` (regenerated; nothing else in it changed).
- **The AI agent's work is finished but not on `main`** (branch `worktree-agent-a3659105252ebbc54`): all the original's lookups this index can serve (3,253 of 3,255 commands give identical text), a new part `conversations/answering/briefing` that decides what an AI lookup may draw on, the reader's wording, the original's skill, labels, and three real questions run ($0.66). **It copies the original's reader wording word for word into `briefing/src/wording.rs`; the original's licence is all rights reserved and this repository is public. David has been asked whether it may be published; until he answers, nothing holding it is pushed.** An agent is carrying it onto the current `main` on a branch of its own.
- **Out now (three agents):** that merge; study aids written as they arrive, the typical time, the reader's small gaps and `systems/theo/ADDRESSES.md` (every original address marked done, rough or missing); the five public-page addresses for a person, place and events. **After these:** search by meaning; the comparison redone with adapters counted.
- **The owner's pages are merged (2026-12-16, `706d951`).** `main` passes `check` (29 leaves, 9 parents, 134 wires) and every adapter test, run in main's own build folders. The approved line is in the store's test. `pages` gained one port (`everyone`) for the owner's list of all links; the flattened system has 4 loops, as the owner's pages alone had. Root now has 9 ports or bundles on its border (budget 8) and the bundle `chat` holds 10: warnings, to be looked at.
- **A mistake with the private archive, put right.** On 2026-12-15 a `git add -A` on the parked merge branch committed `temp_data.tar.gz` (that branch did not yet have the ignore rule), and the merge carried it into `main` on this server. It never reached GitHub. The three unpushed commits were rebuilt without it; the file on disk is unchanged. **Rules from this:** never `git add -A` here, name the files; `.git/hooks/pre-push` on this server refuses any push whose commits hold `temp_data` or `data/`. **Still to do:** the old commits are still held by two agents' branches (`worktree-agent-a71e0d534dc673ad2`, finished; `worktree-agent-a6c556673c4e39a60`, running, whose work must be moved onto the clean `main` with `git rebase --onto main 1fcfbec` before merging, never merged as it is). Agents' worktrees made from the old commits also hold a checked-out copy of the archive. When those branches and worktrees are gone, the old commits can be pruned (ask David).
- **Taken up again on 2026-12-16.** People, places and events are merged (`120dae7`): `main` passes `check` (28 leaves, 9 parents, 121 wires) and the adapters' tests. Three agents are out, each in its own worktree with a build folder of its own: one merging the owner's pages (item 3 below; it may add the approved line to the store's test), one on the rough library shapes, one on the AI agent's lookups, wording and whether its withholding can move inside the diagram. Not yet sent: study aids written as they arrive and other small gaps; search by meaning; the five public-page addresses; the list of every original address; the comparison with adapters counted. The items below are as they stood when usage ran out; item 2 is now done.
- **Where the run stopped (2026-12-15, about 23:30 UTC): usage ran out.** `main` is at `5bd2a50` and passes `check` and the adapters' tests. Nothing after that is merged. Pick up here:
  1. **Public links and the public page: merged** (`5bd2a50`), eight addresses done and tested. `public_links` is now a parent of `pages`, `showing`, `lookups`.
  2. **People, places and events: finished, not merged.** Branch `worktree-agent-a057f6f441655ab39` (commit `fdc95e1`): eleven addresses, compared with the original's own code on 1,220 addresses (1,219 identical). The merge is begun on branch `merge-names-wip`: parts and adapters build; `shared::gather_places` and `gather_timeline` were made so `browsing/names` and the public page's `lookups` share one way of gathering. **Left to do there:** port the stand-in libraries in `root/conversations/public_links/lookups/tests/contract.rs` (and check `showing`'s tests) from `map_places`, `family_tree`, `timeline` to `places_named`, `places_in`, `family_of`, `events_named`, `events_in`; then `check`, the adapters' tests, and merge into `main`.
  3. **The owner's pages: finished, not merged.** Branch `worktree-agent-ad054d27db6c2b864` (commit `c10cd9e`). Its checks were run again in a build folder of its own and gave the same results: `check` passes (26 leaves, 128 wires); host and library tests pass; the store's test does not build, for the reason that follows. To re-apply its public-links change on the new three-part `public_links`: one port listing every link for the owner (`AllLinksRequest`, `OwnerLink`, its `owner.rs`), which must take each link's maker from what `pages` keeps; drop its own `views` counter; use the kept deletion time. It adds a root port, so `adapters/store/tests/stop_and_start.rs` needs one more arm (`| RootOut::OverviewRequestsReply(r)`); the agent's edit was refused by the permission system, and **David said yes to that one line on 2026-12-15** (not yet made; make it when merging). It will also conflict with 1 in `public_links` (it added an owner's list and featuring to the old single part).
  4. **Findings so far, for the paper.** The owner's pages took the flattened system from 2 loops to 4 while every view stayed loop-free (the per-view count ignores direction and parallel wires); `readers` and `conversations` now each ask the other; `readers/usage` is a relay and where joins collect. Several rules sit in the library adapter, outside the diagram (which person a bare name means, orderings, the 30-verse limit). A new root port breaks the store's test, which names every port: a far-away effect. A change of reply types in one branch broke a part in another, caught by the compiler.
  5. **The shared build folder was a mistake:** cargo took one worktree's compiled `shared` for another's. Each agent needs a build folder of its own (about 4 GB each; 22 GB were free). `/home/ubuntu/code/last-target` can be deleted.
  6. **The original's folder** (`/home/ubuntu/code/theology`) is being worked in by David's other session, `dev1-theo`; its `git status` count is no longer a check on us.
- **Wave 2, not started:** the rough library shapes (library, node, search, glossary, commentary); the agent's missing lookups and the reader's wording; study aids written as they arrive, typical times and other small gaps.
- **Wave 3, not started:** search by meaning (needs an embedding model beside Theo); a person, place and events on a public page (five addresses under `/api/public/{key}/`); a list of every original address marked done, rough or missing; the comparison redone with adapters counted.
- **The original's real data is on this server.** David put `temp_data.tar.gz` (9 MB) in the top folder of this project on 2026-12-15: the production database and data of the original Theo. He said not to open it yet, only to record it. It is private (accounts, password hashes, conversations) and this repository is public: it is in `.gitignore` and must never be committed, nor its contents. Open it only at David's word.
- **Needs David:** a look at the pages in a browser; his word before the real data is opened.

**A change of direction (2026-12-15, night): own the facts, not the layout.** After step 1 David judged that keeping data under each part's place in the tree couples storage to computing too closely. He agreed to change over: the tree fixes who owns each fact and who may read it; where and how it is kept is free, behind a mapping the tool checks. Permissions travel the graph; data need not. It is written up in `PersistenceIdea.md`, "A change of direction". **David approved the redrafted steps below on 2026-12-15 ("Yes. Update the plans we can try this").** Each is still judged before the next.

1. **Done: a part's data kept piece by piece.** Kept as built. See below.
2. **Ownership declared, layout mapped.** Each part's kept facts get a kept name that survives a rename or a move. A mapping for each store says where each is kept and by which mechanism (whole, or a row at a time, to begin with); with nothing said it is as today. Two tests: move a part that holds data and lose nothing; and change how `delivery`'s pieces are laid out in the store without touching `delivery`.
3. **One granted read.** `readers` with their usage, joined today by the edge in `door_admin.rs`. First as messages only, by a part. Then as a view the owner publishes, granted at the shared parent, drawn in the viewer and counted in the loops, and handed read-only to the reader's step. A test requires both to give the same rows. A reader sees the owner's data as it stood when the current outside message arrived (agreed with David).
4. **The database as mechanism.** The granted read answered by a generated SQL query over the mapped tables. Only if step 3 shows it is worth building.

The plan as first approved, for the record: (2) let data follow the tree, (3) one relationship declared at a parent, (4) the database as mechanism.

**Step 3 is done in its first form, by messages, for David to judge (2026-12-15, night).** The join the edge did is now inside the tree.
- **What it was.** The owner's page of people set each person's questions beside what they cost. The door asked `usage` for the people and `costs` for the totals and merged them itself (`door_admin.rs`).
- **What it is.** `usage` has a new request, `Roster`, and a new port, `cost_totals`, wired to `costs.requests`. Asked for the table, it asks `costs`, waits, and replies with each person and their cost. The door only lays the answer out. `costs` changed by one thing: its request port now has two callers, so it hands the reply back to whoever asked.
- **Who may see it is still decided in one place.** The request says who is asking; `usage` passes that on, and `costs` refuses anyone but the owner, in its own words. `usage` adds up no money.
- **A finding: a join lives on the path between its owners.** A separate joining part wired to both `usage` and `costs` would have made a loop, because those two are already wired. So the join went into `usage`. Written up in `PersistenceIdea.md`.
- **By David's yardstick** (a local change must not surprise far away): the change touched `usage`, one line of `costs`, and one wire in `readers`, all in one view. Nothing outside `readers` changed but the door's one call.
- **Checked:** `check` passes on Theo (116 wires); one new contract clause on `usage` with its test; the readers group's test takes the table through the real wiring and compares it with the two asked for apart; the host's door test, which reads the people page, passes.
- **Stated as a rule** in `RULES.md`, "One outside message at a time": what makes such a join consistent. It follows from how `deliver` is generated; there is still no test that would fail if the generator broke it.
- **Not done, on purpose:** the direct read (a published view, a grant drawn in the viewer, the snapshot). David and I agreed to see the message form first. Nothing here is slow: the join is two messages inside one delivery.
- **What David should know before judging:**
  - **`usage` now waits.** It keeps a small list of requests it has passed to `costs`. `costs` answers within the same delivery, so the list is empty between messages, but it is one more part with the waiting pattern.
  - **`usage` got bigger, not a new box.** The tree rule pushed the join into an existing part. If joins pile up in one part, that part becomes the place complexity hides.
  - **The reply types stay loose.** The table rides on `PeopleReply`, like the rest of readers.
  - **The door still asks `usage` for two limits** beside the table. Those are `usage`'s own, so nothing is merged across owners.

**Step 2 is done, for David to judge (2026-12-15, night).** Data is kept under a name and laid out by a declaration, both apart from the parts.
- **Kept names.** A leaf's `component.toml` may say `kept = "old/path"`. Its state is kept under that name, not its path, and caller tokens are made from it. With nothing said the name is the path, so nothing in Theo changed. The runtime lists the names as `KEPT`; the store keys everything by them.
- **Layout.** `pow.toml` may say, under `[[layout]]`, how one table of one part is laid out: a row at a time in the common table (nothing said), a row at a time in a table of its own (`into`), or as one piece (`how = "whole"`). The checker refuses a layout for a part or table that is not there. The runtime carries it as `LAYOUT`.
- **The store follows it and moves data.** The file records the layout it is in. At `open`, if the declared layout differs, what is kept is moved in one transaction before anything loads, and the host prints what moved.
- **Theo declares one layout:** `delivery`'s pieces in a table of their own, `answer_pieces`. An existing state file is moved to it at the next start.
- **The two tests the plan asked for:**
  - *Move a part that holds data.* In the tool's self-test, on a copy of the numbering example: the system is stopped with an invoice half made; `counter` and `invoices` are renamed and keep their kept names; a new system is given the old state by name, the clock's answer still reaches the renamed part, the invoice is finished and the numbers carry on. Renamed without the name, the start fails and says what could not be placed.
  - *Change the layout without touching the part.* In the store's tests, on Theo: 30 pieces are written, then the same file is opened with the pieces as one piece, then in the common table, then as declared. Each time the data moves, every part holds exactly what it held, and `delivery` carries on. `delivery`'s code was not touched in this step.
- **Checked:** `check` passes on Theo and both examples; the self-test is 48 of 48 (four new cheats, three steps of the rename); the store's tests are 9, the host's and the library's pass.
- **What David should know before judging:**
  - **Only tables can be laid out.** A part's state apart from its tables is still one piece under the part's name. `record`, the large one, has no tables yet, so nothing here helps it until it does.
  - **The move test renames; it does not split or merge.** A part cut in two, or two made one, still needs a rewriting step, and there is still no tool for that.
  - **The layouts are few and plain.** The store cannot see inside a key or a row (they are the part's bytes), so it cannot give a key's parts columns of their own. Step 4 needs that, for a query the database can answer.
  - **A kept name must be written by hand** when a part moves. The tool does not notice a move; the store notices afterwards, as before.
  - **The viewer does not show kept names or layouts.**
- Agreed for step 3's direct read, when it is built: a reader sees the owner's data as it stood when the outside message arrived; the writer publishes a view and parents grant it.

**Step 1 is done, for David to judge (2026-12-15, late).** A part's state may hold tables, and their rows are kept one at a time.
- **What a part writes.** `answers: Table<ChatId, Latest>` in its state, and `shared::stored!(struct State { } tables { answers, pieces });`. A table is a map that remembers which rows changed. `step` is as pure as before and names no key and no store. Only a state may hold tables; a table inside another kept type does not compile. `RULES.md` has the section "A state too large to keep whole: tables".
- **The tool** (`tool/stored.rs`, `tool/pow.py`): the generated runtime gained `take_rows(part)`, `rows(part)` and `put_row(part, ...)`. The second run of the end-to-end tests (a stop and a start before every message) now also takes every row out and puts it back. Broken on purpose (rows not given back), that run failed, naming `delivery`.
- **The store** keeps a table's rows in a second SQLite table, `table_rows` (part's path, table's name, row's key, bytes), written in the same transaction as the parts. An old state file opens as it is.
- **`delivery`** now holds two tables: each chat's latest answer (whose, when, how many pieces), and the pieces by chat and number. A piece is two rows written. Its behaviour is unchanged (its five tests pass untouched); its contract has one new clause, that a piece is kept without writing the earlier ones again.
- **Measured** (`cargo test -p theo_store --release -- --ignored --nocapture how_much`, in `adapters`): one answer of 400 pieces of 270 characters. Every piece writes about 740 bytes, the first and the four-hundredth alike; 290 KB in all. Before, each piece rewrote everything `delivery` held, which by piece 400 is 151 KB; that adds up to about 30 MB for the answer (worked out from the sizes, not run). A piece takes about 3 ms to keep, nearly all of it the disk being made to wait for the write.
- **Checked:** `check` passes on Theo and on both examples; the self-test is 41 of 41; the adapters' tests pass (store 8, with two new: a long answer kept piece by piece across a stop and a start, and rows that cannot be loaded stop the start and name the part); four new tests of tables in `shared/tests/stored.rs`.
- **What David should know before judging:**
  - **Pieces kept by an existing state file are dropped at the first start with this version.** `delivery`'s old field (`chats`, kept whole) has no successor of the same name, so it goes the way of any removed field, quietly. What is lost is only the half-day store of pieces for a browser that reconnects; saved conversations are in `record` and are untouched. A field made a table under the *same* name refuses to load instead, and says so.
  - **Tables change what is written, not what is held.** Everything is still in memory and is all loaded at a start. Nothing here lets a part ask the store a question.
  - **`record` is not changed.** It is the other large part (it rewrote 5 MB per answer at 2,000 conversations) and is the obvious next use: a table of conversations, or of turns. Not done, because step 1 named `delivery` alone.
  - **A whole row is still written.** `Latest` is small, so this costs nothing here. A part that keeps a growing list inside one row has only moved the problem.
  - **If a write fails, the rows it was about are not offered again.** This rests on the host's existing duty to stop when keeping fails. It is one more duty on trust.
  - **No example exercises tables.** The tool's self-test covers them only through the shared machinery; the proof is in Theo's own tests.
- **Step 2 is not started.** David judged step 1 on 2026-12-15: it works, and it showed the coupling described above. It is committed as `0d9fc11`.

Working notes for whoever continues: run `. ~/.cargo/env` before the tool; the tool already knows what each part reads (`reads` in `component.toml`) and whether it keeps state; the generated runtime handles one outside message to the end before the next (the queue loop in `generate`), which is what makes a join by messages consistent, but this is read from the code and not yet stated as a rule or tested.

## 0. Where we stopped (end of 2026-12-14)

**State.** Every part of Theo inside the diagram is written, and the library adapter outside it reads the real index. `python3 tool/pow.py check systems/theo` passes: 25 leaves, 8 parents (Theo, readers, conversations, bible_reader, browsing, readers/membership, conversations/answering, conversations/saved). Theo keeps its state across a stop and a start (see "Storage" below). The self-test is 38 of 38. The overnight work of 2026-12-15 was pushed that day at David's word, up to `6d37e1c`, to https://github.com/dave31415/last (public). The diagram page now has a phone layout (the diagram on top, scrolled sideways; the text below), and can be shown to David in a phone chat by publishing `generated/view.html` as a private artifact.

**Moved to the dev server (2026-12-15).** Development continues on the server, in `/home/ubuntu/code/last`; the original Theo there is `/home/ubuntu/code/theology`. Rust 1.100.1 was installed with rustup (steps are in `README.md`), and `check` and the self-test pass there. The server is Linux on aarch64, has no `sqlite3` command (Python's `sqlite3` module works), and has network access.

**The library question is answered: David chose a copy.** The index and its vectors were copied from the original Theo into `data/` in this project (`data/theology.db`, 2.3 GB, build `95fcb6c254714eba89989e3cacae477b`, 112,942 nodes; `data/vectors/`). The copies were checked against the originals by SHA-256. `/data/` is in `.gitignore`: the text is partly in copyright and this repository is public, so it must never be committed. The adapter reads this copy, not the original. David notes that Theo's code has changed a little since the snapshot in `repos/theo/` was taken, and he does not think that affects the data. What was found earlier on the Mac, reading only (the question then was whether to read the original in place):
- It is the library index: 2.3 GB, 112,942 nodes; tables `works`, `nodes`, `chunks` (+FTS), `verses` (+FTS), `passages`, `people`, `places`, `events`, `glossary`, `meta` and link tables. Vectors are in `data/vectors/`. Accounts and saved conversations are elsewhere (`data/app.db`, `data/usage.db`).
- Open it only as `sqlite3 'file:<path>?immutable=1'`, which writes no files beside it. A plain open of a database in WAL mode can create `-shm` and `-wal` files, and that would break the rule never to modify that folder.
- There are no Rust crates on this machine (the cargo registry cache is empty) and all builds have been `--offline`. So the choice is: call the built-in `/usr/bin/sqlite3 -json` from the adapter (recommended to David: nothing to download, slow per lookup, fine for a first test), or download `rusqlite` once.
- The alternative of copying the database into this project was rejected by the coordinator as worse: 2.3 GB of partly copyrighted text inside a public repo's folder, even if git-ignored.

**The order agreed with David** (he said "That's fine. Continue" to it):
1. Done: the library finds, the parts decide; browsing merged; the study-aid leak closed.
2. Done: `readers` joined.
3. **Done 2026-12-15: one adapter end to end.** See "The library adapter" below.
4. **Under way:** the reply types for chapters, maps, family trees and timelines, driven by what the real data looks like.
   - **Done 2026-12-15 (overnight, for David to judge): a chapter.** `BibleOp::Chapter` now answers with `BrowseAnswer::Chapter(BibleChapter)`: the whole chapter, each verse with its number, the verses asked for marked, and the chapters before and after named across books. A verse this Bible leaves out (Acts 8:37 in the ASV) is shown in its place from the Bible that has it, and says which. The decisions are in the `reading` part, with a new contract clause and test; the library only says which Bible fills another's gaps (`fills_gaps_from`) and gives verses, which now carry their chapter and verse numbers. Checked through Theo against the real index.
   - **Done 2026-12-15 (overnight, for David to judge): a map, a family tree, a timeline.** `NamesOp::PlacesFor`, `Family` and `EventsFor` now answer with `BrowseAnswer::Map`, `Family` and `Timeline`. A place has its kind, where it most likely was (latitude and longitude in millionths of a degree, a confidence from 0 to 1000), the other sites proposed, and how many verses name it. A relative has what they are to the person (parent, spouse, sibling, half-sibling, child), the references the tie rests on, and whether those state it. An event has its kind (Bible, church, period), years (BC negative), whether the date is approximate, the disputed dates with whose each is and on what ground, and a weight. Checked through Theo against the real index: the places of Acts 16:6-12 in the order the passage names them, Isaac's family, and a timeline put in the order of history.
   - **How it was done, and what is left loose.** Three lookups were added to `Library` (`map_places`, `family_tree`, `timeline`) beside the loose ones (`places_for`, `family`, `events_for`), which `public_links` still uses for its pictures (`LinkAnswer::Picture(String)`). When that is tightened the loose three can go. Still loose: one person, place or event in full (text with dictionary entries), the shelves, outlines and glossary (`BrowseLine`).
   - **An honesty flag.** For a map and a timeline the `reading` part now does little but drop blank names, refuse an empty request and pass the library's answer on: Scripture's own facts carry no marks, so there is nothing to withhold. That is the "passes a lookup straight through" pattern section 6 warns of. It is truthful (browsing is the library speaking) but the part's contract says little about these two.
5. **Done 2026-12-15: storage.** David agreed to it ("yes, start on storage"), in its simplest form: each part's state saved whole. See "Storage" below.
6. **Done 2026-12-15, in a first form: the web layer, with one real question end to end.** David asked for it ("Let's finish the web layer and then have a look at the whole thing"). See "The web layer" below.
7. **Under way 2026-12-15: finishing the rewrite** (David: "I'd like to finish the rewrite"; the review of the approach waits). The order agreed: (a) the original's addresses, so that its front end runs on the new Theo: **done in a first form, see "The original's addresses" below**; (b) bring the real data across from the original's database; (c) bring the agent up to the original's instructions and lookups; (d) loose ends, then go live. He also asked to try it on this server when ready.
8. Later, at David's word: look at the whole thing and see what needs to be improved about the approach. The findings so far are gathered under "For the review of the approach" below.

**The web layer (2026-12-15).** `systems/theo/adapters/host`, crate `theo_host`, program `theo`. `README.md` says how to run it. Four files:
- `core.rs`: the one thread where Theo runs. Messages are delivered one at a time in the order they arrive; after each the store keeps what changed; only then does anything go out. If keeping fails the program stops.
- `outside.rs`: what Theo asks the outside for, each on a thread of its own, the result coming back as an ordinary message. The hasher is Argon2 (as the original's). The small model and the AI agent are the Claude program installed on the machine (`claude -p`), with its own sign-in: **no key is held**, as in the original, which uses the same program through its SDK.
- `st.rs`: the agent's lookups. The agent has one tool, `st`, served by `theo st-server` (the tool protocol, MCP, over input and output), with the original's command wording (`read wcf.11.1`, `search "..."`, `sources ...`) because `directing` describes lookups to the reader by reading that wording. Lookups go through the library adapter.
- `web.rs` and `page.html`: the door for browsers (JSON), and one small page: set up the owner, sign in, ask, watch the answer being written, stop it, see saved conversations.

What was done for real, against the real library and the real models, on 2026-12-15:
- A new Theo was set up, the owner signed in (a wrong password refused), and asked "What does the Westminster Confession say justification is?". The agent read WCF 11.1, listed its sources, and the answer came back in 5 seconds, correct, cited, with its source linked and what it cost counted.
- The program was stopped and started from its file: still signed in, the conversation still saved. A follow-up in the same chat ("which verse does it lean on most for that?") was understood, so the agent took the conversation up again.
- A shorter version of an answer was written by the small model. An answer was stopped part-way: it closed as stopped, and no process was left behind.
- An automated test (`host/tests/door.rs`) does the same through the real program, the real library and a real state file, with a stand-in for the Claude program, so no model is called. 1 passes.

What this first form is not:
- **Not the original's door or front end**: true of the first form; replaced the same day, see "The original's addresses" below.
- **Not the original's agent.** The standing orders in `st.rs` are a short text of mine, not the original's study instructions and skills. Seven lookups, by words only (no search by meaning, no topics).
- **This machine only** (`127.0.0.1`), plain HTTP, no limit on sign-in attempts.

**For the review of the approach** (what building storage and the web layer showed; David wants to look at the whole and may want new ideas):
- **Decisions ended up outside the diagram.** (a) What the agent may be given: `st.rs` withholds texts marked not for models and works the reader may not see. That is the rule "the library finds, the parts decide" broken, because the agent's lookups never pass through a part. (b) Who may ask: `AccountRequest`, `UsageRequest` and others carry no reader, so "only the owner may list accounts" would have to be the host's rule. The first door avoids it by not offering those addresses.
- **The host's duties are on trust.** Keep before sending; stop if keeping fails; one message at a time; never reuse a request number; clear the trace. None is checked by the tool. A wrong host would pass every check.
- **Ordering lives in the host and was easy there.** Sign-in is two messages (check the password, begin a session); the web thread sends the second when the first replies. No part needed to know.
- **Waiting is invisible in the diagram.** A request for a shorter version does not reply until a model has written; a question replies at once and its answer comes as pieces. Nothing a reader of the diagram sees tells the two apart, and the host has to know (its patience, its threads).
- **A part reads another program's wording.** `directing` describes lookups by parsing the agent's command text. The agent's tool therefore had to copy the original's command line. That is a wire the diagram does not show.
- **A gap in a contract showed only from a browser.** A chat's pieces are numbered afresh for each answer, and until the new answer's first piece is made, asking for pieces gives the earlier answer again. The page worked round it by comparing text. **Closed 2026-12-15**: every piece now carries the number of its answer, with a clause and a test in `delivery`'s contract.
- **Adapters are most of the new code and none of the diagram.** Library, store and host are about 3,100 lines of ordinary Rust against 25 parts a person can read. The comparison in `figures/` should count them.
- **What held:** no part changed to gain storage or a web door (only `stored!` lines); the first real question worked on the first try after the host compiled; a restart mid-conversation lost nothing.

**Storage (2026-12-15).** Theo can now stop and start with nothing lost. Three pieces:
- **Each part says how its state becomes bytes** (`shared::stored!(struct State { ... })` beside the definition, and the same for the 111 types the states are made of). The parts still read and write nothing. The machinery is `tool/stored.rs`, which the tool copies into a system's shared crate when `pow.toml` says `storage = true`; `RULES.md` has a new section, "Keeping state across a stop". The `stored!` lines were added by a one-off script and the compiler checks them: a field left out does not compile.
- **The generated runtime** gained `kept(part)`, `put_back(part, bytes)`, `take_changed()` and `PARTS`. Caller tokens are now made from the caller's place in the diagram instead of a count, because some parts hold one while they wait, and it must mean the same caller after the wiring changes.
- **The store** (`systems/theo/adapters/store`, crate `theo_store`) keeps one row per part in one SQLite file. After each message it writes only the parts that ran, in one transaction. The file is readable by its owner only (it holds password hashes and sign-in tokens).

What is checked:
- `check` now runs all of Theo's end-to-end tests twice, the second time with every part's state turned to bytes and back before every message. Broken on purpose (texts coming back empty), that second run failed, so it does bite.
- The store's own tests stop and start Theo from a real file in the middle of a reader's work: sign-ins survive, passwords still check, an answer the agent was still writing arrives after the start and is saved, costs and the free-question count are kept. 6 pass.
- Six tests of the bytes themselves (`shared/tests/stored.rs`): old bytes load after a field is added or removed, a change that cannot be loaded fails with a reason, damaged bytes fail and never panic.
- The self-test is 38 of 38: three new cheats (a part that does not say how its state is kept; a state that comes back different; the shared piece missing).

What a later version may change without losing kept state: add a field that can start empty, remove a field, add or reorder enum variants. Anything else (a rename, a removed variant, a changed type) refuses to load and says where; it needs a rewriting step written for that change. **No such step exists yet, and there is no tool for writing one.** A part renamed or moved leaves its state under the old path; the store reports it (`Loaded.unknown`) and the host must not start quietly.

Measured, and for David to know (run `cargo test -p theo_store --release -- --ignored --nocapture` in `adapters`):
- **Cost grows with what is kept.** Each part's state is written whole. With 2,000 saved conversations of about 2 KB each, one answer takes about 170 ms to deliver and keep, and 10 MB is on disk; with 250 it is about 17 ms. That is the price of the simple form. The remedy when it matters is a saver for the one or two large parts that writes a conversation at a time, not a change to the others.
- **`delivery` keeps as much as `record`.** In that run `conversations/answering/delivery` held 4.9 MB, the same as `conversations/saved/record`: it keeps every answer's pieces so a reader who missed some can have them again, and nothing in the run let it forget them (the chats were never closed). Whether it forgets in real use was not looked into. In memory this was already so; storage only made it visible.
- **The runtime's `trace` grows without end** (every message, formatted, in `System.trace`). A host that runs for days must clear it after each message. Not changed here.

Not done in storage: a host that uses the store (that is the web layer); copies of the file for safekeeping; a rewriting step for changes that cannot load.

**The library adapter (written overnight 2026-12-15, David asleep; he said to continue without asking).** `systems/theo/adapters/library`, crate `theo_library`: `IndexLibrary::open(data_folder)` implements `shared::Library` over `data/theology.db` and `data/catalog.json`. 21 tests pass (8 on pure rules, 13 against the real index, 6 of those through `System::deliver` at Theo's outer border). The agreed step is `a_browser_request_goes_in_and_a_real_passage_comes_out`: the reader lists the shelves, opens the Shorter Catechism's outline, opens its first question and is shown the real text, cited "WSC Q. 1". `pow.py check systems/theo` still passes and still needs no outside library.

Decisions made without David, each easy to undo:
- **Adapters are a workspace of their own** (`systems/theo/adapters/Cargo.toml`), not members of Theo's. Theo therefore still builds offline with nothing downloaded; only the adapters need `rusqlite` (with SQLite built in), `serde_json` and `regex`. `pow.py` does not build or test them: run `cargo test` in `systems/theo/adapters`.
- **`rusqlite`, not the `sqlite3` command**: the server has no such command.
- **The catalog comes along as `data/catalog.json`.** Licences, citation styles and shelves are not in the index; the original keeps them in `catalog.yaml`. `tool/library_data.py <theo folder>` copies the index and vectors and writes the parts of the catalog the adapter needs. It reads the original and changes nothing there.
- **Marks** come from the licence: `owner_only` = `serve_to_others: false`; `others_only` = the work has `alternative_to`; `not_for_models` = `answering_model` is not in `send_to`. A work the catalog does not know is marked owner-only and not for models.
- **Shelves are the catalog's categories** (`standards/confessions`), which is how the original lists the library; a work's `shelf` is its category. Searching within a shelf takes either a category or a top-level shelf (`standards`).
- **A long passage is cut into parts of about 1,500 words between paragraphs.** The original pages differently (not looked into). A search hit's `part` is the part its matching piece falls in.
- **Where the matches are in an excerpt is counted in characters**, not bytes.
- **`written_on` hands over at most 12,000 characters of each section** (the section and everything under it). A dictionary entry on a person or place is capped at 6,000.
- **`understand` gives the first passage only** of a reference that names several ("John 3:16, 18"): `Reference` holds one range. It refuses a chapter the KJV does not have.
- Tests against real data skip themselves (and say so) when `data/` is absent, so a fresh clone passes.

**Checked against the original's own code**: the original's Python (run from a scratch copy of the snapshot, never in its own folder) and the adapter were given the same 2,639 inputs against the same index, and agree on every one: 95 typed references, the citation and the Sources line of 1,164 divisions (every 97th in the index), what is written on 18 passages, and the introductions, dictionary entries and sections of all 66 books. To repeat it: `systems/theo/adapters/library/examples/expect.py` and `compare.rs`.

Ported from the original rule for rule, with its own examples as tests: reading a reference as authors write it and as people type it (`bible.py`), the four citation styles and Sources lines (`cite.py`), what is written on a passage, book introductions, dictionary entries and JFB's sections (`passages.py`).

Known gaps in the adapter:
- **Search is by words only.** Search by meaning needs the query turned into a vector by the `bge-small-en-v1.5` model, which nothing here can run yet. The vectors are in `data/vectors/` for when something can. The flag `search` returns is therefore always "exact words".
- **A search that is a Bible reference** is not specially handled in the library (the original first lists what is written on the passage). The `search` part sends such a search to the reader instead.
- People, places and events are loose text, as the types are. `NameRecord.name` is the library's id (`abraham_58`); a lookup also takes the plain name and then means whoever of that name is named most.
- A period's events are taken to be those of the same kind (`bible` or `church`) between its years. Not checked against the original.
- The verses a modern Bible leaves out (shown from the KJV with a note in the original) are not handled.
- The verses a modern Bible leaves out and a search that is a reference were not compared with the original; nor was search ranking (the query and its weights are the original's).

Things noticed in the real data, for step 4:
- Only three works are kept to the owner on this server (`wcf`, `wsc`, `wlc`: modern editions), each with a 1647 stand-in. Grudem and the 2024 Bavinck, which the original's notes mention, are not in this index.
- 137 works, 12 Bibles, 3,068 people, 1,342 places (with coordinates, a confidence score and alternative sites), 597 events (with disputed dates as proposals).
- A family tree needs each relative's kind (parent, spouse, sibling, half) and the references that state it; the index has both, and `NameRecord.related` carries only names.

**On the server.** `/etc/remote/keep-awake` was created on 2026-12-15 at David's word so the overnight work was not cut short, and removed the same day. Two things stop this server: its own idle check (45 quiet minutes; keep-awake turns that off) and an alarm in AWS (3 hours under 2% CPU; nothing on the server turns that off). So commit before going quiet.

**Picking this up on another machine.** David may continue on a dev server by pulling the repo.
- Everything in the project is in git: the tool, rules, this note, all of Theo's design, code and tests, the generated diagram page, and the snapshot in `repos/theo/`. Only build output (`target/`) and Python caches are left out, and both are rebuilt.
- It needs Rust 1.85 or later (2024 edition; developed with 1.98) and Python 3.11 or later (`tomllib`; developed with 3.15), and nothing else. `README.md` has the two commands that prove a fresh clone works.
- **Paths in this note are from David's Mac** (`/Users/david/code/last`, `/Users/david/code/theology`). On another machine, ask David where the project and the original Theo are, and do not assume.
- **The real library is not in this repo.** The 2.3 GB index is in the original Theo's `data/` folder. The library adapter needs it, so on a machine without it that step cannot be tested against real data. Ask David whether the index is on that machine, and where.
- This conversation and its session memory do not travel. Nothing was saved to session memory (this session was not allowed to write there). This note is the whole handoff.
- The rule "never modify the original Theo" applies wherever it lives.

**Figures, and a paper (2026-12-15).** David intends to write a paper on `last`, with this repository as its example and the pictures in `figures/` to show the gain in understandability. New pictures of this kind go in `figures/`, with a line in `figures/README.md`, and are committed if small. `figures/make.sh` rebuilds them all. Two things the pictures made plain, both recorded in that README: flattened to its 25 parts the new design has 2 loops, not 0 (every *view* is a tree; the whole is not), and drawn with the outside it has 2 loops among seven groups against the original's 13. Look at a page before telling David it is ready: the first two attempts were wrong on screen though the numbers were right.

**How David works.** He reads the diagram (`systems/theo/generated/view.html`; click a box to open it) and plain text, not code. Ask before every commit and push; each yes covers that round only. Ask before spawning agents. He runs `caffeinate -s`, which only holds on mains power; the machine slept once mid-run.

Sections 9 to 11 below were written on 2026-12-13 and are out of date where they conflict with this section or with section 6.

### The original's addresses (2026-12-15)

The host's door now answers at the original Theo's addresses, in the shapes its pages read, so the original front end (its built `web/dist`, served with `--web`) runs on the new Theo. My own page and addresses are gone, except a small page for making the owner's account in a new Theo (`/api/setup`, which the original does not have: its owner is made from the command line). The door is `host/src/door.rs` (sign-in, chats, saved conversations), `door_library.rs` (library, Bible, study aids, feedback, costs), `door_admin.rs` (the owner's pages) and `http.rs` (requests, files, streams).

**Nobody has looked at the pages in a browser.** Every address below was called directly and its JSON compared by eye with the types in the original's `web/src/api.ts`. A page may still fail on a shape I misread. This is the first thing to check.

Checked: the host's test (real program, real library, stand-in for the AI) goes through setting up, sign-in, settings, two streamed answers in one chat, saved conversations, search of them, a shorter version, the library, a chapter, the owner's people and limits, a stop and start, deleting and signing out: 1 passes. By hand with the real AI: a question streamed in 62 pieces with six lookups, a follow-up, reconnecting part-way.

Answered as the original does:
- `/api/me`, `/api/login`, `/api/logout`, `PUT /api/prefs`, `/api/signup` (both), `/api/invitations` (make, look, accept).
- `/api/sessions` and under it `messages`, `deeper`, `refresh`, `interrupt`, `events?after=`: answers streamed as lines, a blank line every 15 seconds, the stream ended in-band.
- `/api/conversations` (list, one, delete, search), `/api/summarize`, `/api/export/{name}`.
- `/api/shelves`, `/api/bible/books`, `/api/bible/outline`, `/api/bible`, `/api/bible/find`, `/api/search` for a reference and for the Bible.
- `/api/feedback`, `/api/answer-feedback`, `/api/my-feedback`.
- `/api/admin/people` (and changing one, and a new password), `/api/admin/settings`, `/api/admin/signup`, `/api/admin/events`.

Answered roughly, because Theo's parts reply with plain lines (place, title, detail) where the pages expect more. Each needs a tighter reply type inside the diagram, not more code in the door:
- `/api/library`: no year, tradition or word count for a work, and an author's many works are not gathered into one entry.
- `/api/node/{id}`: no path to the passage, no neighbours; a whole work's outline has no word counts.
- `/api/search` in the library: no author, year or path for a hit, and nothing to find the sentence on the page by.
- `/api/glossary` and one term: no other names, groups or related terms, and no term is underlined in answers.
- `/api/commentary`: no author or kind (everything is called a commentary). `/api/chapter-names`: no counts, no kinds of place.
- `/api/summary`, `/api/explain`, `/api/intro`: the text arrives whole, not as it is written; a source is one line, not author, work and span.
- `/api/costs`: totals only, no figure for each day. `/api/admin/attention`: counts people waiting only; what the owner has already seen is not kept. `/api/public/featured`, `/api/public/mine`: listed, without counts of questions or views.
- A chat's settings under an answer show the setting's short name ("student"), not the Settings page's wording.
- The session in `/api/conversations` is the conversation's own name.

Not answered yet (the door says 501, "not in the new version yet"):
- People, places and events: `/api/names`, `/api/people`, `/api/person/...`, `/api/places`, `/api/place/...`, `/api/events`, `/api/event/...`, `/api/cited`. The parts exist (`NamesOp`); the pages want much more than they give.
- Public links: making one, taking one down, the preview, the page itself (`/pub/{key}`) and its pictures.
- The owner's `/api/admin/costs`, `/api/admin/now`, `/api/admin/answers`, `/api/admin/feedback`, `/api/admin/public`, `/api/admin/seen` (accepted, changes nothing).
- `/api/typical-times` answers with nothing.

Also still true: this machine only, plain HTTP; the data is not the original's (no accounts or conversations brought across).

### The agent, nearer the original's (2026-12-15)

- **The original's instructions can be given to the agent**: `--instructions FILE` (the original's `study/CLAUDE.md`, read in place, not copied here). After them the host adds a short note of its own (`st.rs`, `BRIDGE`): lookups are made with the one tool `st`, which commands this library has, and that the others the instructions name are not here. Without the option the agent has the host's short text as before.
- **Eight more lookups**, each from what the library adapter already gave: `cite`, `commentary`, `intros`, `term`, `people`, `person`, `place`, `event`. Fifteen in all.
- **Tried once, by hand, with the real AI**: "Does justification by faith alone make good works unnecessary?" answered in 14 seconds after 8 lookups (WCF 11.2 and 16.2, Hodge, Berkhof, Eph. 2:8-10), at 11 cents, with its sources linked. One answer is not a comparison with the original; the original's own test questions have not been run.
- **Still missing against the original**: search by meaning (the original's main search; ours is by words), `topic`, `near`, `cited`, `find`, `log-improvement`; the reader section (the fixed wording in the original's `study/reader.yaml` chosen by a reader's settings: the agent is told the setting's short name instead); the note on works a reader does not see and what stands in for them; the original's skill (`research-question`). `directing` gives the new lookups no label of their own (they show as a plain note).

### Bringing the real data across: waiting for David

The original's database of accounts and conversations is not on this server (its `data/` here holds the library only). Nothing can be brought across until a copy is here. How to bring it in is also a decision: parts take in state only through their messages, and a password's hash cannot be given to `accounts` by any message it has today.

## 1. What this project is

**Goal.** Make software that a person can understand without reading code. The person reads only a diagram of interacting parts, plus plain-language text attached to it. An agent writes all the code. David's words: "Can be Haskell written in Chinese for all I care... I only want to be able to reason about what it does based on the interaction graph."

**The properties wanted.**

- Every view is a small graph (about 5 or 6 things). Everything downstream is hidden inside the nodes. "Wherever you look, it looks simple."
- When two nodes both connect to a middle node, the reader may correctly conclude they are independent of each other given that node. The middle node is the mediator.
- No hidden channels. No shared mutable state.
- Every view should be a tree (no loops, ignoring arrow direction).

**The test of success is subjective and is David's.** "I am the only human here. So if it seems to simplify it for me, then we can claim success on the first test repo." Method: visualize an existing repo (it should look complicated), rewrite it under this system, visualize again (it should look simple at every level).

**Test repo.** Theo, David's own project: a web service for asking questions of a theological library. Back end only.

## 2. Hard constraints

- **Never modify `/Users/david/code/theology`** (the original Theo). David said "don't modify code in theo". Work from the read-only snapshot in `repos/theo/` (commit `473277e`). At the end of this session `git status --short | wc -l` in the original was still 6, as at the start.
- The project was private until 2026-12-14, when David named it "last" and asked for it to be pushed to a public GitHub repository (`dave31415/last`). The Theo snapshot in `repos/theo/` is included; Theo's own repository is already public, and its licence (proprietary, Dryfe Sands, LLC) travels with the snapshot. The viewer is local HTML.
- The folder was renamed from `pow` to `last` on 2026-12-14. The tool is still `tool/pow.py` and the manifest is still `pow.toml`.

## 3. The model, in brief

Full rules are in `RULES.md`. The essentials:

- A system is a **tree of components**. A **parent** is wiring only, with no code. A **leaf** is code.
- A leaf is a pure function: `step(state: State, msg: In) -> (State, Vec<Out>)`. The runtime holds each leaf's state between messages.
- Components affect each other only through **wires** between **ports**. Ports are `in`, `out`, `provides` (others send requests, I reply) or `requires` (I send requests, someone replies).
- All effects (database, clock, randomness, network, AI models) live **outside the root**. The whole system is a deterministic function: deliver one message, get the replies.
- Leaves are restricted Rust: `#![no_std]`, `#![forbid(unsafe_code)]`, `extern crate alloc;`, no statics, no std, no extern, and the only dependency is the `shared` crate.
- The **shared crate** holds message types and pure functions. It is not a wire, because it has no state.
- Each leaf has a **contract**: plain sentences, each backed by a named test in `tests/contract.rs`.
- Every component, port and wire carries plain-language text (`purpose`, `role`, `about`, `why`), and every message type has a glossary entry. The checker requires all of it. The viewer shows it on hover and click.
- Budgets: 6 children, 8 ports or bundles per border. Exceeding them is a warning, not an error.

**Terms** follow standard usage where one exists (port, provided and required, request and reply, contract, component, wire). `RULES.md` ends with a glossary mapping them to other names.

## 4. Where everything is

```
/Users/david/code/last
  STATUS.md                          this file
  RULES.md                           the rules an agent follows (keep this current)
  HierarchicalProgrammingStrategy.md David's original idea document
  PrototypePlan.md                   early plan (partly superseded by this file)
  DiagramFirstProgramming.pdf        early 8-page concepts document with figures

  tool/pow.py                        checker, code generator, viewer export
  tool/selftest.py                   checks the checker: examples pass, 29 cheats are rejected
  tool/analyze.py                    graph analysis of an existing Python codebase

  viewer/template.html               the single-file viewer
  viewer/extract_py.py               Python import graph extractor (for "before" views)
  viewer/build.py                    embeds a graph JSON into the template
  figures/                           pictures setting the original beside the new design; see figures/README.md
  figures/theo-original-by-package.html   Theo as it is: 116 files, 464 imports, 351 loops
  viewer/out/theo-analysis.json      table access and lump analysis of Theo

  examples/orders/                   small demo: request-reply ports, 4 leaves
  examples/numbering/                small demo: several callers on one port, bundles, reference data

  repos/theo/                        read-only snapshot of Theo (src, tests, docs)

  systems/theo/                      DESIGN of all of Theo: 20 leaf manifests under 6 parents, no code
  systems/readers/                   IMPLEMENTED: the accounts slice, 7 leaves in Rust
  systems/accounts/                  the earlier design-only version of readers (superseded; safe to delete)
```

Inside a system directory:

```
pow.toml            name, budgets, [reference] data
glossary.toml       [types] one entry per message type; [terms] other words
shared/src/*.rs     message types and pure functions (agent-written)
root/               the tree; every directory has component.toml; leaves also have src/ and tests/
acceptance/         ordinary Rust crate with end-to-end tests
generated/          written by the tool: the runtime crate and view.html
```

## 5. Commands

```
python3 tool/pow.py view <system>        structure check + viewer export (no Rust)
python3 tool/pow.py scaffold <system>    structure check, then generate ports.rs, Cargo files, and a
                                         stub lib.rs for any leaf without one; then leaves can be
                                         built one at a time with: cargo test --offline -p <crate>
python3 tool/pow.py check <system>       everything: structure, source rules, build, all tests, viewer
TMPDIR=<scratch> python3 tool/selftest.py
python3 tool/analyze.py repos/theo/src viewer/out/theo-before.json
open <system>/generated/view.html
```

Crate names are `c_` plus the path joined by double underscores, for example `c_membership__accounts`. Cargo runs with `--offline`. Only the `aarch64-apple-darwin` target is installed.

## 6. What is done

### Tooling

- Checker: manifest loading, file rules, wire rules, reachability, budgets, source rules (text-level bans), contract-has-test, glossary and explanation requirements.
- Generator: per-leaf `ports.rs` and `Cargo.toml`, a `system` crate with `RootIn`, `RootOut`, `System::deliver` and a message `trace`.
- Viewer: nested navigation, the opened component drawn as an orange frame with its ports as pills on the border, hover and click explanations, glossary, loop counts, bundles that expand on click, reference data shown on parts.
- Request-reply ports, port bundles, several callers on one port (`many = true`, with a `Caller` token the leaf hands back), reference data (declared and displayed only).
- Self-test: 31 of 31 checks pass (2 examples pass, 29 deliberate cheats are rejected).

### Analysis of Theo as it is

- 116 files, 18,139 lines, 464 import connections, 351 loops. At file level it is one lump of 109 files.
- The 20 most shared files account for about three-quarters of the loops. Most are data-plus-behaviour files (`theo.store`, `st.catalog`, `st.bible`, `st.index.query`, `st.index.database`) or pure definitions (`st.model`, `st.errors`, `st.paths`).
- Data ownership is already clean at package level: of 42 tables, 38 are read and written by one package. Exceptions: `users` is read by feedback, costs and public pages; `questions` is read by cost tracking.
- The library index tables are written only by the offline builder and read by everything else: reference data.

### The Theo sketch (`systems/theo`)

Four placeholder leaves, structure check passes, 0 loops, 8 pills on the root border:

- `readers`: who may use Theo and how much they have used. The middle of the star.
- `conversations`: the chats. Directs the outside AI agent, streams answers, keeps saved conversations.
- `bible_reader`: study aids written by a small AI model.
- `browsing`: looking around the library. Stands alone.

`conversations` asks `readers` for the allowance; `bible_reader` reports usage to `readers`. The library is declared as reference data.

### `conversations` one level down (2026-12-14, design only; David reviewed it: "Looks good")

In `systems/theo/root/conversations/`: a parent with five leaf manifests, no code. Structure check passes. A star around `saved`; `feedback` stands alone.

- `answering`: the open chats. The only part that talks to the agent and to `readers`. All of a question's sequencing is inside it (chat is theirs, one chat per conversation, answers at once, allowance, agent).
- `saved`: every finished conversation and whose it is. List, open, search, export, continue, delete.
- `public_links`: published snapshots. Gets words only from `saved`.
- `short_versions`: the Terse summaries. Asks the small model, checks citations, hands the result to `saved`.
- `feedback`: messages and notes on answers.

Decisions made in this design, each open to David's correction:

- The one `chat_requests` port became five, one per part. The root's `chat` bundle holds them.
- `saved` owns "whose conversation is whose" (in `readers`, `usage` has it now).
- `answering` owns the "answers at once" limit (in `readers`, `site` has it now).
- Idle chats are put to sleep whenever any request arrives carrying the time, so there is no clock port.
- The book queue is left out as a separate nightly program. `saved` can list the "Beyond your library" notes for it.
- Left outside: the rule for which commands the agent may run (with the agent's adapter), the HTML of a public page, and the answer usage log (diagnostic).
- `readers.study_usage` was renamed `writing_usage` and also takes the cost of short versions.
- `answering` and `saved` are too big for one leaf each and need a further level. Done next (below).

### `answering` and `saved` one level down (2026-12-14, design only; David reviewed it: "Looks fine")

Both are now parents. Structure check passes; every view has 0 loops.

`answering` is a chain of four leaves: `questions` → `chats` → `directing` → `delivery`.

- `questions`: the gate. Owns the answers-at-once limit, asks `readers` for the allowance, reports the cost, and runs the steps of answering again fresh.
- `chats`: the list of open chats. Whose each is, one answer per chat and per conversation, sleeping idle chats, letting go of a conversation.
- `directing`: the only part that talks to the agent. Turns its reports into pieces and the finished answer. Reads the library.
- `delivery`: numbers the pieces, sends them, and re-sends missed ones.

`saved` is a star of three leaves around `record`.

- `record`: the conversations and whose each is. Keeps finished answers and short versions; handles continue and delete with answering.
- `search` and `export`: remember nothing. Each asks `record` for the reader's words every time, so privacy is enforced in one place.

Decisions made, each open to David's correction:

- Border ports were split so that each goes to one part. `ask_requests` became `chat_requests` (open a chat), `ask_requests` (questions) and `missed_requests` (missed pieces). `saved_requests` became `saved_requests`, `search_requests` and `export_requests`. They sit in the existing bundles one level up.
- A bundle whose ports go to different children makes a loop in the view, so inside `answering` and `saved` the request ports are separate pills (7 and 8 pills).
- The root's `chat` bundle now holds 10 ports, over the budget of 8 (a warning). This is open question 4.
- "Begin a chat" is no longer an agent command: the first question starts the agent.
- `chats` passes the news that an answer ended on to `questions`. It adds only "the chat is now free", so it is close to a relay.
- `record.turns` has three callers (`search`, `export`, and `public_links` outside) and can now give all of a reader's conversations at once, for search.
- `search` gets every conversation of the reader in one message per search. Honest, but slow if taken literally; the alternative is a kept copy.

### `bible_reader` and `browsing` one level down (2026-12-14, design only; committed at David's word, not yet commented on)

Both are now parents. Structure check passes; every view has 0 loops. The whole sketch is 20 leaves under 6 parents.

`bible_reader` is a star of four study aids around `writing`.

- `chapter_summaries`, `verse_explanations`, `book_introductions`, `passage_finder`: each keeps what it has had written and its own daily limit. They do not connect to each other.
- `writing`: the only part that uses the small AI model. It reports the cost of every piece.

`browsing` is four leaves with no wires between them: `works`, `bible`, `names`, `search`. They share only the library, which is reference data. Only `search` remembers anything (search counts and the per-minute limit).

Decisions made, each open to David's correction:

- `study_requests` and `browse_requests` each became four ports, one per part, bundled at the root as `study` and `browse`.
- `writing` is close to a relay. It exists so that the four study aids do not each hold a wire to the model and a wire to `readers`, which would make loops, and so the cost is counted in one place.
- `browsing` is a group whose children share no wires. That is one of the honesty flags in section 8. It is kept because "browsing" is a noun used anyway and the parts really are independent.
- Search by meaning uses a small local model in the original. Here it counts as part of the library's index (fixed data and a pure function), so it has no port.
- The original streams a study aid as it is written. Here the reply comes whole.
- Leaves still cannot read reference data, and nearly all of `browsing` is reading the library. This is the largest undesigned piece (the library index's read side, about 3,000 lines in the original).

### Message types settled for all of Theo (2026-12-14)

`systems/theo/shared/src/` holds every message type the manifests name, one file per box: `conversation.rs` (chat, conversation, turn, finished answer), `outside.rs` (agent, small model, hasher), `answering.rs`, `saved.rs`, `links.rs`, `short_versions.rs`, `feedback.rs`, `bible_reader.rs`, `browsing.rs`, `readers.rs`. `lib.rs` has `Reader`, `Reply` and an `Answer` enum with one variant per box, so parts written at the same time do not edit the same enum.

`pow.py scaffold systems/theo` has been run: every leaf has a generated `ports.rs` and a stub `lib.rs`, and `cargo build --workspace --offline` succeeds. `pow.py check` will refuse the stubs until each is written.

Choices made in the types:

- A conversation takes the name of the chat that began it. Answering names it, not the agent.
- Money is in millionths of a dollar and time taken in milliseconds, so every type can be compared exactly.
- The agent's reports are five kinds: words as written, a finished passage of its own words, a lookup begun, a lookup done, finished.
- `browsing`'s replies are loose (text and lists) until reading reference data is designed.
- `readers.rs` is placeholders. The real types are in `systems/readers/shared`; the two systems are not joined yet.

Leaves that can be written now, because they do not read the library: `questions`, `chats`, `delivery`, `record`, `search`, `export`, `feedback`, `short_versions`, `writing`. The other eleven read the library and wait on that design.

### Nine parts of Theo written by nine agents in parallel (2026-12-14)

David asked for all nine parts that do not read the library to be written at once, one agent each, with the coordinator resolving anything that crossed parts. The common brief is `systems/theo/WRITING_PARTS.md`.

Result: all nine written, 54 tests pass, and `pow.py check systems/theo` reports no error about any of them. The check as a whole still fails (52 errors), all of them about the eleven parts not yet written.

| Part | Rust lines | Tests |
|---|---|---|
| `answering/questions` | 196 | 7 |
| `answering/chats` | 210 | 6 |
| `answering/delivery` | 73 | 4 |
| `saved/record` | 221 | 7 |
| `saved/search` | 243 | 10 |
| `saved/export` | 353 (66 + 287 layout) | 6 |
| `feedback` | 138 | 6 |
| `short_versions` | 138 | 5 |
| `bible_reader/writing` | 54 | 3 |

How it went:

- Each agent took one to three minutes. No agent touched anything outside its own folder. None needed another agent's code.
- No wire or port had to change. Three shared types did, all changed by the coordinator afterwards:
  - `PutOp::Ask` gained `step`, so "restoring 1 of 3" can reach `directing`. `questions` fills it and `chats` passes it on.
  - The feedback types were guesses and were missing what the original keeps (a 1 to 5 rating, the kind of message, the answer a message is about, the username, notes on one answer). They were widened and the feedback agent was sent back in to update its part.
  - `FinishedAnswer.question` now says that for a go-deeper answer it is the original question.
- One real gap between two parts was found only by reading both reports together: during a fresh answer, between two restoring questions, `chats` sees the new chat as idle, so a reader could slip a question in. `questions` now refuses anything new for a chat it has an answer or sequence under way in, and has a test for it.

What the agents said about the design, worth acting on:

- `writing` is "a relay plus one small join" (its agent's words). Its only real content is joining who-and-what from the request with the cost from the result, about ten lines. It is kept because "cost counted in one place" is testable only if it exists.
- `export` does not fit in a leaf: 353 lines. The bulk is laying out text (links, the Sources section, headings, file name, dates). It should become a parent, or the pure layout helpers should move to the shared crate.
- `search` (243 lines) is over the aim for the same reason: matching and snippets in plain Rust.
- `questions` relies on exactly one `AnswerEnded` per accepted question. If `directing` ever fails to send one, a slot is lost for good; there is no timeout. This is a duty on `directing` when it is written.
- A fresh answer that stops early is silent to the reader. `questions` cannot speak to the browser after its reply. `directing` should produce the "Stopped before the answer was refreshed." piece.
- `record` drops `ShortVersion.unknown_citations`, because `Turn` has no place for it.
- `delivery` is never told that a chat closed, so a closed chat's pieces stay fetchable by their reader for up to half a day.
- `short_versions` took its three audience lines from the original repository's `study/reader.yaml`, which is not in the snapshot. It read the file and changed nothing there.
- Order of refusals differs from the original: here the limits are checked before "no such chat", so a reader with no questions left who asks in someone else's chat is told about the limit.

Left out on purpose: the feedback triage file for developers, the owner's "needs attention" count, stemming and relevance ranking in conversation search, and the structured print page for export (it returns the same text with a `.pdf` name).

### A part can now read reference data (2026-12-14)

- The tool: a leaf that lists reference data under `reads` is handed it, read-only, as an extra argument to `step`. What can be looked up is a trait in the shared crate named after it. The generated `System::new` takes the real thing from outside. The checker refuses a `step` that takes what the manifest does not name or omits what it names, a trait method that takes `&mut self`, and reference data with no trait. Four new cheats in the self-test: 35 of 35.
- `examples/numbering` now really reads its letterhead (both document makers print it).
- Theo: `systems/theo/shared/src/library.rs` defines `Library`, about 25 lookups in four groups (the books, Scripture, people-places-events, search), each with a default that finds nothing so a test supplies only what it needs. (`Sight`, which told a lookup whose eyes it was for, was removed on 2026-12-14; see "The library finds, the parts decide".) The eleven stubs that read the library have the new signature; the workspace builds and the 54 tests still pass.

The decision inside this, for David to judge: **the index and the code that queries it are outside the system, behind the trait.** Searching by meaning, finding what is written on a passage and reading a reference forgivingly are about 3,000 lines in the original. Here they are lookups in fixed data, so by the model's own rule they are not parts and have no wires. The consequence is that `browsing`'s four parts will be thin: mostly "ask the library, apply the copyright rule, reply". The diagram will then say truthfully that browsing is the library speaking, but a large body of code sits where the diagram does not look. The people, places and events records are loose (ready-made text) for now.

### The written parts verified together (2026-12-14)

David asked that the nine parts be shown to work together before more are written. Done, in this order:

1. **The tool can run one group on its own.** `groups = [...]` in `pow.toml` makes a crate per listed parent, with that parent's border as the outside. Tests in `acceptance/tests/` drive it and play whatever lies beyond. Until now only single leaves and the whole system could be run.
2. **`saved` as a group**: 8 tests through its real wiring, all passing on the first run.
3. **`directing` written** (by the coordinator, alone): 191 lines plus 193 of pure text helpers (plain labels for lookups, which passages were read, linking sources), 11 tests. It ends every answer exactly once, including one a second question would otherwise overwrite; it shows a restoring question only as a note; and it tells the reader when a restore is stopped or fails. Those were the duties the other agents had put on it.
4. **`answering` as a group**: 8 tests. A question goes from the browser through the allowance, to the agent, back as numbered pieces, out to be kept, and is counted once. Also: refusal by readers, privacy of a chat and its pieces, answers at once, stop, a fresh answer with its restoring steps, continue and let go, and idle sleep.
5. **`conversations` as a group**: 7 tests. An answer asked in a chat is then listed, opened, searched and exported from saved; go deeper is folded in; a saved conversation is continued; delete waits for the answer and has the agent forget; a short version is written, counted and kept; a fresh answer saves the new conversation whole.

Totals: 88 tests pass (65 on single parts, 23 on groups). The self-test is 35 of 35.

What this found: nothing wrong in the parts. Every group test passed as soon as it compiled; the one failure was a wrong expectation in a test. The two fixes made earlier from reading the agents' reports (the `step` field, and the gap during a fresh answer) are both exercised here and hold.

What it does not cover: `public_links` (a stub; the group tests go round it), anything that reads the library for real (the tests use an empty library, except `directing`'s own), `readers` (played by the test), and the adapters outside (agent, small model).

`directing` is over the size aim, like `export` and `search`, and for the same reason: text handling. Three parts now carry about 700 lines of pure text functions between them. They belong in the shared crate or in a split.

### Second parallel run: the other nine parts (2026-12-14)

Nine agents, one part each, all finished in under five minutes. Every part passed its own tests first time and the workspace built with no changes by the coordinator. Nineteen of twenty parts are now written; the twentieth is the `readers` placeholder, which is to be replaced by joining `systems/readers`.

| part | lines | tests |
|---|---|---|
| conversations/public_links | 231 + 181 (pictures) | 8 |
| bible_reader/chapter_summaries | 193 | 7 |
| bible_reader/verse_explanations | 196 | 7 |
| bible_reader/book_introductions | 186 + 167 (check) + 39 (prompt) | 7 |
| bible_reader/passage_finder | 121 | 3 |
| browsing/works | 112 | 5 |
| browsing/bible | 101 | 5 |
| browsing/names | 128 | 7 |
| browsing/search | 117 | 7 |

Then tested through real wiring: `bible_reader` as a group (5 tests: one writing shared by two readers, three study aids in flight at once each getting its own answer back, usage counted once per reader, a failure keeps and charges nothing), and a public page taken through saved and deletion in the `conversations` group. All passed first time. Totals: 150 tests, 29 of them on groups. `check` fails only on the `readers` placeholder (3 errors).

What the agents found, not yet acted on:

- **Three of the four browsing parts say they do not earn their place.** `works`, `bible` and `names` each report that 75 to 90 percent of the part passes a lookup straight through, and that their contract clauses are really promises about the library, which is outside the diagram. Each suggests either merging them into one part or moving real decisions in (the library returns everything marked, and the part does the withholding). `search` does earn its place (limit, counts, forgetting).
- **The loose reply types are too loose for a browser.** `BrowseAnswer::Text`/`Lines`, `NameRecord` and `LinkAnswer::Picture(String)` cannot carry a chapter (highlight, previous and next), a map (coordinates), a family tree (relations) or a timeline (years, periods). Every browsing agent listed the shape it needs. This is the largest piece of type work left.
- **Owner-only works leak through kept study aids.** A summary or explanation the owner sets writing is drawn from works only the owner sees, then kept and shown to everyone. The original does the same. `chapter_summaries` uses `Sight::of(owner)`; `verse_explanations` uses `for_model: true`. They should agree, and David should say whether the leak is intended.
- **Departures from the original that follow the coordinator's notes:** the owner is exempt from the passage finder's daily limit (the original counts everyone); a search that is a Bible reference is not counted; all four bible lookups read references forgivingly.
- **Missing from the types:** a kind on `WrittenOn` (commentary, sermon, introduction, section), so explanations may include sermons where the original used commentary only; the Bible's code (parts have only the settings label); a time on `WritingResult`; "search for these words anyway" on a library search; "just this one answer" and per-conversation listing on public links; multi-range references ("John 3:16, 18").
- **Public link keys** are 32 hex characters, against the original's 8 easy ones, so old links would not carry over.
- **Over the size aim:** `public_links` (412 in two files) and `book_introductions` (392 in three), again for text handling.

### The library finds, the parts decide (2026-12-14)

David agreed three changes after the second run. All done; 138 tests pass, `check` fails only on the `readers` placeholder.

1. **No lookup is told who is asking.** `Sight` is gone from the `Library` trait. Everything that comes from a work carries `Marks { owner_only, others_only, not_for_models }` (`others_only` is a free text that stands in for the owner's copy of a work in copyright, shown to everyone but the owner). `Marks::shown_to(reader)` and `Marks::for_everyone_through_a_model()` are the two questions a part asks. `WrittenOn` gained `kind` (commentary, sermon, introduction, dictionary, section), `PassageText` and `SearchHit` gained `work`, and `NameRecord` gained `entries` (what each work says, marked). `search` takes the works to pass over.
2. **`works`, `bible` and `names` are merged into `browsing/reading`** (327 lines in four files; 4 contract tests). One small type in it, `Seen`, is the only place that decides what a reader is shown. Its tests use a library that hands back everything, including one passage marked free by mistake, and show the reader still gets nothing from a hidden work. `browsing` now has two children: `reading` and `search`.
3. **Kept study aids no longer leak owner-only works.** Chapter summaries, verse explanations and book introductions are written only from works every reader may see and a model may be given, whoever asks. Summaries and explanations use commentary only, not sermons. Each has a contract clause and test for it.

Twenty parts became eighteen. Seventeen are written; the eighteenth is the `readers` placeholder.

Still loose: `BrowseAnswer::Text`/`Lines` and `LinkAnswer::Picture(String)`. These are to be tightened from what a real browser needs, after a real library adapter exists.

### `readers` joined into Theo: every part is now written (2026-12-14)

`pow.py check systems/theo` now **passes** for the first time: structure, source rules, build and tests. 25 leaves, 8 parents, 197 tests (38 of them on groups or the whole system).

- The four parts of `systems/readers` (membership with its four leaves, site, usage, log) were copied into `systems/theo/root/readers/`, with their tests. Their types went into Theo's shared crate (`people.rs`, `readers.rs`, `readers_text.rs`).
- **`usage` gained the port conversations needed**: `allowance` (may this reader ask; this reader asked, and it cost this). The refusal sentences are the original's. It passes each answer's cost on as a `QuestionCost`.
- **`costs` is new** (67 lines, 3 tests): the one place money is added up. It hears answer costs from usage and small-model costs from conversations and the Bible reader, and gives the owner totals by reader and by kind (answers, short versions, study aids). An answer with no price is counted as unpriced, not free.
- Theo's border has readers' seven request ports and `cost_requests` in place of the two placeholder ports.
- `acceptance/tests/readers.rs` is the readers flow test, run as a group, plus one test of allowance and costs. `acceptance/tests/theo.rs` drives the whole of Theo from its outer border: an owner and a trial reader are made and sign in; the reader asks, is answered, is saved, runs out and is refused in readers' words; has a short version and a chapter summary written; the owner sees all three costs; approval lets her ask again. It passed the first time it compiled.

Loose ends from the join:

- **Two reply types.** Requests to readers are answered with `PeopleReply` (carrying `PeopleAnswer`); everything else with `Reply`. This was the cheap way to bring the parts in unchanged. One reply type is still the convention; unify when convenient.
- **`systems/readers` still exists** as a separate system and is now a copy. Delete it, or keep it as an example, but do not develop both.
- **Leftovers in `usage`** from when it stood alone: the outside can still count a question directly (`UseQuestion`) and record whose chat is whose (`RecordChat`). In Theo, conversations does both. Remove them.
- Readers' requests carry no `Reader`: the web layer is trusted to have checked who is asking. Elsewhere in Theo a request carries the reader and the part checks the owner. Worth making consistent.

### `readers` implemented (`systems/readers`)

`pow.py check systems/readers` passes. 57 tests pass, 9 of them end-to-end. 39 contract clauses, each with a test.

| Part | Rust lines | What it does |
|---|---|---|
| `site` | 79 | Site address and three general limits |
| `log` | 53 | Sign-ups and sign-in problems |
| `usage` | 146 | Question counts, allowances, the two question limits, whose chat is whose, admin people list |
| `membership/accounts` | 212 | Account records; talks to the outside hasher; announces every change |
| `membership/sessions` | 94 | Sign-in tokens |
| `membership/joining` | 131 | Invitations and sign-up; asks `accounts` to make the account |
| `membership/preferences` | 66 | Saved answer settings |
| `shared` | 669 | Types, SHA-256, password rules, sign-up answer matching, code generation from random bytes |

Top level is a tree: `membership` → `usage`, with `site` and `log` standing alone. Inside `membership` it is a star around `accounts`.

## 7. Conventions used in the `readers` code

Follow these when writing more parts.

- **Every outside request carries `id` and `now`.** `id` is repeated in the reply so the two can be matched. `now` is seconds, stamped outside. No part reads a clock.
- **Requests that need randomness carry `random: Vec<u8>`**, made outside. Shared helpers turn bytes into tokens and codes.
- **One `Reply { id, result: Result<Answer, String> }`** for all outside requests. `Answer` is one enum in `shared/src/lib.rs` with a variant per kind of result. The `Err` text is what the person is shown, and matches the original Python wording.
- **Announcements instead of lookups.** `accounts` sends an `AccountEvent` (a full copy of the account) on every change. `usage`, `sessions` and `preferences` keep what they need from it. Nobody asks `accounts` for an account.
- **A request that must wait** (for the hasher, or for `accounts`) is kept in a `waiting` map in the leaf's state, keyed by the leaf's own counter, and finished when the reply arrives. This is about 20 lines per leaf.
- **Each part owns its settings.** `usage` owns the two question limits; `joining` owns the sign-up question and answer; `site` keeps only what belongs to no single part.
- **Test helpers on a leaf** that expose state for a contract test (`stored_hashes`, `keeps_token`, `keeps_code`) are `pub fn` in `lib.rs`.
- Contract tests drive `step` directly. Acceptance tests drive `System::deliver` and play the outside (time, random bytes, hasher).

## 8. What we learned

**About the design approach**

1. A tree at every level is always achievable. The question is never "can it be a tree" but "is the tree honest". Complexity can hide in five places: a relay-only hub, ports that bundle many operations, kept copies of data, sequencing pushed outside the root, and large leaves.
2. The moves that produce a tree: request-reply ports (so no shared reply port), one owner per body of data, announcements instead of lookups, grouping neighbours into a box with a real concept, coordinators for sequencing.
3. A grouping is real only if its `role` can be stated without listing its contents. "street_address:hashing:bible_verse" is the counter-example David gave. Signs of a real group: a noun you would use anyway, parts inside that talk to each other, ports simpler than the sum of its parts' ports.
4. Reduce a hub's ports by grouping what is outside it, not by splitting its inside (David's correction).
5. Files do two jobs: storing data and producing deliverables. Separating them dissolves most shared-file coupling. Read-only data and pure functions cannot carry influence, so they are not connections.
6. The database is not a box in the diagram. Each part holds its own state as a value; saving it is the runtime's job (orthogonal persistence). A "data platform" hub is right only if its ports are specific and its inside has owners; a generic read/write hub is the shared database again.
7. Logging: diagnostic logs are write-only and leave the diagram (the runtime's message trace covers most of it). A record that is read back is a real part.
8. Sharing one part among several callers is still a tree (a star). Sharing one outside service through one root port makes a loop in the view, which is truthful if the service has memory.
9. Divide and conquer works because each view is checked independently. It is not dynamic programming: the best design for a slice may not be part of the best whole. So design top-down, implement bottom-up. The top-level sketch showed that accounts needed to widen into `readers`.

**About the tooling**

10. Graph algorithms can propose and score groupings (community detection, partitioning, block-cut tree, dominators, tree decomposition; prior art: Bunch, Service Cutter, Mono2Micro). They optimize counts and cannot judge whether a group is a concept, so they pair with an agent's judgment. Only measuring is built; searching is not.
11. Honesty checks worth adding: operations per port, relay-only leaves, groups whose children share no wires, visible marks for kept copies.

**About the implementation**

12. The `readers` design needed no wire or port changes while being written.
13. Comparing pure rules against the original Python on sample inputs caught a wrong test of mine. Do this for every ported rule.
14. The explanatory text and the glossary are cheap to write alongside the design and are what makes the viewer readable.

**Prior art**, for orientation: functional core and imperative shell, ports and adapters, architecture description languages, the actor model, bounded contexts, capability-based design, orthogonal persistence and durable execution, event sourcing, model-driven engineering (which failed in general use because people had to draw everything and the discipline was too costly for human programmers; an agent removes the second obstacle).

## 9. What is not done

**In `readers`**

- The original `tests/test_accounts.py` (39 tests) was not ported test by test. New tests were written against the contract clauses. Unexamined behaviour could differ.
- The sketch's additions are missing: a `costs` part, a `chat_allowance` provided port for `conversations`, and a `study_usage` in port for `bible_reader`.
- Three study limits (lookups, explanations, summaries a day) were removed from `site`, following the sketch's decision that the Bible reader keeps its own.
- Sign-in takes two outside requests (check the password, then start a session). That sequencing lives outside the root.

**In the tool**

- No persistence. State is in memory only. Options discussed: save each state whole, save and replay messages, or a hand-written adapter per part.
- No host. Nothing connects a system to a web server, clock, Argon2 or an AI model. Tests play the outside.
- No view of the outside (which adapter serves each root port, how each state is stored).
- No built-in diagnostics outlet for leaves.
- No write-scope hook, no wasm import check, no trace view in the viewer.
- No grouping search, no function-level graph, no honesty flags.
- `analyze.py` reads SQL by pattern-matching and works per file. It reported `chunks` as having two writers; that is two different tables with one name.

**In Theo**

- About 4% is rewritten (740 of roughly 18,000 lines). `conversations`, `bible_reader` and `browsing` are placeholders. The web routes (about 2,070 lines, where sequencing lives), the AI gateway and the library index's read side are not designed. The offline library builder and command-line tools are left out as separate programs.

## 10. Open questions

1. **Where does sequencing live?** Who the reader is gets decided outside, and multi-step flows (sign in; sign up then log then check a limit) are sequenced by the host. The alternative is coordinators inside the tree. This is the main risk to the diagram telling the whole truth.
2. **Will `conversations` decompose naturally?** It directs an outside agent and streams events. It is the hard case and the real test of generality.
3. **Does David find the result simpler?** Only `readers` can be judged so far.
4. **Is the port budget right for the outermost border?** A whole application's border is wide; bundles handle the drawing, but each bundle still needs a real concept.
5. **Names decided, not yet applied (2026-12-15).** David: "Let's go with that for now": `readers` → `users`, `bible_reader` → `ai_study_aids`, `browsing` → `library_browsing`, then `conversations/answering` → `conversations/ai_answering` (it is the only place the big AI agent is reached) and `conversations/short_versions` → `conversations/ai_short_versions`. Also `readers/membership` → `users/account_management` ("membership" suggests clubs and subscriptions; this is who each person is and how they get in). The leaf `accounts` inside it → `identity_and_access`: it holds who a person is (id, username, name, password hash, when made) and what they may do (role, approved, disabled, abroad, their own question limit), the facts the owner sets and the other parts are told; a person's own choices (`preferences`) and what they have done (`usage`) are outside it. Two fields blur that line and may move: `last_seen` (activity, reported by the sign-ins; nearer `usage`) and `own_limit` (overrides the default limits that `usage` owns, so question limits live in two places). David: longer names are fine when they say more. `preferences` → `answer_preferences`: it keeps only two packets of settings (`answer`, `profile`; who answers are for, tradition, lens, Bible version, favoured shelves) that shape what the AI agent is told, and never reads them; display settings stay in the browser, and what the owner sets about a person is in `identity_and_access`. Its sibling `sessions` → `active_sign_ins`: it keeps only the sign-ins still in force (a token's hash, whose, when it expires), no history and nothing about the device, and holds none of what "session" often means (open chats are in `ai_answering/chats`, settings in `preferences`). (`users/accounts`, with the leaf renamed `account_records`, was considered first; David chose `account_management` because `accounts` is used one level down.) The pattern, agreed: a branch or part that uses AI starts with `ai_`, so the names show every place AI is used. The prefix goes on the highest branch whose job is AI, not again on the parts inside (so `ai_answering/directing`, `ai_study_aids/writing`). Nothing is renamed yet; when it is, the reasons below hold, and so does the order (after the two finished branches are merged). The discussion that led there: David asked whether `readers` means the people or programs that read. It means the people, but the name reads like a program and sits beside `bible_reader` (a feature) and `browsing/reading` (a part that reads the library). `users` is plain, clashes with nothing in the tree, and is the original Theo's own word, which helps the comparison. If it is done, do it after the two finished branches are merged: the rename touches every wire, crate name (`c_readers__…`), adapter and test that names `readers`, and the owner's pages branch edits `readers` itself.
   `readers/site` (found 2026-12-15 while naming it; nothing changed). It keeps the site's address (the door reads it to build full links; this works), two sign-up limits and "answers at once". **The sign-up limits are checked nowhere:** `joining` lets everyone sign up, though the original enforced both (`routes/auth.py`). **"Answers at once" set on the admin page has no effect:** the door saves it in `site`, but the limit enforced is `answering/questions`'s own copy, and nothing sends `SetAnswersAtOnce` except tests. Found by reading, not by running. Proposed: the sign-up limits move to `joining` and "answers at once" stays only in `answering/questions` (a setting lives where it is used); `site` then holds only the address and is named `site_address`. If it stays as it is, `site_settings`. **Left for now (David), to take up when we are back in the code;** `site` keeps its name until then. What it holds: one list of named text values; in use, `site_url` (read by the door) and the three limits, which nothing in the tree reads; it talks only to the outside.
   Related, also only discussed: `bible_reader` does not show the Bible (`browsing/reading` does). It holds only the AI study aids shown on the original's Bible reader screen (passage finder, chapter summaries, verse explanations, book introductions, and `writing`, which they share). It is named after the screen, not what it does; `study_aids` would say what it does.
   David suggested `AI_bible_agent` and `static_book_browsing`, to show that one uses AI and the other does not. Against "agent": "the AI agent" already means the outside agent that only `conversations/answering` reaches; the study aids each make one call to a small model. Against "static": it usually means fixed files on the web, and the library is more than books. Candidates: `ai_study_aids` (or `study_aids`) and `library_browsing` (or `looking_up`). Not `library`, the reference data both read. Names stay lowercase (they become crate names).

## 11. Suggested next steps

Agreed direction: design top-down, implement bottom-up, parallelize the leaf writing.

1. Done 2026-12-14: `conversations` designed one level down, as manifests only (see section 6).
2. Done 2026-12-14: `answering` and `saved` designed one level down. David reviews them in the viewer.
3. Done 2026-12-14: `bible_reader` and `browsing` designed one level down. David reviews them in the viewer.
4. Done 2026-12-14: message types settled, one file per box, and every leaf scaffolded.
5. Done 2026-12-14 for the nine parts that do not read the library. Done 2026-12-14: a part can read reference data, and Theo's `Library` is defined. The other eleven parts can now be written (`readers` is the exception: it is built separately and still needs joining).
6. Add the missing pieces to `readers` (costs and the two neighbour ports).
7. Then persistence and a host, so that something runs outside tests.

Smaller items that can be done at any point: delete `systems/accounts/`; add the honesty flags; show table access and hidden connections in the "before" view; a "what it remembers" sentence per leaf.

**Backlog: finish the rename from pow to last** (noted 2026-12-15). The project is called last, but the tool is still `tool/pow.py` (its help text, error messages, the `POW-STUB` marker and the `GENERATED by pow` header in 111 generated files), the manifest is still `pow.toml` in all five systems, `tool/selftest.py` and `viewer/all_modules.py` depend on the name, and `RULES.md` (its title too), `README.md`, `STATUS.md`, `systems/theo/WRITING_PARTS.md`, `figures/make.sh` and `PersistenceIdea.md` give the old commands. Do it together with the decided part names (open question 5), after the unmerged branches are in: they edit `systems/theo/pow.toml`.
