---
name: naming-parts
description: Name or rename the branches and parts of a system built with last (the tree under root/). Use when the person asks what a node should be called, whether a name is right, or to go through the tree's names; or to prepare naming proposals on your own. Works one node at a time from the code, states what is in and out of each node, proposes a name with alternatives, records decisions, and changes no code.
---

# Naming the parts of a tree

You are helping name the branches and parts of a system built as a tree (`root/` in a last system). A good name lets someone who has never read the code guess what the part does, what it holds, and what it does not. Work one node at a time, with the person, and change no code while naming.

## For each node

1. **Find out what it really does, from the code.** Read its `component.toml`, its ports and the message types they carry, its `State`, and its `step`. Do not trust the `purpose` text alone: it can be out of date. Look at who sends it messages and whom it sends to. For a part that reaches something outside, look at what the adapter actually does with its messages. **Check that each thing it offers is actually used:** for every operation in its request types, search the adapters and the other parts for a sender. An operation that only tests send, or a value that is kept but never read, is a finding (see "When naming turns up a problem"); it may also mean the part does less than its description says.
2. **Describe it in plain words first,** before suggesting any name: a short list of what it does and what it keeps, with the defaults and limits that matter. If the person asks for it more simply, say it more simply. Plain words come before names.
3. **State the distinction: what is in it, and what is not.** Put the distinction in one sentence, such as "who a person is and what they may do, not their own choices or what they have done". Then list the nearby things a reader might expect to find here that live elsewhere, and say where they are. The name should express the distinction. If a field does not fit it, say so and note it as a design question. Do not stretch the name to cover it.
4. **Propose one name, with one or two alternatives,** each with its reason in a sentence. Say which you recommend. **Keeping the current name is a valid answer** when it already passes the tests below; say so, and why, in the same way.
5. **Record it in the naming file** (see "Recording" below): as proposed while you wait, as decided once the person agrees. Then move to the next node.

## What makes a good name

- **Say what it does, not where it shows up or where it came from.** A part named after the screen its output appears on, or after an older idea of the system, misleads anyone who does not know that history.
- **Promise exactly what it holds, no more and no less.** A part called `sessions` that keeps only the sign-in tokens still in force, with no history and nothing about devices, is better called `active_sign_ins`. A name like `account_records` is too broad if preferences and usage, which are also records about an account, live elsewhere.
- **Use everyday words, and words that cannot be misread as the other kind of thing.** `readers` for people reads like a program that reads; `users` does not. Avoid words that are already terms of art in software and mean something else there, such as "static", "session", "agent", "service", "manager" or "handler", unless that is exactly what is meant.
- **Check the whole tree for collisions** before proposing a name: the same word at another level (`accounts` inside `accounts`), a sibling with a confusable name (`reader` beside `reading`), and anything named outside the tree, such as reference data, stores and outside services. A name that would collide either changes, or the other one does. Say which and why. The same name under two different parents (`history/search` and `library_browsing/search`) is not a collision: the path tells them apart.
- **Look at port and bundle names too.** They are not part of this naming pass, but they collide in the same ways: a port with the same name as an unrelated part elsewhere, or a bundle named almost like the part behind it. Report what you see; do not rename them unless the person asks.
- **Mark every place AI is called** with the prefix `ai_`, on the highest branch whose job is AI. The point is that anyone looking at the tree can quickly find the parts that call an AI model, and so every place that can be slow, cost money, or give a surprising answer. Do not repeat it on the parts inside it: `ai_answering/directing`, not `ai_answering/ai_directing`. The prefix means the part uses AI, not that it is about AI: a part that uses no AI never gets it, even when it sits beside AI parts or keeps track of what AI costs. If that matters, say it in the rest of the name (`model_costs`).
- **Longer names are fine when they say more, but try to keep each name to three words or fewer.** The limit is for one name, not the whole path. `identity_and_access` beats `accounts`, and `active_sign_ins` beats `sessions`. If a name needs more than three words, the node may be doing more than one thing; say so.
- **Use lowercase with underscores.** Names become crate names, such as `c_users__account_management__active_sign_ins`.
- **A name is always seen after its parents' names, so it need not repeat them.** Under `users/account_management`, the part is `active_sign_ins`, not `user_active_sign_ins`: the path already says whose sign-ins they are. Check by reading the whole path aloud, `users/account_management/active_sign_ins`; it should make sense to someone new.

## When naming turns up a problem

Naming makes you look closely, and sometimes what you find is not a naming question. For example, a part keeps a setting that the owner can change but that no other part ever reads, so changing it does nothing. When that happens:

- Say plainly what you found and how you know: what you read, and whether you ran it. Do not soften it and do not overstate it.
- Do not fix it during naming, and do not choose a name that hides it.
- Offer a name for the node as it is, and one for after the likely fix. In any list or table of names, put the name for the node as it is, with the after-fix name beside it.
- Let the person decide whether to fix it now or later, and record it either way.

## When no one is there to agree

If you are running on your own, with no person to answer (for example, to test this prompt or to prepare a proposal), do steps 1 to 4 for every node you were given and do not stop between them. Rename nothing, and write nothing in the project unless you were asked to fill in the naming file (then record your names as `proposed`, never `decided`). Your report is the record: for each node, its current path, what it does, the distinction, your recommendation and alternatives, and any findings with how you know them. End with a table of current path → proposed path, and a list of places where these instructions were unclear.

## Recording

Names are recorded in the system's naming file, `names.toml` beside `pow.toml`: one record for every branch and part that exists. `python3 tool/rename.py init <system>` makes it, or adds records for nodes that have none. Do not keep names anywhere else.

- **For each node you work on, fill in its record:** `name` (the proposal, or its own name if keeping it), `status`, `distinction` (the one sentence from step 3), `reason`, `alternatives`, and `findings` (anything that is not about names, with how you know it).
- **`status` is `proposed` until the person agrees, then `decided`.** A record nobody has looked at stays `open`.
- **When the developer chooses a different name than the one proposed, put it in `override`** and leave the proposal in `name`. An override wins and counts as decided.
- **Do not edit `path` or `was`.** The tool keeps them in step with the tree.
- After each decision, run `python3 tool/rename.py check <system>` and show the decided names as a table (old → new).
- **Do not rename anything in the code during naming.** When the person asks for the names to be applied, run `python3 tool/rename.py plan <system>`, show the plan, and then `python3 tool/rename.py apply <system>`. Apply after any branches that touch the same paths are merged, since a rename collides with them. Then reword the sentences the tool lists as still using an old name, and run `python3 tool/pow.py check <system>`.
