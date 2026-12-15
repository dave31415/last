"""Introductions to the books of the Bible, shown at the start of each book in the Bible reader:
author and date, first readers and setting, structure, themes, key passages, and how the book
points to Christ, like the introduction to a book in a study Bible.

Each is written once, ahead of time, by the owner (`theo intros write`, or Write again on the admin
page): never on a reader's click. One call to config.NOTES_MODEL, no tools, from the library's own
introductions to the book (st.index.query.book_introductions: the commentators' Arguments,
Prefaces and Introductions, and Smith's and Easton's dictionary entries), each source a share of
TOTAL_WORDS, and JFB's division of the book into sections, which the Structure follows so that the
66 are divided alike. Works whose licence keeps their text from the model, and works not shown to
everyone, are left out: an introduction is shared by every reader.

Every verse range in Structure and Key passages must be a real passage of the book (check); one
that fails is written again once, and kept with its problems (`theo intros list` shows them). Kept in
data/app.db (table book_intros) under VERSION; the cost is logged as kind `intro`.
"""

from __future__ import annotations

import asyncio
import json
import logging
import re
import sqlite3
import tempfile
from datetime import datetime, timezone
from urllib.parse import quote

from claude_agent_sdk import AssistantMessage, ClaudeAgentOptions, ResultMessage, TextBlock, query

from st import bible, catalog, licence
from st.index import query as Q
from st.index.scripture import outline
from theo import config
from theo.llm import costs
from theo.scripture.summaries import short_name
from theo.store import AppDb

log = logging.getLogger("theo.intros")

# Raise when PROMPT changes: introductions kept under an older one are no longer shown.
VERSION = 1

# How much of the library's introductions one call reads: all of most books', and a share of each
# source for the longest (Calvin's Psalms preface, Westcott's essays on Hebrews).
TOTAL_WORDS = 25_000
MIN_SHARE = 2_500

PROMPT = """You write the introduction to one book of the Bible for a church's adult Bible study,
like the introduction to each book in a good study Bible. You are given what the library's
commentators and Bible dictionaries say about the book as a whole. Write from these sources only:
add nothing of your own, and no other scholarship.

Write Markdown in exactly this order, each part starting with its label in bold:

**Author and date.** Who wrote the book, when and where.
**First readers and setting.** Who it was first written for, and the circumstances.
**Structure.** Then a list of the book's main divisions, four to eight of them, in order and
together covering the whole book, one per line:
- 1:1–17 · Greeting and the theme of the letter
Each is the verses (chapter:verse, or whole chapters as 1–11), without the book's name, then " · "
and a few words. {structure}
**Themes.** The three to five main themes, in a short paragraph.
**Key passages.** Four to seven passages on one line, separated by " · ", each the verses (as in
Structure) and a few words in brackets: 1:16–17 (the gospel, God's power to save) · 3:21–26 (…)
**Christ in {book}.** How the book points to Christ, following the Reformed reading of the
sources (Calvin and Henry first): at most 120 words.
*Where they differ:* Only if the sources disagree about the author, the date or the setting: one
or two sentences saying who holds which view, without taking sides. Leave it out if they agree.

- End each point with whose it is, in brackets, by the short names the sources are headed with:
  (Calvin; JFB). Where the sources disagree on the author or the date, give each view with its
  holders; don't decide between them.
- Plain modern English. Explain a theological term in a few words when you use one. No Greek or
  Hebrew.
- About 450 to 600 words in all. No title, no closing summary, nothing about these instructions
  or the sources you were given."""

STRUCTURE_FROM_JFB = """Make the divisions from JFB's sections of the book (listed first below):
group consecutive sections under one heading of your own words, keeping their verse ranges, and
say so after the label: **Structure.** (after JFB). But where the book has a division of its own
that the sources describe (the Psalms' five books), use that, and name whose account it is."""
STRUCTURE_FROM_SOURCES = """If the sources outline the book differently, follow the fullest outline
and name whose it is in brackets after the label: **Structure.** (JFB)"""

# A verse range as the introductions give them: "1:18–3:20", "8:28–39", "1–11", "119".
RANGE = r"\d+(?::\d+)?(?:\s*[–-]\s*\d+(?::\d+)?)?"
LABEL = re.compile(r"^\s*(?:\*\*|\*)([^*]+?)[.:]?(?:\*\*|\*)", re.M)


def withheld() -> set[str]:
    """Works an introduction may not draw on: those whose licence keeps their text from the model,
    and those not shown to every reader (st.licence)."""
    return {w for w in catalog.entries() if not licence.may_send(w, "answering_model")} | licence.hidden(owner=False)


def title(book: str) -> str:
    """How the reader names the book: 'Romans', '1 Corinthians', 'Psalms', 'Revelation'."""
    return "Psalms" if book == "Psalms" else bible.DISPLAY[book]


def book_of(name: str) -> str | None:
    """A book's st.bible.BOOKS name from how it is written ('Romans', '1 Cor', 'Psalm'), or None."""
    return bible.book_name(name.strip())


def gather(db: sqlite3.Connection, book: str, jfb_outline: bool = True) -> tuple[list[dict], str]:
    """The library's introductions to the book: (sources, as the reader lists them; the text for
    the model, each work's together, cut to its share of TOTAL_WORDS, after JFB's sections). Each
    source's kind: intro, dictionary, or outline (JFB's sections, at his node for the book)."""
    found = Q.book_introductions(db, book)
    items = [r | {"kind": "intro"} for r in found["intros"]] + [r | {"kind": "dictionary"} for r in found["dictionary"]]
    outline_used = jfb_outline and found["sections"]
    by_work: dict[str, list[dict]] = {}
    for i in items:
        by_work.setdefault(i["work_id"], []).append(i)
    share = max(MIN_SHARE, TOTAL_WORDS // max(1, len(by_work)))
    blocks = []
    if outline_used:
        blocks.append("## JFB's sections of the book\n" + "\n".join(f"- {s} · {t}" for s, t in found["sections"]))
    for work_items in by_work.values():
        first = work_items[0]
        words: list[str] = []
        for i in work_items:
            for row in Q.subtree(db, i["id"]):
                if row["heading"]:
                    words += ["\n\n#", *row["heading"].split(), "\n"]
                words += (row["text"] or "").split()
            if len(words) >= share:
                words = words[:share] + ["[…]"]
                break
        what = "dictionary entry" if first["kind"] == "dictionary" else "introduction"
        blocks.append(f"## {short_name(first['author'])}: {first['author']}, {first['work']} ({what})\n"
                      + re.sub(r" ?\n ?", "\n", " ".join(words)).strip())
    sources = sources_of(items)
    if outline_used:                            # JFB's sections, which the Structure follows
        w = Q.work(db, "jfb")
        sources.append({"id": found["sections_node"], "author": w["author"] if w else "", "name": "JFB",
                        "work": w["title"] if w else "", "heading": "Sections of the book", "kind": "outline"})
    return sources, "\n\n".join(blocks)


def sources_of(items: list[dict]) -> list[dict]:
    return [{"id": i["id"], "author": i["author"], "name": short_name(i["author"]), "work": i["work"],
             "heading": i["heading"], "kind": i["kind"]} for i in items]


# ---- checking and linking the verse ranges

def _parts(text: str) -> dict[str, str]:
    """The introduction's parts by label ('structure', 'key passages', …): the text after each."""
    marks = [(m.group(1).strip().lower(), m.start(), m.end()) for m in LABEL.finditer(text)]
    return {label: text[end:(marks[i + 1][1] if i + 1 < len(marks) else len(text))]
            for i, (label, _, end) in enumerate(marks)}


def ranges(text: str) -> list[str]:
    """The verse ranges given in Structure and Key passages, as written."""
    parts = _parts(text)
    out = re.findall(rf"^\s*[-*]\s*({RANGE})\s*·", parts.get("structure", ""), re.M)
    out += re.findall(rf"(?:^|·)\s*({RANGE})(?=\s*[(·]|\s*$)", parts.get("key passages", "").strip(), re.M)
    return out


def reference(rng: str, book: str) -> str:
    """The range as a reference: "Romans 1:18–3:20"; in a book of one chapter, "5–16" is verses
    ("Jude 1:5–16")."""
    if book in bible.ONE_CHAPTER and ":" not in rng:
        rng = f"1:{rng}"
    return f"{title(book)} {rng}"


def in_book(rng: str, book: str, verses: list[int]) -> bool:
    """Whether "1:18–3:20" (or "1–11") is a passage of the book. verses[i]: the verses in chapter i+1."""
    try:
        refs = bible.parse(reference(rng, book))
    except ValueError:
        return False
    for r in refs:
        if r.book != book or not 1 <= r.ch1 <= r.ch2 <= len(verses):
            return False
        for ch, v in ((r.ch1, r.v1), (r.ch2, r.v2)):
            if v is not None and not 1 <= v <= verses[ch - 1]:
                return False
        if (r.ch1, r.v1 or 0) > (r.ch2, r.v2 or 999):
            return False
    return True


def check(text: str, book: str, verses: list[int]) -> list[str]:
    """What is wrong with an introduction: a missing part, or a range not in the book. [] if nothing."""
    parts = _parts(text)
    problems = [f"No {p} part." for p in ("structure", "key passages") if p not in parts]
    structure = re.findall(rf"^\s*[-*]\s*({RANGE})\s*·", parts.get("structure", ""), re.M)
    if "structure" in parts and len(structure) < 3:
        problems.append("The Structure has fewer than three divisions with verses.")
    problems += [f"{title(book)} {r} isn't in the book." for r in ranges(text) if not in_book(r, book, verses)]
    return problems


def linked(text: str, book: str) -> str:
    """The introduction with its Structure and Key passages ranges as links that open the reader
    there (`#read:Romans 1:18–3:20`, Markdown.tsx)."""
    def link(m: re.Match) -> str:
        rng = m.group(2)
        return f"{m.group(1)}[{rng}](#read:{quote(reference(rng, book))})"
    parts = _parts(text)
    out = text
    for label, pattern in (("structure", rf"(^\s*[-*]\s*)({RANGE})(?=\s*·)"),
                           ("key passages", rf"((?:^|·)\s*)({RANGE})(?=\s*[(·]|\s*$)")):
        body = parts.get(label)
        if body:
            out = out.replace(body, re.sub(pattern, link, body, flags=re.M), 1)
    return out


# ---- writing

def _options(system: str) -> ClaudeAgentOptions:
    return ClaudeAgentOptions(
        model=config.NOTES_MODEL, system_prompt=system, tools=[], setting_sources=[], max_turns=1,
        cwd=tempfile.gettempdir(),             # outside the repo, so no project files are picked up
        # one call at the plain input price, as for the chapter summaries (theo.scripture.summaries)
        env={"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_PROMPT_CACHING": "1",
             "CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS": "1"})


async def _ask(app: AppDb, system: str, prompt: str) -> str:
    """One call to the model, its cost logged as kind `intro`."""
    parts: list[str] = []
    async for msg in query(prompt=prompt, options=_options(system)):
        if isinstance(msg, AssistantMessage):
            parts += [b.text for b in msg.content if isinstance(b, TextBlock)]
        elif isinstance(msg, ResultMessage) and msg.usage:
            costs.record(app, {"kind": "intro"}, config.NOTES_MODEL, msg.usage)
    return "".join(parts).strip()


def prompts(db: sqlite3.Connection, book: str, jfb_outline: bool = True) -> tuple[list[dict], str, str]:
    """(sources, system prompt, prompt) for the book; no sources: ([], "", "")."""
    sources, text = gather(db, book, jfb_outline)
    if not sources:
        return [], "", ""
    jfb = jfb_outline and "## JFB's sections" in text
    system = PROMPT.replace("{structure}", STRUCTURE_FROM_JFB if jfb else STRUCTURE_FROM_SOURCES) \
                   .replace("{book}", title(book))
    return sources, system, f"The introduction to {title(book)}, from these sources:\n\n{text}"


async def write(app: AppDb, db: sqlite3.Connection, book: str, jfb_outline: bool = True) -> dict:
    """Write the book's introduction and keep it (replacing one kept under this VERSION); an
    introduction whose check fails is written again once, then kept with its problems. Returns
    what was kept. ValueError if the library has no introduction to the book."""
    sources, system, prompt = prompts(db, book, jfb_outline)
    if not sources:
        raise ValueError(f"The library has no introduction to {title(book)}.")
    verses = next(b["verses"] for b in outline(db) if b["name"] == bible.DISPLAY[book])
    text, problems = "", ["not written"]
    for _ in range(2):
        text = await _ask(app, system, prompt)
        problems = check(text, book, verses) if text else ["The model wrote nothing."]
        if not problems:
            break
        log.warning("%s: %s", book, "; ".join(problems))
    if not text:
        raise RuntimeError(f"The model wrote nothing for {title(book)}.")
    keep(app, book, text, sources, problems)
    return saved(app, book, hidden_too=True) or {}


def keep(app: AppDb, book: str, text: str, sources: list[dict], problems: list[str]) -> None:
    with app.connect() as db:
        sql = "INSERT OR REPLACE INTO book_intros VALUES (?,?,?,?,?,?,?,0)"
        db.execute(sql, (book, VERSION, text, json.dumps(sources), config.NOTES_MODEL,
                         datetime.now(timezone.utc).isoformat(), json.dumps(problems)))


async def write_many(app: AppDb, db: sqlite3.Connection, books: list[str], at_once: int = 3,
                     done=None) -> dict[str, str]:
    """Write several books' introductions, `at_once` at a time. done(book, record or error text):
    called as each finishes. Returns book -> error, for those that failed."""
    gate = asyncio.Semaphore(at_once)
    failed: dict[str, str] = {}

    async def one(book: str) -> None:
        async with gate:
            try:
                r = await write(app, db, book)
                if done:
                    done(book, r)
            except Exception as e:                 # one book's failure doesn't stop the rest
                failed[book] = f"{type(e).__name__}: {e}"
                log.exception("%s failed", book)
                if done:
                    done(book, failed[book])
    await asyncio.gather(*(one(b) for b in books))
    return failed


# ---- what is kept

def _record(row) -> dict:
    return {"book": row["book"], "title": title(row["book"]), "text": row["text"],
            "sources": json.loads(row["sources"]), "model": row["model"], "created": row["created"],
            "problems": json.loads(row["problems"]), "hidden": bool(row["hidden"])}


def saved(app: AppDb, book: str, hidden_too: bool = False) -> dict | None:
    """The book's introduction under this VERSION, with its ranges linked; None if there is none
    (or it is hidden, unless hidden_too)."""
    with app.connect() as db:
        sql = "SELECT * FROM book_intros WHERE book=? AND version=?"
        row = db.execute(sql, (book, VERSION)).fetchone()
    if row is None or (row["hidden"] and not hidden_too):
        return None
    r = _record(row)
    return r | {"text": linked(r["text"], book)}


def all_saved(app: AppDb) -> list[dict]:
    """Every introduction under this VERSION, in the Bible's order (theo intros list)."""
    with app.connect() as db:
        sql = "SELECT * FROM book_intros WHERE version=?"
        rows = db.execute(sql, (VERSION,)).fetchall()
    order = {name: i for i, (name, _) in enumerate(bible.BOOKS)}
    return sorted((_record(r) for r in rows), key=lambda r: order.get(r["book"], 99))


def set_hidden(app: AppDb, book: str, hidden: bool) -> bool:
    with app.connect() as db:
        sql = "UPDATE book_intros SET hidden=? WHERE book=? AND version=?"
        return bool(db.execute(sql, (int(hidden), book, VERSION)).rowcount)


# ---- copying them to another Theo (deploy/push-intros.sh)

FIELDS = ("book", "text", "sources", "model", "created", "problems", "hidden")


def export(app: AppDb) -> dict:
    """Every introduction under this VERSION as it is stored (text unlinked), to copy to another
    Theo's data/app.db with import_(): {"version", "intros": [...]}."""
    with app.connect() as db:
        sql = "SELECT * FROM book_intros WHERE version=?"
        rows = db.execute(sql, (VERSION,)).fetchall()
    return {"version": VERSION, "intros": [{k: row[k] for k in FIELDS} for row in rows]}


def import_(app: AppDb, data: dict, replace: bool = False) -> dict[str, list[str]]:
    """Add export()'s introductions to this app.db. A book already written here is left as it is
    unless replace. Refuses another VERSION's (written by another prompt). Returns the books
    added, replaced and skipped."""
    if data.get("version") != VERSION:
        raise ValueError(f"These introductions are version {data.get('version')}; this Theo's are {VERSION}.")
    done: dict[str, list[str]] = {"added": [], "replaced": [], "skipped": []}
    with app.connect() as db:
        for r in data["intros"]:
            if r["book"] not in dict(bible.BOOKS):
                raise ValueError(f"Not a book of the Bible: {r['book']!r}")
            sql = "SELECT 1 FROM book_intros WHERE book=? AND version=?"
            there = db.execute(sql, (r["book"], VERSION)).fetchone() is not None
            if there and not replace:
                done["skipped"].append(r["book"])
                continue
            sql = "INSERT OR REPLACE INTO book_intros VALUES (?,?,?,?,?,?,?,?)"
            db.execute(sql, (r["book"], VERSION, r["text"], r["sources"], r["model"], r["created"],
                             r["problems"], int(r["hidden"])))
            done["replaced" if there else "added"].append(r["book"])
    return done
