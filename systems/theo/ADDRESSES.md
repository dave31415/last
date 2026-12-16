# Every address of the original Theo, and where the new one stands

Of the original's 91 addresses: **82 done** (46 compared with the original's own code run on the same data, 36 tested at the door), **5 rough**, **4 missing**.

This list is what a fair comparison with the original rests on. It is strict on purpose.

- The original is the live checkout's `src/theo` (`api.py` and `routes/*.py`, `llm/llmproxy.py`): 91 addresses.
- **done** means one of two things, and each line says which. *compared*: the original's own Python was run from a scratch copy on the same data and the answers set side by side. *tested*: a test of the host (`adapters/host/tests/*.rs`) calls the address over HTTP and checks the answer, which was written against the original's code. Tested is weaker than compared: it shows what was thought of.
- **rough** means it answers, but differs in a way that is known, or nothing at the door tests it. The line says which.
- **missing** means the door does not answer it.
- Nobody has yet looked at the pages in a browser against the new door. A shape misread from `web/src/api.ts` would not show here.
- Written 2026-12-16; brought up to date on 2026-12-17, when the five addresses a public page's pictures call and the agent's lookups and wording were merged, and again when search by meaning was built, when the agent's `topic` and `search --rerank` were made to ask Jev, and when the addresses for getting in, the owner's people, feedback and the pages' files were brought to the original (the comparison: 91 requests sent to both, the original run from a scratch copy with uvicorn behind the same forwarded addresses; 86 answers identical, the 5 others named on their lines; the developer's `feedback.md` written byte for byte the same; and 101,311 addresses looked up in the same table of countries, all 101,311 the same country), and again on 2026-12-17 when times were given with their zone, the owner's eight limits were each kept by the part that enforces them, and the export's byline and the answer to an address the original does not have were brought to the original's. Each line marked "not tested at the door" was looked for again in the host's tests (`door.rs`, `door_owner.rs`, `library.rs`, `lookups.rs`, `names.rs`, `public.rs`, `aids.rs`, `accounts.rs`, and `chats.rs` for the chat, saved-conversation and export addresses).

What applies to many addresses at once, and is not repeated on each line:

- **Refusal from abroad** is built as the original's: the host reads DB-IP's country table, the original's own file (`dbip-country-lite.csv.gz` in the data folder, or `--countries`); `readers/membership` decides who may get in from where. Without the file nobody is refused for where they are, as in the original. Where a request comes from is read as the original's server reads it behind its proxy (`X-Forwarded-For` from a proxy named in `FORWARDED_ALLOW_IPS`, by default this machine). Not built: the original's `theo countries` command that downloads the table each month (it must be put in place by hand).
- **Times** are given as the original gives them, with the offset from UTC: `2026-12-16T19:07:31+00:00` (the original's `isoformat()`; it adds microseconds, `.123456`, which the parts here do not keep, and leaves them out when they are nought). One helper does it for every address (`moment()` in `door.rs`). Every reply in the host's tests is checked for it (`tests/times/mod.rs`: any field named `at`, `created`, `last_seen`, `deleted` or `seen`, and any text that begins as a date and a time, must have the original's form). Before 2026-12-17 the zone was missing, and the pages took the times for local time.
- **Field lengths.** The original refuses over-long fields with a 422 (`max_length` on its request types). The new door has no such limits of its own; the parts cut or refuse some fields. The two were not set side by side.
- **A request that is not well formed** (a missing field, a wrong type) is a 422 with a list of problems in the original. The new door takes a missing field as empty, and the part then refuses or accepts it.
- **Status of a refusal.** The parts refuse in the original's sentences; the status that goes with each sentence is in `adapters/host/src/status.rs`, one line for each `HTTPException` of the original (404, 409, 429, 503, 403; otherwise 400). Only a part's refusal is looked up there; one the door words itself keeps its own status. A test checks that every line still begins a sentence some part says (two do not yet: the events wording above, and the daily limit on sign-ups).
- **Works a reader may not see** are withheld by the same rule everywhere (compared for the library's and the names' addresses).

## Signing in and the account (`routes/auth.py`)

| Address | Mark | Note |
|---|---|---|
| `PUT /api/prefs` | done | tested (`door.rs`): kept and given back by `/api/me`. |
| `GET /api/me` | done | compared (the cookie given again for 30 days on each call, `Secure` only over HTTPS, none when not signed in) and tested (`accounts.rs`). The cookie's name differs (`theo_session`, the original's `theo_login`); the pages never read it. |
| `POST /api/login` | done | compared (at home, from abroad with the right and the wrong password, the owner from abroad, someone allowed abroad, an IPv6 address; and the owner's list: "wrong password", "no such account", "right password, but outside the US", with each country) and tested (`accounts.rs`; the stop after ten failures in `aids.rs`). |
| `POST /api/logout` | done | tested (`door.rs`). |
| `GET /api/signup` | done | compared (closed, and open with the owner's question) and tested (`accounts.rs`). |
| `POST /api/signup` | done | compared (closed, a wrong answer, a list of guesses, from abroad, an email already used, no email, and the limits on new accounts a day from one address and in all: 429, the right answer refused only for the limit; and the reason kept for each, word for word) and tested (`accounts.rs`). |
| `GET /api/invitations/{code}` | done | compared (good, used, unknown, from abroad, from an address in no country) and tested (`accounts.rs`, `aids.rs`). |
| `POST /api/invitations/{code}` | done | compared (the reply itself, a used code, from abroad, a weak password, a taken username) and tested (`accounts.rs`). An expired code is not tried at the door (neither server's clock can be moved there); in both it takes the same way as a used one, and `joining`'s own tests show the 14 days. |
| `POST /api/invitations` | done | compared (a friend, an owner: no daily limit, an unknown role refused, the link from the address the request came to, over HTTPS, and from the site's address once set) and tested (`accounts.rs`). |
| `GET /api/admin/costs` | done | tested (`door_owner.rs`). |
| `GET /api/costs` | done | tested (`door_owner.rs`, `aids.rs`). |
| `GET /api/typical-times` | done | compared: the original's `typical_times` and the new part on 2,000 made-up histories, all 2,000 the same; the address is tested (`aids.rs`). |

## The owner's pages (`routes/admin.py`, all under `/api/admin`)

| Address | Mark | Note |
|---|---|---|
| `GET /now` | done | tested (`door_owner.rs`). |
| `GET /people` | done | tested (`door.rs`, `door_owner.rs`). |
| `POST /people/{id}` | done | compared (each change and several at once, back to the default limit, not your own account, nobody, nothing for nobody, a reader refused, disabling signs out) and tested (`accounts.rs`). A limit over 1000 is refused here with the part's sentence (400), there with a 422 before anything is changed; both change nothing. |
| `POST /people/{id}/password` | done | compared (the new password's form, the old one refused, every device signed out, nobody) and tested (`accounts.rs`). |
| `GET /events` | done | compared (each event with its address's country, the day the table of countries was put in place, the days given back as asked, at most 90 days and 200 events, a bad number of days) and tested (`accounts.rs`). The earlier note's "count by country" was a misreading: the original has none. |
| `GET /answers` | done | tested (`door_owner.rs`). |
| `GET /feedback` | done | tested (`door_owner.rs`). |
| `POST /feedback/{id}` | done | tested (`door_owner.rs`), with the 404. |
| `GET /settings` | done | tested (`accounts.rs`): the original's eight limits in its order, each with its words, range and default, read from the part that keeps and enforces it (questions a day and free questions: `readers/usage`; the three study aids: `bible_reader`'s parts; sign-ups: `readers/site`; answers at once: `conversations/answering/questions`). The words were compared earlier. |
| `PUT /settings` | done | tested (`accounts.rs`, `door.rs`, `chats.rs`): each limit goes to the part that keeps it and the reply is the settings as they stand; out of range and a limit there is not are refused in the original's words, 400; setting answers at once changes the limit enforced (one answer at once refuses a second, 503; two takes it). One difference: the original checks every value before changing any; here each part checks its own, so a refusal from one part leaves the limits sent to the parts asked before it changed (the order is the page's: questions, study aids, sign-ups, answers at once; a limit there is not is refused before any). |
| `GET /attention` | done | tested (`door_owner.rs`). |
| `POST /seen` | done | tested (`door_owner.rs`). |
| `GET /public` | done | tested (`door_owner.rs`). |
| `PUT /public/{key}/featured` | done | tested (`door_owner.rs`), with the 404 and the 403. |
| `GET /signup` | done | compared and tested (`accounts.rs`). |
| `PUT /signup` | done | compared (the question and answer kept on one line, as the original keeps them; they were not before) and tested (`door_owner.rs`, `accounts.rs`). |

## Asking, and saved conversations (`routes/chat.py`, `routes/export.py`)

| Address | Mark | Note |
|---|---|---|
| `POST /api/sessions` | done | tested (`door.rs`), a new chat and a continued one. |
| `POST /api/sessions/{id}/messages` | done | tested (`chats.rs`, with a stand-in for the Claude program): the closing event's fields; the settings under the answer in the Settings page's words (the wording itself compared: the original's `describe` and `reader.yaml` sections against the new for all 1,536 combinations of settings, every one the same); the refusals in the original's order (no such chat 404 before an empty message 400, still answering 409, the conversation open elsewhere 409, five answers at once 503). The daily limit's 429 comes after these in the part (`questions` tests) and is not reached at the door: the test reader is the owner. Search by meaning is the library's line, not this one's; what an answer says depends on the agent and was not compared. Searching by meaning: the agent's `search` is by words and meaning as the original's (its text compared on 206 commands: 204 the same, the 2 others two passages swapped that are equally near, see `/api/search`). The agent's `topic` and `search --rerank` ask the judging service (Jev) as the original's do (the library adapter's `jev.rs`; tested against a stand-in Jev in `library/tests/jev.rs`), and were compared with the real Jev on 8 `topic` and 8 `search --rerank` commands run by the original's Python and by the new tool: both sent the same 269 questions, word for word (285,697 tokens each), but Jev answers the same question a little differently each time (135 of the 269 probabilities the same, up to 0.07 apart; one question asked twice: 0.35, then 0.32), so 3 of the 16 texts were the same; given the original's own answers, all 16 are the same. Jev reports no cost, only tokens. Without a key both say so and do without it. |
| `GET /api/sessions/{id}/events` | rough | Tested (`chats.rs`): from the start, from the middle, and past the end (nothing more), the 404. One difference: for a chat that has never been asked anything the original says "This chat has no answer to continue."; the new one says there is no such chat (both 404). The part that keeps the pieces does not know such chats. |
| `POST /api/sessions/{id}/deeper` | done | tested (`chats.rs`): the agent is asked in the original's words; it counts as a question of the chat, as the original's (the page numbers answers so); its answer is folded into the question before it when the conversation is opened; 404 and 409. |
| `POST /api/summarize` | done | tested (`door.rs`). |
| `POST /api/sessions/{id}/refresh` | done | tested (`chats.rs`): the new chat's `session` line first, each restoring step with its question, one closing event, the old chat gone; 404, the still-answering 409, the changed-chat 409 and the continued-conversation 409. The steps' `tool` is empty where the original's says `Bash`; the page does not read it. |
| `POST /api/sessions/{id}/interrupt` | done | tested (`chats.rs`): `{"ok": true}`, the answer ends without an error and is kept as stopped; 404. |
| `GET /api/conversations` | done | tested (`chats.rs`, `door.rs`): most recently answered first, as the original. `session` is the conversation's own name, which the page passes back to continue it, and continuing with it is tested (the agent is resumed). The original gives the agent's own session there, or none when its transcript is gone; the new one keeps every conversation's questions, so it can always continue one. |
| `GET /api/conversations/search` | rough | Tested (`chats.rs`): the words to mark are now those that matched, lowercased, as the original's. The order of the hits is newest first; the original ranks by SQLite's `bm25`. Not compared. |
| `GET /api/conversations/{name}` | done | tested (`chats.rs`): each question with the original's eleven fields; the settings in the Settings page's words (compared, as above); a stopped answer's and an unanswered one's error in the original's words; whether it was reused; go deeper folded into the question before it; the short version's unknown citations; 404. |
| `DELETE /api/conversations/{name}` | done | tested (`door.rs`). |
| `GET /api/export/{conversation}` | done | Tested (`chats.rs`): a Markdown file under the original's name (`Content-Disposition` with the UTF-8 name), the print page's `{filename, markdown}` with no ending on the name, the answer found by its question's latest asking, go deeper's version only for that answer, 404 for a question not in the conversation and for no such conversation. The byline names the site's address as the owner set it, as the original's (`*From Theo (theo.example), 2 December 2026.`; tested in the part and at the door); the door brings the address from the owner's settings with the request. The documents were not compared with the original's code run on the same conversation. |

## Feedback (`routes/feedback.py`)

| Address | Mark | Note |
|---|---|---|
| `POST /api/feedback` | done | compared (each kind, an unknown kind, an answer open with it, a conversation alone; spaces tidied as the original tidies them) and tested (`accounts.rs`, `door_owner.rs`). Each entry is also written to the developer's `feedback.md` (in the `--state` folder), compared byte for byte. |
| `POST /api/answer-feedback` | done | compared (the reply itself, ratings "1" to "5" only, a comment alone, neither, a long answer, an ill-formed conversation name) and tested (`accounts.rs`); written to `feedback.md` as above. |
| `GET /api/answer-feedback` | done | compared (within a conversation and without, the question however spaced) and tested (`accounts.rs`). |
| `GET /api/my-feedback` | done | compared and tested (`accounts.rs`). |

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
| `GET /assets/{file}` | done | compared (the file, its type, kept a year; one not there is a 404, not the first page, which it was before) and tested (`accounts.rs`). |
| `GET /{anything else}` | done | Compared and tested (`accounts.rs`): the pages' other files and `index.html` for any other path, each to be checked again each time; only for reading (405). An address under `/api/` the original has no route for answers as the original's server does (read from its code, tested in `door.rs`): 404 `Not Found` to a GET, 405 `Method Not Allowed` otherwise. The three of the original's addresses not built here (`/api/crossrefs`, `/api/harmony/...`) answer 501 "not in the new version yet". |

The new door also answers three addresses the original does not have: `GET /api/health`, and `GET` and `POST /api/setup` (the first person to arrive makes the owner's account; the original makes it from the command line).

## Large things still missing, in one place

- The proxy between the agent and the model (`/llm`): reuse of kept replies, the record of what each answer was sent.
- The original's `theo countries`, which downloads the table of countries each month.
- Cross-references and the harmony of the confessions (no data here; the agent's lookups `harmony` and `xref` say so).
