# Every address of the original Theo, and where the new one stands

Of the original's 91 addresses: **56 done** (29 compared with the original's own code run on the same data, 27 tested at the door), **31 rough**, **4 missing**.

This list is what a fair comparison with the original rests on. It is strict on purpose.

- The original is the live checkout's `src/theo` (`api.py` and `routes/*.py`, `llm/llmproxy.py`): 91 addresses.
- **done** means one of two things, and each line says which. *compared*: the original's own Python was run from a scratch copy on the same data and the answers set side by side. *tested*: a test of the host (`adapters/host/tests/*.rs`) calls the address over HTTP and checks the answer, which was written against the original's code. Tested is weaker than compared: it shows what was thought of.
- **rough** means it answers, but differs in a way that is known, or nothing at the door tests it. The line says which.
- **missing** means the door does not answer it.
- Nobody has yet looked at the pages in a browser against the new door. A shape misread from `web/src/api.ts` would not show here.
- Written 2026-12-16; brought up to date on 2026-12-17, when the five addresses a public page's pictures call and the agent's lookups and wording were merged, and again when search by meaning was built. Each line marked "not tested at the door" was looked for again in the host's tests (`door.rs`, `door_owner.rs`, `library.rs`, `lookups.rs`, `names.rs`, `public.rs`, `aids.rs`).

What applies to many addresses at once, and is not repeated on each line:

- **Refusal from abroad is not built.** The original refuses sign-in, sign-up and invitations from outside the US (`theo.countries`) and shows the country in the owner's list. The new one has no table of countries.
- **Field lengths.** The original refuses over-long fields with a 422 (`max_length` on its request types). The new door has no such limits of its own; the parts cut or refuse some fields. The two were not set side by side.
- **A request that is not well formed** (a missing field, a wrong type) is a 422 with a list of problems in the original. The new door takes a missing field as empty, and the part then refuses or accepts it.
- **Status of a refusal.** The parts refuse in the original's sentences; the status that goes with each sentence is in `adapters/host/src/status.rs`, one line for each `HTTPException` of the original (404, 409, 429, 503, 403; otherwise 400). A sentence a part words differently from the original falls back to 400.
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
| `POST /api/sessions/{id}/messages` | rough | Tested: streamed in the original's events, with the 404 and the 400. The agent's lookups and what it is told are now tested from the tool call through Theo and back (`lookups.rs`, with a stand-in for the Claude program). What the answer says still depends on the agent; no answer was compared with the original's. The agent's `search` is by words and meaning as the original's (its text compared on 206 commands: 204 the same, the 2 others two passages swapped that are equally near, see `/api/search`); `topic` and `search --rerank` are not, because the original asks a judging service (Jev) that is not here: `topic` lists its candidates unjudged, and says so. |
| `GET /api/sessions/{id}/events` | rough | Not tested at the door. |
| `POST /api/sessions/{id}/deeper` | rough | Not tested at the door. |
| `POST /api/summarize` | done | tested (`door.rs`). |
| `POST /api/sessions/{id}/refresh` | rough | Not tested at the door. |
| `POST /api/sessions/{id}/interrupt` | rough | Not tested at the door. |
| `GET /api/conversations` | rough | Tested. `session` is always the conversation's own name; the original gives the open chat's, or none. |
| `GET /api/conversations/search` | rough | Tested. The words to mark are taken from what was typed, not from what matched. |
| `GET /api/conversations/{name}` | rough | Tested. `session` as above; the settings under an answer were not set beside the original's. |
| `DELETE /api/conversations/{name}` | done | tested (`door.rs`). |
| `GET /api/export/{conversation}` | rough | Not tested at the door. |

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
| `GET /api/search` | done | compared: 1,023 searches (370 queries, as the owner and as an invited reader, everywhere, on a shelf, by an author, in a work, inside a place) through the original's `theo.search.library` and the adapter, by words and meaning: 1,018 the same in every field. The 5 others hold the same passages in all but two cases, and differ only where two pieces have the very same vector (229 rows of the library's 250,596 do), which the original's numpy puts in an order of its own; the adapter takes them in the order they are kept. Query vectors were the same to the last bit for all 383 queries tried. Earlier: 440 searches by words and by reference. Not tested over HTTP with meaning. |
| `GET /api/bible/books` | done | compared. |
| `GET /api/bible/outline` | done | compared. |
| `GET /api/bible/find` | rough | Compared on 111 references. A description that is not a reference ("the prodigal son") is found by the small model in the original (`theo.scripture.lookup`, a call to the AI), not by search by meaning; the new one asks the small model too. That path needs the real AI, so it was not run or compared, and its daily limit is not tested at the door. |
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
| `POST /api/explain` | rough | Tested as above, with a question and without. The reader's settings are described to the model in other words than the original's `reader.yaml`. |
| `GET /api/intro` | rough | Tested: none yet (404) and not a book (400). A kept introduction's answer is in the original's shape by the part's test, but nothing at the door can have one written, so it is not tested there. |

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

- The judging service (Jev): the original's `topic` keeps only the passages it judges to treat the subject, and `search --rerank` orders by its judgment. Here `topic` lists the same kind of candidates (by meaning and by the topic's names) unjudged, and `--rerank` is not applied; both say so. The agent's lookups `harmony` and `xref` answer that the data is not here.
- The proxy between the agent and the model (`/llm`): reuse of kept replies, the record of what each answer was sent.
- Refusal from abroad, with the table of countries.
- Limits on new accounts in a day (the numbers are kept; nothing enforces them: `joining` would have to ask `log` and `site`).
- Cross-references and the harmony of the confessions (no data here).
- The developer's feedback file.
