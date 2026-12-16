# Every address of the original Theo, and where the new one stands

Of the original's 91 addresses: **62 done** (28 compared with the original's own code run on the same data, 34 tested at the door), **25 rough**, **4 missing**.

This list is what a fair comparison with the original rests on. It is strict on purpose.

- The original is the live checkout's `src/theo` (`api.py` and `routes/*.py`, `llm/llmproxy.py`): 91 addresses.
- **done** means one of two things, and each line says which. *compared*: the original's own Python was run from a scratch copy on the same data and the answers set side by side. *tested*: a test of the host (`adapters/host/tests/*.rs`) calls the address over HTTP and checks the answer, which was written against the original's code. Tested is weaker than compared: it shows what was thought of.
- **rough** means it answers, but differs in a way that is known, or nothing at the door tests it. The line says which.
- **missing** means the door does not answer it.
- Nobody has yet looked at the pages in a browser against the new door. A shape misread from `web/src/api.ts` would not show here.
- Written 2026-12-16; brought up to date on 2026-12-17, when the five addresses a public page's pictures call and the agent's lookups and wording were merged. Each line marked "not tested at the door" was looked for again in the host's tests (`door.rs`, `door_owner.rs`, `library.rs`, `lookups.rs`, `names.rs`, `public.rs`, `aids.rs`, and later `chats.rs` for the chat, saved-conversation and export addresses).

What applies to many addresses at once, and is not repeated on each line:

- **Refusal from abroad is not built.** The original refuses sign-in, sign-up and invitations from outside the US (`theo.countries`) and shows the country in the owner's list. The new one has no table of countries.
- **Field lengths.** The original refuses over-long fields with a 422 (`max_length` on its request types). The new door has no such limits of its own; the parts cut or refuse some fields. The two were not set side by side.
- **A request that is not well formed** (a missing field, a wrong type) is a 422 with a list of problems in the original. The new door takes a missing field as empty, and the part then refuses or accepts it.
- **Status of a refusal.** The parts refuse in the original's sentences; the status that goes with each sentence is in `adapters/host/src/status.rs`, one line for each `HTTPException` of the original (404, 409, 429, 503, 403; otherwise 400). Only a part's refusal is looked up there; one the door words itself keeps its own status. A test checks that every line still begins a sentence some part says (two do not yet: the events wording above, and the daily limit on sign-ups).
- **Works a reader may not see** are withheld by the same rule everywhere (compared for the library's and the names' addresses).

## Signing in and the account (`routes/auth.py`)

| Address | Mark | Note |
|---|---|---|
| `PUT /api/prefs` | done | tested (`door.rs`): kept and given back by `/api/me`. |
| `GET /api/me` | rough | Tested. The original also renews the cookie on each call; the new one sets it only at sign-in. |
| `POST /api/login` | rough | Tested: the wording, the cookie, and the stop after ten failures in fifteen minutes (`aids.rs`). No refusal from abroad; the owner's list does not say "wrong password" or "no such account". |
| `POST /api/logout` | done | tested (`door.rs`). |
| `GET /api/signup` | rough | Not tested at the door. |
| `POST /api/signup` | rough | Tested once (`door_owner.rs`). The limits on new accounts in a day (from one address, and in all: 429) are not enforced, though the owner can set them; the reason kept for the owner is the refusal's own sentence, not the original's short one. |
| `GET /api/invitations/{code}` | rough | Tested: a good code, an unknown one (404, counted and listed for the owner). No refusal from abroad. |
| `POST /api/invitations/{code}` | rough | A good code is taken in two tests on the way to something else (`library.rs`, `names.rs`: 200, and the new reader is then signed in), and a bad code counts as a failed try (`aids.rs`). The reply itself, a code used twice and an expired one are not tested at the door. No refusal from abroad. |
| `POST /api/invitations` | rough | Tested: path, days (14), questions a day. The role asked for is ignored (always a friend); with no site address set the link is the path alone, where the original uses the address the request came to. |
| `GET /api/admin/costs` | done | tested (`door_owner.rs`). |
| `GET /api/costs` | done | tested (`door_owner.rs`, `aids.rs`). |
| `GET /api/typical-times` | done | compared: the original's `typical_times` and the new part on 2,000 made-up histories, all 2,000 the same; the address is tested (`aids.rs`). |

## The owner's pages (`routes/admin.py`, all under `/api/admin`)

| Address | Mark | Note |
|---|---|---|
| `GET /now` | done | tested (`door_owner.rs`). |
| `GET /people` | done | tested (`door.rs`, `door_owner.rs`). |
| `POST /people/{id}` | rough | Not tested at the door. |
| `POST /people/{id}/password` | rough | Not tested at the door. |
| `GET /events` | rough | Tested. No country for an address, and no count by country. |
| `GET /answers` | done | tested (`door_owner.rs`). |
| `GET /feedback` | done | tested (`door_owner.rs`). |
| `POST /feedback/{id}` | done | tested (`door_owner.rs`), with the 404. |
| `GET /settings` | rough | Not tested at the door. |
| `PUT /settings` | done | tested (`door.rs`). |
| `GET /attention` | done | tested (`door_owner.rs`). |
| `POST /seen` | done | tested (`door_owner.rs`). |
| `GET /public` | done | tested (`door_owner.rs`). |
| `PUT /public/{key}/featured` | done | tested (`door_owner.rs`), with the 404 and the 403. |
| `GET /signup` | rough | Not tested at the door. |
| `PUT /signup` | done | tested (`door_owner.rs`). |

## Asking, and saved conversations (`routes/chat.py`, `routes/export.py`)

| Address | Mark | Note |
|---|---|---|
| `POST /api/sessions` | done | tested (`door.rs`), a new chat and a continued one. |
| `POST /api/sessions/{id}/messages` | done | tested (`chats.rs`, with a stand-in for the Claude program): the closing event's fields; the settings under the answer in the Settings page's words (the wording itself compared: the original's `describe` and `reader.yaml` sections against the new for all 1,536 combinations of settings, every one the same); the refusals in the original's order (no such chat 404 before an empty message 400, still answering 409, the conversation open elsewhere 409, five answers at once 503). The daily limit's 429 comes after these in the part (`questions` tests) and is not reached at the door: the test reader is the owner. Search by meaning is the library's line, not this one's; what an answer says depends on the agent and was not compared. |
| `GET /api/sessions/{id}/events` | rough | Tested (`chats.rs`): from the start, from the middle, and past the end (nothing more), the 404. One difference: for a chat that has never been asked anything the original says "This chat has no answer to continue."; the new one says there is no such chat (both 404). The part that keeps the pieces does not know such chats. |
| `POST /api/sessions/{id}/deeper` | done | tested (`chats.rs`): the agent is asked in the original's words; it counts as a question of the chat, as the original's (the page numbers answers so); its answer is folded into the question before it when the conversation is opened; 404 and 409. |
| `POST /api/summarize` | done | tested (`door.rs`). |
| `POST /api/sessions/{id}/refresh` | done | tested (`chats.rs`): the new chat's `session` line first, each restoring step with its question, one closing event, the old chat gone; 404, the still-answering 409, the changed-chat 409 and the continued-conversation 409. The steps' `tool` is empty where the original's says `Bash`; the page does not read it. |
| `POST /api/sessions/{id}/interrupt` | done | tested (`chats.rs`): `{"ok": true}`, the answer ends without an error and is kept as stopped; 404. |
| `GET /api/conversations` | done | tested (`chats.rs`, `door.rs`): most recently answered first, as the original. `session` is the conversation's own name, which the page passes back to continue it, and continuing with it is tested (the agent is resumed). The original gives the agent's own session there, or none when its transcript is gone; the new one keeps every conversation's questions, so it can always continue one. |
| `GET /api/conversations/search` | rough | Tested (`chats.rs`): the words to mark are now those that matched, lowercased, as the original's. The order of the hits is newest first; the original ranks by SQLite's `bm25`. Not compared. |
| `GET /api/conversations/{name}` | done | tested (`chats.rs`): each question with the original's eleven fields; the settings in the Settings page's words (compared, as above); a stopped answer's and an unanswered one's error in the original's words; whether it was reused; go deeper folded into the question before it; the short version's unknown citations; 404. |
| `DELETE /api/conversations/{name}` | done | tested (`door.rs`). |
| `GET /api/export/{conversation}` | rough | Tested (`chats.rs`): a Markdown file under the original's name (`Content-Disposition` with the UTF-8 name), the print page's `{filename, markdown}` with no ending on the name, the answer found by its question's latest asking, go deeper's version only for that answer, 404 for a question not in the conversation and for no such conversation. The byline lacks the site's address the original puts in it (the owner's site address is kept by another part, not given to export). The documents were not compared with the original's code run on the same conversation. |

## Feedback (`routes/feedback.py`)

| Address | Mark | Note |
|---|---|---|
| `POST /api/feedback` | rough | Tested (`door_owner.rs`). The original also adds each entry to a file for the developer (`feedback.md`); the new one keeps it for the owner's page only. |
| `POST /api/answer-feedback` | rough | Not tested at the door (the part's own tests cover it). No file, as above. |
| `GET /api/answer-feedback` | rough | Not tested at the door. |
| `GET /api/my-feedback` | rough | Not tested at the door. |

## The library and the Bible (`routes/library.py`)

| Address | Mark | Note |
|---|---|---|
| `GET /api/shelves` | done | compared (the 2,762). |
| `GET /api/library` | done | compared. |
| `GET /api/node/{id}` | done | compared, 1,019 passages as the owner and as a reader. |
| `GET /api/glossary` | done | compared. |
| `GET /api/glossary/{id}` | done | compared, 144 terms. |
| `GET /api/search` | rough | Compared on 440 searches by words and by reference. Search by meaning, which the original also does here, is not built (left to others); ranking was not compared. |
| `GET /api/bible/books` | done | compared. |
| `GET /api/bible/outline` | done | compared. |
| `GET /api/bible/find` | rough | Compared on 111 references. A description that is not a reference ("the prodigal son") is found by the small model in the original; that path was not compared, and its daily limit not tested at the door. |
| `GET /api/bible` | done | compared, 379 passages. |
| `GET /api/commentary` | done | compared, 206. |
| `GET /api/standards` | done | compared, 286. |
| `GET /api/proofs/{id}` | done | compared, 158. |
| `GET /api/cited` | done | compared (the 1,220; 1,219 the same). |
| `GET /api/crossrefs` | missing | The index here has no table of cross-references. |
| `GET /api/harmony/overview` | missing | The index here has no harmony of the confessions. |
| `GET /api/harmony/{id}` | missing | As above. |
| `GET /api/names` | done | compared. |
| `GET /api/people` | done | compared. |
| `GET /api/person/{name}` | done | compared, 250. |
| `GET /api/person/{id}/page` | done | compared, 75. |
| `GET /api/places` | done | compared, 85. |
| `GET /api/place/{id}` | done | compared, 65. |
| `GET /api/place/{id}/page` | done | compared, 106. |
| `GET /api/events` | done | compared, 230. |
| `GET /api/event/{id}` | done | compared, 197. |
| `GET /api/chapter-names` | done | compared, 55. |

## Study aids (`routes/summaries.py`)

| Address | Mark | Note |
|---|---|---|
| `GET /api/summary` | done | tested (`aids.rs`): none, kept (with its sources), and the 400. "writing" and "hidden" are tested in the part. |
| `POST /api/summary` | rough | Tested: sent as it is written, in the original's events, then kept; a kept one at once; sources as author, name, work and span; the limits and the withdrawn one in the part. What the model is given differs: only works every reader may see, whole sections without the original's sub-headings. The text itself was not compared (no model was run). |
| `POST /api/explain` | rough | Tested as above, with a question and without. The reader's settings are now described in the original's `reader.yaml` words (compared, 1,536 of 1,536), and a kept one is found by the verses as typed and the four settings, as the original's. What the model is given from the commentaries differs as for `POST /api/summary`. |
| `GET /api/intro` | done | tested (`aids.rs`): none yet (404), not a book (400), and one written ahead of time with `theo intros write` (as the original's command) given in the original's fields, its sources with their kinds. |

## Public links (`routes/public.py`)

| Address | Mark | Note |
|---|---|---|
| `GET /api/public/preview` | done | tested (`public.rs`). |
| `POST /api/public` | done | tested (`public.rs`). |
| `GET /api/public/mine` | done | tested (`public.rs`). |
| `DELETE /api/public/{key}` | done | tested (`public.rs`). |
| `GET /api/library/public` | done | tested (`door.rs`). |
| `GET /api/public/featured` | done | tested (`public.rs`). |
| `GET /pub/{key}` | done | tested (`public.rs`). |
| `GET /pub/{key}/picture/{n}` | done | tested (`public.rs`): the frame of a picture with its kind and source, and the 404 for a number the page has not, a number that is not one, an unknown page and a page taken down. |
| `GET /api/public/{key}/places` | done | compared: 1,353 answers of the five addresses, all 1,353 the same as the original's Python on the same data; tested (`public.rs`): the same answer as a signed-in reader's, the 403 for a place the page does not name, the 404 and the 401 for a POST. |
| `GET /api/public/{key}/place/{id}` | done | compared and tested, as above. |
| `GET /api/public/{key}/person/{name}` | done | compared and tested, as above. |
| `GET /api/public/{key}/events` | done | compared and tested, as above. |
| `GET /api/public/{key}/event/{id}` | done | compared and tested, as above. |

## The rest (`api.py`, `llm/llmproxy.py`)

| Address | Mark | Note |
|---|---|---|
| `ANY /llm/{sid}/{path}` | missing | The original puts itself between the agent and the model, to count costs, reuse kept replies and record what was sent. The new one runs the Claude program and reads the cost it reports; nothing is reused or recorded at that level. Large. |
| `GET /assets/{file}` | rough | The built pages' files are served, never to change (used by `public.rs`); the header was not set beside the original's. |
| `GET /{anything else}` | rough | The pages' `index.html` is served for any other path (used by `public.rs`); "check again each time" was not tested. |

The new door also answers three addresses the original does not have: `GET /api/health`, and `GET` and `POST /api/setup` (the first person to arrive makes the owner's account; the original makes it from the command line).

## Large things still missing, in one place

- Search by meaning (the agent's search and `/api/search` are by words). The agent's lookups `harmony` and `xref` answer that the data is not here; `topic` finds by the topic's names and does not judge each passage as the original does.
- The proxy between the agent and the model (`/llm`): reuse of kept replies, the record of what each answer was sent.
- Refusal from abroad, with the table of countries.
- Limits on new accounts in a day (the numbers are kept; nothing enforces them: `joining` would have to ask `log` and `site`).
- Cross-references and the harmony of the confessions (no data here).
- The developer's feedback file.
