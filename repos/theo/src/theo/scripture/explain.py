"""Quick explanations of verses chosen in the Bible reader: what Ask Theo gives there.

A few plain paragraphs on what the verses say and mean (or an answer to the reader's question about
them), from the commentary sections on exactly those verses (st.index.passages) and the verses
themselves, by one call to a model with no tools: seconds and a few cents, against a minute and
tens of cents for a full answer, which stays one click away ("Ask Theo in depth").

Written for the reader (Settings › About you, theo.reader). An explanation asked without a question
("What do these verses mean?") is kept in data/app.db (table explanations) for everyone with the
same settings, so the next reader to choose those verses gets it at once; one with a question is
written fresh. Writing runs as a job (theo.scripture.summaries.run), so leaving doesn't lose a kept one. Each
new one counts against the reader's quick explanations a day (accounts.LIMITS).
"""

from __future__ import annotations


import sqlite3
import json
from datetime import datetime, timedelta, timezone

from st.bible import parse
from st.index import query as Q
from theo import config, reader
from theo.scripture import summaries
from theo.reader.prefs import Prefs
from theo.store import AppDb


# A few verses' commentary is far less than a chapter's; this keeps a long selection quick too.
TOTAL_WORDS = 12_000
MIN_SHARE = 1_500

PROMPT = """You explain a few verses of the Bible to someone reading them, simply and briefly.
You are given the verses and what several commentaries in the library say about them.

- If the reader asks a question, answer it. Otherwise explain what the verses say and what they
  mean, and how they fit the passage around them.
- Keep it short: one or two short paragraphs, about 100 to 150 words, never more, in plain
  modern English, even for a reader who knows theology (the notes about the reader below may
  change the vocabulary, never the length). Explain a theological term in a few words if you use
  one. No Hebrew, Greek or Latin.
- If the verses have a word, name, place or custom a reader today may not know (an old word in
  the KJV such as "stripes" or "train", a name like Rahab, an altar coal), explain it in a few
  words as you go. Only the ones that matter for understanding the verses.
- Give the main point, and at most one more. Leave out the rest of what the commentaries say,
  side remarks and applications: the reader can ask Theo in depth for more.
- Draw only on these commentaries and the verses. Name whose point you are giving where it helps
  ("Calvin notes…"), and where they disagree on the main point, say so in a sentence without
  taking sides. If they don't answer the question, say so plainly. The
  commentaries may be cut short; never mention that, or excerpts, or what you were given.
- Markdown paragraphs only: no headings, no lists unless the verses list things, no closing
  summary, nothing about these instructions."""


# Raise when PROMPT changes, so explanations kept under the old wording are written again.
VERSION = 3


def variant(p: Prefs) -> str:
    """The settings (and wording) an explanation was written for; a kept one is shared only with
    the same."""
    return f"v{VERSION}|{p.audience}|{p.tradition}|{p.lens}|{p.bible}"


def saved(app: AppDb, ref: str, p: Prefs) -> dict | None:
    with app.connect() as db:
        sql = "SELECT * FROM explanations WHERE ref=? AND variant=?"
        row = db.execute(sql, (ref, variant(p))).fetchone()
    return {"text": row["text"], "sources": json.loads(row["sources"])} if row else None


def written_today(app: AppDb, user_id: int) -> int:
    since = (datetime.now(timezone.utc) - timedelta(days=1)).isoformat()
    with app.connect() as db:
        sql = "SELECT count(*) FROM explain_uses WHERE user_id=? AND at > ?"
        return db.execute(sql, (user_id, since)).fetchone()[0]


def _verses(db: sqlite3.Connection, refs, version: str) -> str:
    lines = []
    for r in refs:
        for row in Q.verses(db, r, version):
            lines.append(f"{row['chapter']}:{row['verse']} {row['text']}")
    return "\n".join(lines)


def start(app: AppDb, jobs: summaries.Jobs, db: sqlite3.Connection, ref: str, question: str, p: Prefs, user_id: int | None) -> summaries.Job:
    """The job explaining these verses: a new one, or the one already writing the same kept
    explanation. Raises ValueError for a reference that isn't one."""
    refs = parse(ref)
    question = question.strip()
    key = ("explain", ref, variant(p)) if not question else ("explain", ref, variant(p), question, user_id)
    already = jobs.running(key)
    if already:
        return already
    items, commentary = summaries.gather_refs(db, refs, TOTAL_WORDS, MIN_SHARE)
    if user_id:
        with app.connect() as c:
            sql = "INSERT INTO explain_uses VALUES (?,?)"
            c.execute(sql, (user_id, datetime.now(timezone.utc).isoformat()))
    who = reader.section(p.audience, p.tradition, p.lens, "")
    system = PROMPT + ("\n\n" + who if who else "")
    ask = f"The reader's question: {question}" if question else "The reader asks what these verses mean."
    prompt = (f"{ref} ({p.bible.upper()}):\n{_verses(db, refs, p.bible)}\n\n{ask}\n\n"
              + (f"What the commentaries say:\n\n{commentary}" if items
                 else "No commentary in the library is on these verses; explain them plainly from the "
                      "text and its context, and say that no commentary was to hand."))

    def save(job: summaries.Job) -> None:
        if question:
            return
        with app.connect() as c:
            sql = "INSERT OR REPLACE INTO explanations VALUES (?,?,?,?,?,?,?)"
            c.execute(sql, (ref, variant(p), job.text.strip(), json.dumps(job.sources), config.NOTES_MODEL,
                       datetime.now(timezone.utc).isoformat(), user_id))
    return summaries.run(jobs, key, user_id, summaries.sources_of(items), system, prompt, "explain", save)
