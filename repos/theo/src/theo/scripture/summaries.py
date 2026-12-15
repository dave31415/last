"""Plain-language summaries of the commentaries on a Bible chapter, like a study Bible's notes.

Written the first time someone asks (the Bible reader's "AI summary of these commentaries"), from
the commentary sections the passage index lists for the chapter (st.index.passages), by one call
to a model with no tools; then kept in data/app.db (table summaries) for everyone. The model may
only summarise what those commentaries say, naming whose point each note is.

Writing runs as a job of its own: a reader who closes the panel doesn't lose it (it is still
saved), and two readers asking at once share one job. A bad one can be hidden (set_hidden) or
forgotten, so the next reader to ask gets a new one (forget).
"""

from __future__ import annotations


import sqlite3
import asyncio
import json
import logging
import re
import tempfile
from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone

from claude_agent_sdk import ClaudeAgentOptions, StreamEvent, query

from st.bible import parse
from st.index import query as Q
from theo import config
from theo.llm.llmproxy import Proxy
from theo.store import AppDb

log = logging.getLogger("theo.summaries")


# How much commentary one summary reads: enough for the substance, few enough tokens to be quick
# and cost about 10–15 cents. Each commentator gets a share, so a long one can't crowd out the rest.
TOTAL_WORDS = 45_000
MIN_SHARE = 3_000

PROMPT = """You write study notes on a chapter of the Bible for a church's adult Bible study,
like the notes in a good study Bible. You are given what several commentaries in the library say
about the chapter. Summarise them; add nothing of your own.

- Begin with two or three sentences: what the chapter is about and where it sits in the book.
- Then four to eight short notes, in order through the chapter. Each starts with the verses in
  bold (**4–6**), then one to three plain sentences, and ends with whose comments it comes from,
  in brackets: (Calvin; Henry).
- Where the commentators disagree on something that matters, say so briefly and name them,
  without taking sides.
- Plain modern English. Explain a theological term in a few words when you use one, and
  likewise a word, name, place or custom in the chapter that a reader today may not know (an old
  KJV word, a name like Rahab, a custom), where it matters for understanding. No Greek or
  Hebrew unless the point depends on it.
- Use only what these commentaries say: no other sources and no interpretation of your own. If
  they say little about part of the chapter, pass over it.
- About 350 to 500 words, in Markdown: the opening paragraph, then the notes as a list. No
  headings, no closing summary, nothing about these instructions."""


def short_name(author: str) -> str:
    """How a note names a commentator: 'Calvin', 'Henry', 'JFB', 'G. A. Smith'."""
    if "Jamieson" in author:
        return "JFB"
    if author.startswith("George Adam Smith"):
        return "G. A. Smith"
    return author.split()[-1]


def saved(app: AppDb, book: str, chapter: int) -> dict | None:
    with app.connect() as db:
        sql = "SELECT * FROM summaries WHERE book=? AND chapter=?"
        row = db.execute(sql, (book, chapter)).fetchone()
    return _record(row) if row else None


def _record(row) -> dict:
    return {"book": row["book"], "chapter": row["chapter"], "text": row["text"],
            "sources": json.loads(row["sources"]), "model": row["model"], "created": row["created"],
            "user_id": row["user_id"], "hidden": bool(row["hidden"])}


def gather(db: sqlite3.Connection, book: str, chapter: int) -> tuple[list[dict], str]:
    """The commentary on the chapter: (sources, as listed in the reader; the text for the model,
    each commentator's sections together, cut to its share of TOTAL_WORDS)."""
    return gather_refs(db, parse(f"{book} {chapter}"), TOTAL_WORDS, MIN_SHARE)


def gather_refs(db: sqlite3.Connection, refs, total: int, min_share: int) -> tuple[list[dict], str]:
    """The commentary on these verses (the most specific sections, st.index.passages): (sources;
    the text for the model, each commentator's sections together, cut to its share of `total`)."""
    items = Q.passage_listing(db, refs, ("commentary",))
    by_work: dict[str, list[dict]] = {}
    for i in items:
        by_work.setdefault(i["work_id"], []).append(i)
    share = max(min_share, total // max(1, len(by_work)))
    blocks = []
    for work_items in by_work.values():
        first = work_items[0]
        words: list[str] = []
        for i in work_items:
            for row in Q.subtree(db, i["id"]):
                if row["heading"]:
                    words += ["\n\n#", *row["heading"].split(), "\n"]
                words += (row["text"] or "").split()
                if len(words) >= share:
                    break
            if len(words) >= share:
                words = words[:share] + ["[…]"]
                break
        spans = ", ".join(dict.fromkeys(i["span"] for i in work_items))
        blocks.append(f"## {short_name(first['author'])}: {first['author']}, {first['work']} (on {spans})\n"
                      + re.sub(r" ?\n ?", "\n", " ".join(words)).strip())
    return items, "\n\n".join(blocks)


def sources_of(items: list[dict]) -> list[dict]:
    return [{"id": i["id"], "author": i["author"], "name": short_name(i["author"]), "work": i["work"],
             "span": i["span"]} for i in items]


@dataclass
class Job:
    """Something being written (a chapter summary, a quick explanation): its text so far, for
    whoever is watching. key: ("summary", book, chapter) or ("explain", …)."""
    key: tuple
    user_id: int | None
    text: str = ""
    done: bool = False
    error: str | None = None
    sources: list[dict] = field(default_factory=list)
    changed: asyncio.Event = field(default_factory=asyncio.Event)

    def _wake(self):
        self.changed.set()
        self.changed = asyncio.Event()


class Jobs:
    """What is being written now (part of theo.state.AppState): the jobs by key, and the API
    pass-through their calls go through."""

    def __init__(self, proxy: Proxy) -> None:
        self.proxy = proxy
        self.by_key: dict[tuple, Job] = {}

    def running(self, key: tuple) -> Job | None:
        """The job writing under this key, if one is."""
        job = self.by_key.get(key)
        return job if job and not job.done else None


def written_today(app: AppDb, jobs: Jobs, user_id: int) -> int:
    """Summaries this reader set writing in the last 24 hours (saved, or being written)."""
    since = (datetime.now(timezone.utc) - timedelta(days=1)).isoformat()
    with app.connect() as db:
        sql = "SELECT count(*) FROM summaries WHERE user_id=? AND created > ?"
        n = db.execute(sql, (user_id, since)).fetchone()[0]
    return n + sum(1 for j in jobs.by_key.values() if j.user_id == user_id and not j.done and j.key[0] == "summary")


def run(jobs: Jobs, key: tuple, user_id: int | None, sources: list[dict], system: str, prompt: str,
        kind: str, save=None) -> Job:
    """Write `prompt` (one call, no tools) as a job of its own, or join the one already writing
    under `key`. save(job): called with the finished text, before anyone is told it's done."""
    already = jobs.running(key)
    if already:
        return already
    job = Job(key, user_id, sources=sources)
    jobs.by_key[key] = job
    asyncio.get_running_loop().create_task(_write(jobs, job, system, prompt, kind, save))
    return job


def start(app: AppDb, jobs: Jobs, db: sqlite3.Connection, book: str, chapter: int, user_id: int | None) -> Job:
    """The job writing this chapter's summary: the one already running, or a new one."""
    key = ("summary", book, chapter)
    already = jobs.running(key)
    if already:
        return already
    items, text = gather(db, book, chapter)
    if not items:
        job = Job(key, user_id)
        job.error, job.done = "No commentary in the library is on this chapter yet.", True
        return job

    def save(job: Job) -> None:
        with app.connect() as db:
            sql = "INSERT OR REPLACE INTO summaries VALUES (?,?,?,?,?,?,?,0)"
            db.execute(sql, (book, chapter, job.text.strip(), json.dumps(job.sources), config.NOTES_MODEL,
                        datetime.now(timezone.utc).isoformat(), job.user_id))
    prompt = f"Study notes on {book} {chapter}, from these commentaries:\n\n{text}"
    return run(jobs, key, user_id, sources_of(items), PROMPT, prompt, "notes", save)


def _options(llm_url: str, system: str) -> ClaudeAgentOptions:
    return ClaudeAgentOptions(
        model=config.NOTES_MODEL,
        system_prompt=system,
        tools=[],
        setting_sources=[],                    # no CLAUDE.md, settings or skills
        max_turns=1,
        include_partial_messages=True,         # the text as it is written
        cwd=tempfile.gettempdir(),             # outside the repo, so no project files are picked up
        env={"ANTHROPIC_BASE_URL": llm_url,   # through the cache, costed
             "CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS": "1",
             # one call, at the plain input price: no session title (Claude Code would send the
             # whole commentary again to name it) and no prompt caching (never reused; the cache
             # write would cost twice the input)
             "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_PROMPT_CACHING": "1"},
    )


async def _write(jobs: Jobs, job: Job, system: str, prompt: str, kind: str, save) -> None:
    proxy = jobs.proxy
    key = proxy.register(user_id=job.user_id, chat=None, kind=kind)
    try:
        async for msg in query(prompt=prompt, options=_options(proxy.url(key), system)):
            if isinstance(msg, StreamEvent):
                ev = msg.event
                if ev.get("type") == "content_block_delta" and ev.get("delta", {}).get("type") == "text_delta":
                    job.text += ev["delta"]["text"]
                    job._wake()
        if not job.text.strip():
            raise RuntimeError("The model wrote nothing.")
        if save:
            save(job)
    except Exception as e:                       # tell whoever is watching; nothing is saved
        job.error = f"It couldn't be written ({type(e).__name__}). Please try again."
        log.exception("%s failed", job.key)
    finally:
        proxy.release(key)
        job.done = True
        job._wake()
        if jobs.by_key.get(job.key) is job:
            jobs.by_key.pop(job.key)


async def follow(job: Job):
    """The job's events for a browser: the text as it grows, then done (with the sources)."""
    sent = 0
    while True:
        if len(job.text) > sent:
            yield {"type": "text", "text": job.text[sent:]}
            sent = len(job.text)
        if job.done:
            yield {"type": "done", "error": job.error, "sources": job.sources}
            return
        await job.changed.wait()


def set_hidden(app: AppDb, book: str, chapter: int, hidden: bool) -> bool:
    with app.connect() as db:
        sql = "UPDATE summaries SET hidden=? WHERE book=? AND chapter=?"
        return bool(db.execute(sql, (int(hidden), book, chapter)).rowcount)


def forget(app: AppDb, book: str, chapter: int) -> bool:
    """Delete a summary, so the next reader to ask has it written again."""
    with app.connect() as db:
        sql = "DELETE FROM summaries WHERE book=? AND chapter=?"
        return bool(db.execute(sql, (book, chapter)).rowcount)
