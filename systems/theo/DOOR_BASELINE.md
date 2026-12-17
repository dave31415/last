# The door today, address by address

A read-only count of `systems/theo/adapters/host/src/door*.rs` as of commit 32cd470 (2026-12-17). Nothing was built or run; every figure below comes from reading the code. It replaces the sample in `Learnings.md` (finding 1) and `MissingIdeas.md` (idea 2), which read `door.rs` in full and sampled the rest.

How messages are counted. A "message" is one request put to Theo (`theo.people(...)` or `theo.other(...)`, each building one `RootIn::...`). Messages sent by helper functions are counted (signing in, the reader's own summary `me`, the guard against guessing). Not counted: the one lookup of who the reader is from the cookie (`who()`, `door.rs:64`), which every signed-in address sends first. Where the number depends on the reader or on the reply, a range is given for the path that succeeds (the refused path is noted where it differs). For the addresses that stream, the count is the messages sent before the stream starts; the stream then asks Theo again about 8 times a second until the answer ends (see the note under the summary).

Port names are written short: "Usage" means `RootIn::UsageRequests`, "Session" means `RootIn::SessionRequests`, and so on.

The `me` helper (`door.rs:85`), used by `GET /api/me` and by every sign-in: Usage (the allowance) + Overview (only for the owner: what is waiting) + Preference (settings) + a second Preference (only when the reader has no settings kept: whether to adopt the browser's). That is 2 to 4 messages: a friend 2–3, the owner 3–4.

The sign-in helper (`door_accounts.rs:33`): Session (begin a session) + `me`. That is 3 to 5 messages.

---

## Summary

- **Addresses found:** 93 answered by the door. That is 90 of the 91 in `ADDRESSES.md` plus three the original does not have (`GET /api/health`, `GET /api/setup`, `POST /api/setup`). The one not answered is `ANY /llm/{sid}/{path}`: it falls to the pages' catch-all (the first page for a GET, 405 otherwise).
- **T and nothing else** (one message, one reply, reshaped into JSON): **37 of 93** (40%).
- **The other classes** (one address can be in several):
  - J, join of several answers: 14
  - S, sequence with a change in it: 16
  - D, the door decides: 43
  - C, the door computes: 17
  - K, the host keeps or touches state or files: 11
  - O, an answer that is not plain JSON: 18
  - N, no message at all: 7
- **Total messages,** one successful request to each of the 93 addresses (`who()` not counted, stream polling not counted): **135 at the least, 160 at the most.** `who()` adds one more message to each of the 73 addresses that need a signed-in reader.
- **The addresses that send the most messages,** counting what is sent before any stream:
  1. `PUT /api/admin/settings`: 7 to 21 (20 when the page sends all eight limits and the site address)
  2. `POST /api/signup`: 7–8
  3. `POST /api/login`: 6–8
  4. `POST /api/invitations/{code}`: 6–8
  5. `GET /api/admin/settings`: 7
  6. `POST /api/setup`: 6–7
  7. `GET /api/me`: 2–4
  8. `POST /api/invitations`: 3–4
  9. `GET /api/invitations/{code}`: 3 (up to 4 when refused)
  10. `GET /api/admin/people` and `POST /api/admin/people/{id}/password`: 3 each

  By the number of messages actually sent, the six streaming addresses send far more than any of these. They are messages, deeper, refresh, events, `POST /api/summary` and `POST /api/explain`. Each asks Theo for what is new at least every 120 ms (`http.rs:237`) for as long as the answer is being written, which is hundreds of messages for one answer.
- **Lines.** The 11 door files hold 2,250 lines:
  - 76 are tests (in `door.rs` and `door_public.rs`)
  - 263 are comment lines
  - 141 are blank
  - 90 are imports, statics and constant headers
  - about 1,680 are code

  The code splits roughly into three parts:
  - **routing and sending messages:** about 530 lines (a third). This means matching the address, reading the request's fields, and building and sending each message.
  - **reshaping replies into JSON:** about 480 lines (under a third). This means `json!` layouts, renamed fields, times and money formatted.
  - **everything else:** about 670 lines (two fifths). This covers joining, deciding, streams, cookies, the developer's file, sign-in sequences and refusals worded by the door. About 200 of these lines are the public page's HTML, CSS and Markdown-to-HTML code in `door_public.rs`.

  How this was estimated: comments, blank lines, imports and tests were counted by pattern (`grep`/`awk`). The remaining code was split by hand, function by function, after reading every file in full. Treat the three code figures as accurate to about ±15%.

### Notes that apply to the counts

- **Comments versus code.** Several file headers say the file decides nothing, and the code does decide:
  - `door_owner.rs` says "nobody is refused here", yet it refuses three requests in its own words, with a 422.
  - `door_books.rs` says "nothing is decided here", yet the search chooses between two kinds of search, and the Bible finder falls back to a second message.
  - `door_names.rs` says "nothing is decided here", yet it refuses ill-formed years and `k` with a 422.

  These addresses were classified by the code.
- **The status of a refusal.** The status is not only taken from `status.rs`. Seven other places in the door files choose a status by matching the words of a part's refusal, and two more give 404 to any refusal at all (listed in the next section). Matching a refusal's words was not counted as D on its own. It is named on each line where it happens.
- **Defaults for the request.** Supplying a missing value in the request (`days` = 7, 30 or 365 and clamping it; `version` = `kjv`; `k` = 3) was not counted as D, because D as defined is about a part that does not answer. Refusing an ill-formed request in the door's own words was counted as D.
- **The earlier sample.** `MissingIdeas.md` said "about 9 of 23" addresses in `door.rs` are pure translation. By this count, 7 of the addresses whose arms are in `door.rs` are T and nothing else: prefs, interrupt, summarize, the list of conversations, the conversation search, delete, and `public/featured` (handed straight on to `door_public.rs`).

---

## What the door and host do that is not tied to one address

Each line gives the file and line, what the code does, and whether it keeps state. "Keeps state" means it holds something between requests, in memory or in a file.

**Things supplied to every message**
- `core.rs:81-89`: every message gets a request number and the time in whole seconds from the host's clock (`now_ms`, `core.rs:26`). The number comes from a counter seeded from the clock at start (`core.rs:76`). **Keeps state:** the counter, and a table of requests waiting for a reply (`core.rs:39-43`).
- `core.rs:31`: random bytes for messages that need them are read from `/dev/urandom`. The door chooses how many: 16 for a chat, 32 for a session or account, 64 for a public link. No state.
- `core.rs:24`, `core.rs:86-88`: a request that waits more than 120 seconds for Theo is refused with the host's own sentence, "Theo did not reply in time." The status is then chosen by `status.rs`, which makes it a 400. Keeps state only in the waiting table.
- `core.rs:61-72`: one thread delivers every message in turn. After each message the store writes what changed, and the whole process exits if that write fails. **Keeps state:** the store file `theo-state.db`.
- `core.rs:106-129`: sorts what Theo sends out. Replies go to the request waiting for them, and a reply nobody waits for is dropped. Hashing, writing and agent work go to `outside.rs`. Pieces of answers (`ChatEvents`) are dropped here, because the browser asks for them again. No state of its own.

**Who the reader is, and refusals the door words itself**
- `door.rs:64`: `who()` sends one Session message (`UserFor`) with the cookie's token. Any failure is taken as "not signed in". No state.
- `door.rs:305`: every signed-in address refuses a reader who is not signed in with the door's own "Please sign in." (401). This happens before the address is matched, so an unknown `/api/...` address also gives 401 rather than 404/405 when there is no cookie. No state.
- `door.rs:24` and a `wrong()` in each file: "Theo gave the wrong kind of reply." (500) is the door's own sentence for a reply of an unexpected kind. No state.

**Turning replies and requests into the pages' form**
- `door.rs:29`, `door.rs:45`: `day()` and `moment()` write every time as a date or as an ISO time with `+00:00`. `door.rs:426` (`seconds_of`) reads dates back. No state.
- `door.rs:116`: `settings_from()` picks five keys from the page's settings and joins the shelves with `;`. Used for a new chat and for explanations. No state.

**The request and the reply on the wire (`http.rs`)**
- `http.rs:186-204`: reads the request. A body over 256 KB is cut short (`http.rs:14`). A body that is not JSON becomes empty, and a missing field becomes "". So the door never gives the original's 422 for an ill-formed request. No state.
- `http.rs:152-173`: where a request came from is taken from `X-Forwarded-For` when the connection comes from a proxy listed in the environment variable `FORWARDED_ALLOW_IPS` (by default 127.0.0.1). The scheme comes from `X-Forwarded-Proto`. Reads the environment on every request. No state.
- `http.rs:12`: the cookie is named `theo_session` (the original's is `theo_login`). No state.
- `http.rs:72`: an `/api/` address with no route gives 404 "Not Found" to a GET and 405 to anything else. No state.
- `http.rs:79`: `theo_refused` takes a status from `status.rs` for a part's refusal. No state.
- `http.rs:206-246`: writes each kind of answer:
  - JSON with `Cache-Control: no-store`
  - a download with a `Content-Disposition` header built here (`http.rs:218-219`)
  - HTML with the headers the door chose
  - a stream sent in chunks: the door's function is called again, with a 120 ms sleep when there is nothing new (`http.rs:237`)

  No state.
- `http.rs:253-282`: every address not under `/api/` or `/pub/`. It serves a file of the built front end, or `index.html` for any other path. A missing file under `assets/` gets a 404, and anything but GET gets a 405. Caching is set to a year for files under `assets/` and "no-cache" for the rest. With no front end it serves the host's own set-up page. **Reads files** on every request, keeps nothing.
- `main.rs:167`: 16 worker threads answer browsers. No state.

**Statuses chosen from the words of a refusal**
- `status.rs:13-48`: 26 sentence beginnings, each with a status (404, 409, 429, 503, 403). Any other sentence is a 400. Used for every refusal passed through `theo_refused`. No state.
- `door_owner.rs:20-27`: a second, separate table for the owner's pages. "Only the owner can do that." is 403, "No such public link." and "No such feedback." are 404, anything else is 400. It does not consult `status.rs`. No state.
- `door_books.rs:27-31`: a third table for the books and the Bible. Beginnings "No such passage", "No such node", "No glossary term", or an ending "isn't in this Bible", give 404. "That's a lot of searches" gives 429. Anything else is 400. No state.
- `door_names.rs:62-65`: a fourth table for names. "No person ", "No place " and "No event " give 404, anything else 400. It is also used for the pictures on public pages. No state.
- `door_pictures.rs:33-35`: "No such page." gives 404 and "Not shown on this page." gives 403. No state.
- `door_public.rs:75`: the exact sentence `NOT_YET` gives 409, and any other refusal gives 404. `door_public.rs:101`: any refusal to take a link down is 404. No state.
- `door_accounts.rs:116`: an invitation refusal beginning "This invitation has expired" is 404, and any other is 400. No state.
- `door_books.rs:194`: a refusal from the Bible finder that contains "today" is 429. Any other is replaced by the door's own 404 sentence. No state.
- `door.rs:357`, `door.rs:395`: any refusal is replaced by the door's own 404 sentence (chat events, opening a conversation). No state.

**Countries**
- `countries.rs:107`: `of()` finds the country of an address from DB-IP's file. The file is unpacked by running the system's `gzip` as a separate program (`countries.rs:42`). Addresses that are not on the public internet are judged by the host's own list of networks (`countries.rs:79-103`). **Keeps state:** the ranges as last read, in a static, read again when the file's time changes (`countries.rs:31`, `countries.rs:60-75`). Used by login, signup, invitations and the owner's list of events.
- `countries.rs:126`: `updated()` gives the day the file was put in place, from the file's modification time. Reads file metadata, no state.

**Files and caches the door touches**
- `door_library.rs:16-17`, `door_library.rs:37-54`: the developer's `feedback.md` is appended to by the door, in the original's words and layout. The date comes from the host's clock (`door_library.rs:44`). The header is written when the file is new. Writers wait their turn on a lock. **Keeps state:** a file, and a static lock.
- `door_public.rs:24`, `door_public.rs:270-292`: before every `/pub/...` request, the front end's `.vite/manifest.json` is read from disk to find the pictures' script and its styles. **Reads a file** each time, no cache.
- `door_public.rs:110-151`: the public page's own HTML for "not found", its frame script and its CSS are held as text in the door. No state.

**Outside the door, carrying messages in from elsewhere**
- `lookups.rs:35-92`: the agent's lookups arrive on a local TCP port and become `RootIn::AgentEvents` messages carrying the host's time (`lookups.rs:78`). A lookup is refused unless it carries a known key (`lookups.rs:72`). After 90 seconds the host answers with its own sentence (`lookups.rs:80`). **Keeps state:** the key for each chat and the table of lookups waiting (`lookups.rs:29-30`, `lookups.rs:50-56`).
- `outside.rs:73-87`: passwords are hashed and checked with Argon2 and a random salt, and the result goes back as `RootIn::HasherReply`. No state.
- `outside.rs:91-103`, `outside.rs:250-266`: small-model writing runs the Claude program. The host chooses the model by the kind of writing (`outside.rs:93-96`) and turns the cost into millionths of a dollar. No state.
- `outside.rs:105-245`: the agent. The host:
  - starts it with a session id it makes (`outside.rs:56`)
  - resumes it from `sessions.json`
  - translates its event stream into `AgentEvents` (`outside.rs:184-232`)
  - decides that "reused" means "some" whenever any cached tokens were read (`outside.rs:222`)
  - stops it by killing the process (`outside.rs:132-136`)
  - writes its own error sentence when the agent ends without a result (`outside.rs:236-243`)

  **Keeps state:** `sessions.json` (`outside.rs:68`, `outside.rs:157-162`), and the table of running agents (`outside.rs:41`).
- `outside.rs:144-153`: notes for the developers are appended to `improvements/log.md`. **Keeps state:** a file.
- `main.rs:129-133`: the three model names, from the environment or the host's defaults. No state.
- `main.rs:149-158`: the skill file is copied into the agent's folder at start. Writes a file.
- `main.rs:65-85`: `theo intros write` is a second way in that does not go through the door. It sends `IntroductionRequests` as owner id 0, from the command line.

---

## The table

Columns:
- **Where:** the file and line of the match arm that answers the address, followed by the function it calls.
- **Msgs:** the number of messages sent, with the ports they go to. `who()` is not counted.
- **Class:** the classes the address falls in.

### Signing in and the account (`routes/auth.py`)

| Address | Where | Msgs (ports) | Class | What is not translation |
|---|---|---|---|---|
| `PUT /api/prefs` | `door.rs:311` | 1 (Preference) | T | |
| `GET /api/me` | `door.rs:310`, then `door_accounts.rs:43` and `door.rs:85` | 2–4 (Usage, Overview if owner, Preference ×1–2) | J D O | Joins three or four answers. If the allowance does not answer, the door gives its own `{kind: none, used: 0, limit: null}` (`door.rs:79`). It asks a second Preference question only when the first finds no settings. It sets the cookie again. |
| `POST /api/login` | `door_accounts.rs:65` | 6–8 (Log Try, Account SignInFrom, Log NotAFailure, Session, then the `me` set). When refused: 2–4 (Log Try, Account, Log Record?, Log NotAFailure?) | S J D K O | The try is counted before the password is checked and taken back after. The door chooses 401 for every refusal, and whether to log and take the try back from the reply's fields. Reads the country file. Sets a cookie. |
| `POST /api/logout` | `door.rs:286` | 0–1 (Session SignOut, only when there is a cookie) | D O | Sends nothing without a cookie, and ignores the reply: always `{ok: true}`. Clears the cookie. |
| `GET /api/signup` | `door_accounts.rs:78` | 2 (Joining Question, Usage Limit) | J | Joins two answers. "open" is worked out by the door as "the answer is not empty". |
| `POST /api/signup` | `door_accounts.rs:89` | 7–8 (Log Try, Joining SignUp, Log NotAFailure, Log Record, Session, Usage, Preference ×1–2). When refused: 2–4 | S J D K O | The door writes the sign-up into the owner's list itself, naming the person in its own form "Name <email>". Counts and takes back the try. Status from `status.rs`. Reads the country file. Sets a cookie. |
| `GET /api/invitations/{code}` | `door_accounts.rs:106` | 3 (Log Try, Joining Check, Log NotAFailure). When refused: 2–4 | S D K | 404 when the refusal begins "This invitation has expired", otherwise 400, chosen from the refusal's words. Reads the country file. |
| `POST /api/invitations/{code}` | `door_accounts.rs:122` | 6–8 (Log Try, Joining Accept, Log NotAFailure, Session, then the `me` set). When refused: 2–4 | S J D K O | Same guard as login. Status from `status.rs`. Reads the country file. Sets a cookie. |
| `POST /api/invitations` | `door.rs:317`, then `door_accounts.rs:147` | 3–4 (Joining Invite, Settings SiteUrl, Usage Limit only for a friend, Joining Invitation) | S J D C | The door checks "only the owner" itself (403). It refuses an unknown role in its own words (400, 422). The fourth message uses the code the first one made. "days" is worked out by the door from the expiry and its own clock. The link falls back to the Host header. |
| `GET /api/admin/costs` | `door_owner.rs:236`, then `door_owner.rs:170` | 1 (Usage Costs) | C | Works out the cost per question (a division) and "other" time (total minus the parts). Token figures are given as constant zeros. Status from the `door_owner` table. |
| `GET /api/costs` | `door.rs:420`, then `door_owner.rs:198` | 1 (Usage MyCosts) | T | Request default: days 30, clamped to 1–365. |
| `GET /api/typical-times` | `door_aids.rs:128` | 1 (Cost Typical) | T | |

### The owner's pages (`routes/admin.py`, under `/api/admin`)

| Address | Where | Msgs (ports) | Class | What is not translation |
|---|---|---|---|---|
| `GET /now` | `door_owner.rs:221`, then `:86` | 1 (Overview HappeningNow) | T | |
| `GET /people` | `door_admin.rs:113` | 3 (Usage ×3: Limit trial, Limit daily, Roster) | J D | The door checks "only the owner" (403). It combines three answers, all from the one Usage port, so it is unsure whether this counts as J. Defaults: 0 if the trial limit is not a number, null if the daily limit fails. |
| `POST /people/{id}` | `door_admin.rs:128` | 1 (Account Change) | D | Owner check. A non-number id gets the door's own 404 "No such person." |
| `POST /people/{id}/password` | `door_admin.rs:143` | 3 (Account UsernameOf, Account NewPassword, Account SetPassword) | S D | The name and the password from the first two replies go into the third, which changes the account. Owner check. 404 in the door's words. |
| `GET /events` | `door_admin.rs:150` | 1 (Log Events) | D C K | Owner check. A bad `days` gets the door's own 422. The door looks up a country for each event's address and adds the file's date. Reads the country file. |
| `GET /answers` | `door_owner.rs:222`, then `:97` | 1 (Usage Answers) | C | Leaves out the endings with a count of zero. Writes its own labels ("Error", "No answer written", "Stopped", "Answered"). Constants `unsaved: 0`, `session: null`. |
| `GET /feedback` | `door_owner.rs:223`, then `:129` | 1 (Feedback All) | C | Counts the entries not yet dealt with. |
| `POST /feedback/{id}` | `door_owner.rs:224` | 1 (Feedback MarkDealtWith) | D | Refuses an ill-formed request in its own words (422). Status from the `door_owner` table. |
| `GET /settings` | `door_admin.rs:165`, then `:87` and `:74` | 7 (Usage Limits, Finder DailyLimit, Explanation DailyLimit, ChapterSummary DailyLimit, Settings Limits, Ask AnswersAtOnce, Settings SiteUrl) | J D | Joins six parts. Owner check. The site address defaults to "" if it does not answer. |
| `PUT /settings` | `door_admin.rs:166` | 7–21 (the same six reads to find which part keeps which limit, then Settings SetLimits for unknown keys if any, then one or more sets to Usage, Settings, Finder, Explanation, ChapterSummary, Ask, then Settings SetSetting for the site address if given, then the 7 reads of GET again) | S J D | The door decides which part each value goes to from the first reads, sends unknown keys to the Settings part first, and chooses the order. A refusal part-way leaves the earlier parts changed. Owner check. |
| `GET /attention` | `door_owner.rs:214` | 1 (Overview Attention) | T | |
| `POST /seen` | `door_owner.rs:215` | 1 (Overview MarkSeen) | D | Anything but three words is refused in the door's own words (422). |
| `GET /public` | `door_owner.rs:228`, then `:144` | 1 (Overview PublicLinks) | T | |
| `PUT /public/{key}/featured` | `door_owner.rs:229` | 1 (Link SetExample) | D | A missing `on` gets the door's own 422. Status from the `door_owner` table. |
| `GET /signup` | `door_admin.rs:197`, then `:96` | 1 (Joining Question) | D | Owner check. "open" is "the answer is not empty". |
| `PUT /signup` | `door_admin.rs:198` | 2 (Joining SetQuestion, Joining Question) | S D | A change, then a read sent only if the change succeeded. It is S in the literal sense. Owner check. |

### Asking, and saved conversations (`routes/chat.py`, `routes/export.py`)

| Address | Where | Msgs (ports) | Class | What is not translation |
|---|---|---|---|---|
| `POST /api/sessions` | `door.rs:323` | 1 (Saved Continue, or Chat Open) | D | The door chooses between two different ports by the body's `resume` field. |
| `POST /api/sessions/{id}/messages` | `door.rs:340`, stream at `door.rs:179` | 2, then polling (Missed, Ask Ask, then Missed again and again) | S D O | Reads the earlier answer's number first and holds back pieces of that answer from the stream. Ignores refusals for up to 120 seconds while the chat is unknown. Makes up a closing event with the error. Sends a blank line after 15 seconds of quiet. It is a stream. |
| `GET /api/sessions/{id}/events` | `door.rs:355` | 1, then polling (Missed) | D O | Any refusal becomes the door's own 404 sentence. `after` is cut to the number of pieces kept. The same stream logic as above. |
| `POST /api/sessions/{id}/deeper` | `door.rs:340` | 2, then polling (Missed, Ask Deeper, then Missed) | S D O | Same as messages. |
| `POST /api/summarize` | `door.rs:366` | 1 (Summary) | T | `kept_with` is sent only when both fields are present (reading the request). |
| `POST /api/sessions/{id}/refresh` | `door.rs:347` | 1, then polling (Ask Fresh, then Missed on the new chat) | S D O | The stream follows the new chat named in the reply. A `session` line is written first. The same stream logic as above. |
| `POST /api/sessions/{id}/interrupt` | `door.rs:361` | 1 (Ask Stop) | T | |
| `GET /api/conversations` | `door.rs:376` | 1 (Saved List) | T | `session` repeats the name. |
| `GET /api/conversations/search` | `door.rs:380` | 1 (Search) | T | The door turns the dates into seconds and adds 86,399 to "to" (arithmetic on the request). |
| `GET /api/conversations/{name}` | `door.rs:390` | 1 (Saved Open) | C D | The door builds the conversation's Markdown itself (`door.rs:237`). Any refusal becomes its own 404 "No such conversation". |
| `DELETE /api/conversations/{name}` | `door.rs:398` | 1 (Saved Delete) | T | |
| `GET /api/export/{conversation}` | `door.rs:403` | 2 (Settings SiteUrl, Export) | J D O | The door brings the site address from one part to another. "" if it does not answer. A download, or JSON for the print form. |

### Feedback (`routes/feedback.py`)

| Address | Where | Msgs (ports) | Class | What is not translation |
|---|---|---|---|---|
| `POST /api/feedback` | `door_library.rs:88` | 1 (Feedback Message) | D C K | An unknown kind becomes "other". The door writes an entry to `feedback.md`: one-line text, the answer cut to 600 characters, the conversation name checked for its form. |
| `POST /api/answer-feedback` | `door_library.rs:112` | 1 (Feedback Note) | D C K | Only "1"–"5" counts as a rating. The reply's `at` is the door's own clock, not the part's, and its text is tidied by the door. Writes to `feedback.md`. |
| `GET /api/answer-feedback` | `door_library.rs:139` | 1 (Feedback OnAnswer) | T | |
| `GET /api/my-feedback` | `door_library.rs:139` | 1 (Feedback Mine) | T | |

### The library and the Bible (`routes/library.py`)

| Address | Where | Msgs (ports) | Class | What is not translation |
|---|---|---|---|---|
| `GET /api/shelves` | `door_books.rs:225` | 1 (Works Shelves) | T | Status from the `door_books` table. |
| `GET /api/library` | `door_books.rs:226`, then `:77` | 1 (Works Library) | T | |
| `GET /api/node/{id}` | `door_books.rs:227`, then `:88` | 1 (Works Passage) | T | Adds a constant `compare: []`, and leaves out prev/next for a whole work. Counted as reshaping. |
| `GET /api/glossary` | `door_books.rs:228`, then `:105` | 1 (Works GlossaryTerms) | C | Drops a term whose short definition is not among its definitions, and picks out that definition. |
| `GET /api/glossary/{id}` | `door_books.rs:229`, then `:117` | 1 (Works GlossaryEntry) | C | Keeps only the related terms marked as shown. |
| `GET /api/search` | `door_books.rs:230`, then `:126` | 1 (LibrarySearch Scripture or Search) | D C | Chooses the Scripture or the library search by `shelf`, and where to search by the order of four parameters. Defaults 25 and 3. The reply's `query` is tidied and cut to 300 characters by the door. |
| `GET /api/bible/books` | `door_books.rs:231` | 1 (Bible BookNames) | T | |
| `GET /api/bible/outline` | `door_books.rs:232` | 1 (Bible Outline) | T | |
| `GET /api/bible/find` | `door_books.rs:233`, then `:180` | 1–2 (Bible Understand, then Finder Find if the first refuses) | S D C | Falls back to a second message when the first refuses. Finder has a daily limit, so it changes a count, which makes it S (unsure: this assumes Find counts towards the limit, as `ADDRESSES.md` says). 429 if the refusal contains "today", otherwise the door's own 404 sentence. The description is cut to 200 characters. |
| `GET /api/bible` | `door_books.rs:234`, then `:165` | 1 (Bible Chapter) | C | Splits the verses into the Bible's own and those taken from another, and lists the highlighted ones. |
| `GET /api/commentary` | `door_books.rs:235` | 1 (Bible WrittenOn) | T | |
| `GET /api/standards` | `door_books.rs:236` | 1 (Bible Standards) | T | |
| `GET /api/proofs/{id}` | `door_books.rs:237` | 1 (Bible Proofs) | T | |
| `GET /api/cited` | `door_names.rs:44`, then `:68` | 1 (Bible CitedBy) | D | A bad `k` gets the door's own 422. Defaults: kind "all", k 3. |
| `GET /api/crossrefs` | `door_library.rs:150` | 0 | N D | The door's own 501 "not in the new version yet". Only after sign-in: 401 without a cookie. |
| `GET /api/harmony/overview` | `door_library.rs:150` | 0 | N D | As above. |
| `GET /api/harmony/{id}` | `door_library.rs:150` | 0 | N D | As above. |
| `GET /api/names` | `door_names.rs:26` | 1 (Names Search) | T | Status from the `door_names` table. |
| `GET /api/people` | `door_names.rs:27` | 1 (Names People) | T | |
| `GET /api/person/{name}` | `door_names.rs:28` | 1 (Names Family) | T | |
| `GET /api/person/{id}/page` | `door_names.rs:29` | 1 (Names PersonPage) | C | Splits the dictionary entries into two lists by whether they carry a meaning (`door_names.rs:161`). A filter, so C, but only just. |
| `GET /api/places` | `door_names.rs:30` | 1 (Names PlacesFor) | T | |
| `GET /api/place/{id}` | `door_names.rs:31` | 1 (Names Place) | T | |
| `GET /api/place/{id}/page` | `door_names.rs:32` | 1 (Names PlacePage) | C | The same split of entries as the person page. |
| `GET /api/events` | `door_names.rs:33` | 1 (Names EventsFor) | D | A year that is not a number gets the door's own 422. |
| `GET /api/event/{id}` | `door_names.rs:42` | 1 (Names Event) | T | |
| `GET /api/chapter-names` | `door_names.rs:43` | 1 (Names InPassage) | T | |

### Study aids (`routes/summaries.py`)

| Address | Where | Msgs (ports) | Class | What is not translation |
|---|---|---|---|---|
| `GET /api/summary` | `door_aids.rs:84` | 1 (ChapterSummary Look) | D | The door parses the reference itself and refuses with its own 400 "Not a Bible chapter". The comment says the book comes back as Theo names it, but the code gives the book as it was asked for. |
| `POST /api/summary` | `door_aids.rs:100`, stream at `:41` | 1, then polling (ChapterSummary Get, then Follow again and again) | S D O | Follow uses the writing named in the first reply, which may have started writing. The door's own 400 for a bad reference. A stream. |
| `POST /api/explain` | `door_aids.rs:106` | 1, then polling (Explanation Explain, then Follow) | S O | As above, without a refusal of the door's own. |
| `GET /api/intro` | `door_aids.rs:112` | 1 (Introduction Read) | T | |

### Public links (`routes/public.py`)

| Address | Where | Msgs (ports) | Class | What is not translation |
|---|---|---|---|---|
| `GET /api/public/preview` | `door_public.rs:77` | 1 (Link Preview) | T | 409 or 404 chosen by the refusal's words. |
| `POST /api/public` | `door_public.rs:84` | 2 (Link Make, Settings SiteUrl) | S J D | The door checks the body (types, at most 100 and 5,000 characters) and refuses with its own 422. Asks for the site address only after the link is made, so it is S only in that sense (unsure). The address falls back to the Host header. |
| `GET /api/public/mine` | `door_public.rs:96` | 2 (Link Mine, Settings SiteUrl) | J D | Joins two answers and adds the reader's name and id from the account. The address falls back to the Host header. |
| `DELETE /api/public/{key}` | `door_public.rs:100` | 1 (Link TakeDown) | T | Every refusal becomes a 404. |
| `GET /api/library/public` | `door.rs:294`, then `door_public.rs:68` and `door_books.rs:77` | 1 (Works Library) | D | The door supplies a made-up reader (id 0, not the owner) for a visitor. Unsure whether this is D or translation. |
| `GET /api/public/featured` | `door.rs:294`, then `door_public.rs:62` | 1 (Link Examples) | T | |
| `GET /pub/{key}` | `door.rs:251`, then `door_public.rs:312` | 2 (Link Page, Settings SiteUrl) | J C D K O | The door builds a whole HTML page: Markdown to HTML, raw HTML shown as text, picture frames put in, its own CSS. 410 if the page was deleted, and its own 404 HTML page for any refusal. Reads the front end's manifest from disk. |
| `GET /pub/{key}/picture/{n}` | `door_public.rs:317` | 0–1 (Link Picture) | C D K O | Its own 404 with no front end or a number that is not one (no message then). Builds an HTML frame. Reads the manifest. |
| `GET /api/public/{key}/places` | `door.rs:296`, then `door_pictures.rs:21` | 1 (Link Look) | T | Status by words: 404 or 403 here, otherwise the `door_names` table. Only matches with no sign-in step. |
| `GET /api/public/{key}/place/{id}` | `door_pictures.rs:22` | 1 (Link Look) | T | As above. |
| `GET /api/public/{key}/person/{name}` | `door_pictures.rs:23` | 1 (Link Look) | T | As above. |
| `GET /api/public/{key}/events` | `door_pictures.rs:24` | 1 (Link Look) | T | As above. |
| `GET /api/public/{key}/event/{id}` | `door_pictures.rs:25` | 1 (Link Look) | T | As above. |

### The rest (`api.py`, `llm/llmproxy.py`)

| Address | Where | Msgs (ports) | Class | What is not translation |
|---|---|---|---|---|
| `ANY /llm/{sid}/{path}` | not answered. It falls to `door.rs:256`, then `http.rs:253` | 0 | (not counted) | Not built. A GET gets the pages' first page, and anything else gets a 405. |
| `GET /assets/{file}` | `door.rs:256`, then `http.rs:267-277` | 0 | N K O | A file from disk, cached for a year. A missing file gets a 404. |
| `GET /{anything else}` | `door.rs:256`, then `http.rs:253`. For `/api/...`: `http.rs:72` by way of `door_library.rs:151`, `door_admin.rs:202` or `door_public.rs:104` | 0 | N K O D | A file or `index.html` from disk, 405 for anything but GET. An unknown `/api/` address gets 404 or 405, but only after sign-in: 401 without a cookie. That differs from `ADDRESSES.md`, which says 404 or 405. |

### Answered by the door but not in the original

| Address | Where | Msgs (ports) | Class | What is not translation |
|---|---|---|---|---|
| `GET /api/health` | `door.rs:271` | 0 | N | Always `{ok: true}`. |
| `GET /api/setup` | `door.rs:273` | 0 | N O | The host's own HTML page. |
| `POST /api/setup` | `door.rs:274` | 6–7 (Account Owner, Account Create, Session, Usage, Overview, Preference ×1–2) | S J D O | Asks whether there is an owner, refuses with its own 403 if there is, then creates the account and signs it in. Sets a cookie. |

### Where the code and `ADDRESSES.md` differ

- `ANY /llm/...` is listed as missing. In the code no door arm answers it: the pages' catch-all gives the first page to a GET.
- An unknown `/api/` address. `ADDRESSES.md` says 404 for a GET and 405 otherwise. That is true only with a valid cookie; without one the door gives 401 "Please sign in." first (`door.rs:305`). The same holds for the 501 of crossrefs and harmony.
- `GET /api/summary`. A comment says the book comes back as Theo names it, but the code gives the book as asked (`door_aids.rs:88-89`).
- `door.rs:12` refers to `STATUS.md` for the list of addresses. The list is in `ADDRESSES.md`.
- Everything else in `ADDRESSES.md` has a matching arm in the code.
