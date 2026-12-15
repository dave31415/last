"""Searching a reader's saved conversations: their questions, the answers and the sources cited.

The index is two tables in app.db (conversation_fts, conversation_indexed: see app.sql), owned by
this module. refresh() brings it up to date with the conversations folder: a file new or changed
since it was indexed (or whose owner or Terse versions changed) is indexed again, and a file gone is
dropped. The route calls it before searching, at most every REFRESH_SECONDS, so a conversation
saved a moment ago is found without the Stop hook having to know about the index.

Each row is one question as the saved conversation shows it (theo.chat.saved): its number (turn)
is where the conversation opens. From the transcript where it is kept, with Go deeper's answer
folded into the question it went deeper on; otherwise from the Markdown's own turns, as the
browser splits them. The answer indexed is the Regular one, with the Extended and Terse versions
kept, so a word from any of them is found."""

from __future__ import annotations

import re
import sqlite3
from pathlib import Path

from st import conversation
from theo import public
from theo.chat import summarize as summarizer
from theo.store import AppDb

REFRESH_SECONDS = 30
LIMIT = 50
# The marks snippet() puts around a matched word; the browser turns them into emphasis.
MARK_START, MARK_END = "\x02", "\x03"
# The headings an answer's Sources and "Beyond your library" start with (as web/src/sections.ts).
SOURCES = re.compile(r"^\s*(?:\*\*Sources:?\*\*:?|#{2,4} Sources)\s*$", re.I)
BEYOND = re.compile(r"^\s*(?:\*\*Beyond your library[.:]?\*\*[.:]?|#{2,4} Beyond your library)", re.I)
# How conversation.render separates turns, and how the browser splits a Markdown-only one.
TURN_BREAK = re.compile(r"\n---\n\n(?=## )")
MARKUP = re.compile(r"\*+|`|^#+ |\]\([^)]*\)|\[", re.M)     # Markdown's emphasis, code and links, in a snippet
WORD = re.compile(r"[\w’']+", re.UNICODE)


def _split(answer: str) -> tuple[str, str]:
    """(the answer, its Sources section)."""
    main: list[str] = []
    sources: list[str] = []
    into = main
    for line in answer.splitlines():
        if SOURCES.match(line):
            into = sources
            continue
        if BEYOND.match(line):
            into = main
        into.append(line)
    return "\n".join(main).strip(), "\n".join(sources).strip()


def _from_transcript(path: Path, terse: dict[str, dict]) -> list[dict]:
    """The turns of a conversation from its transcript, as theo.chat.saved shows them."""
    out: list[dict] = []
    for t in conversation.parse(path)[1]:
        answer, sources = _split("\n\n".join(t["answer"]).strip())
        if t["q"].startswith(public.DEEPER) and out:
            if answer:
                out[-1]["answer"] += "\n\n" + answer
                out[-1]["sources"] += "\n" + "\n".join([sources, *t["read"]])
            continue
        q = t["q"].strip()
        kept = terse.get(q)
        out.append({"turn": len(out), "question": q,
                    "answer": answer + ("\n\n" + kept["text"] if kept else ""),
                    "sources": "\n".join([sources, *t["read"]]).strip()})
    return out


def _question(chunk: str) -> tuple[str, str]:
    """A Markdown turn's (question, the rest): "## question", or "## Question" and a quote."""
    head, _, rest = chunk.partition("\n")
    q = head[3:].strip()
    if q == "Question":
        lines = rest.lstrip("\n").splitlines()
        quoted = [line[1:].strip() for line in lines if line.startswith(">")]
        rest = "\n".join(lines[len(quoted):])
        q = " ".join(quoted)
    return q, rest


def _from_markdown(text: str) -> list[dict]:
    """The turns of a conversation whose transcript is gone, numbered as the browser shows them
    (web/src/components/AnswerView.tsx: SavedConversation). An old file without turn breaks is
    one turn, its title the question."""
    title, *chunks = TURN_BREAK.split(text)
    if not chunks:
        head, _, body = title.partition("\n")
        chunks, title = [f"## {head.lstrip('# ').strip()}\n{body}"], ""
    out: list[dict] = []
    for i, chunk in enumerate(chunks):
        q, rest = _question(chunk.strip())
        passages = re.findall(r"<details><summary>Passages read</summary>(.*?)</details>", rest, re.S)
        answer, sources = _split(re.sub(r"<details>.*?</details>", "", rest, flags=re.S))
        sources = "\n".join([sources, *passages]).strip()
        if q.startswith(public.DEEPER) and out:
            out[-1]["answer"] += "\n\n" + answer
            out[-1]["sources"] += "\n" + sources
            continue
        out.append({"turn": i, "question": q, "answer": answer, "sources": sources})
    return out


def _title(text: str, path: Path) -> str:
    first = text.split("\n", 1)[0].strip()
    return first[2:] if first.startswith("# ") else path.stem


def refresh(app: AppDb, claude_home: Path, folder: Path, sessions: dict[str, str],
            owners: dict[str, int]) -> int:
    """Bring the index up to date with the conversations in `folder`. sessions: Claude Code session
    ID -> file name (st.conversation.saved_sessions); owners: session ID -> user ID
    (theo.accounts.chat_users), unknown for a conversation from before accounts. Returns how many
    files were indexed again or dropped."""
    by_name = {name: sid for sid, name in sessions.items()}
    files = {p.name: p for p in folder.glob("*.md")} if folder.is_dir() else {}
    with app.connect() as db:
        sql = "SELECT name, stamp FROM conversation_indexed"
        have = dict(db.execute(sql).fetchall())
    changed = 0
    for name in set(have) - set(files):
        with app.connect() as db:
            _drop(db, name)
        changed += 1
    for name, path in files.items():
        sid = by_name.get(name)
        terse = summarizer.kept(app, sid) if sid else {}
        owner = owners.get(sid or "")
        try:
            stamp = f"{path.stat().st_mtime}|{owner}|{len(terse)}"
            if have.get(name) == stamp:
                continue
            text = path.read_text(encoding="utf-8")
        except OSError:
            continue
        transcript = public.transcript(claude_home, sid) if sid else None
        turns = (_from_transcript(transcript, terse) if transcript else []) or _from_markdown(text)
        with app.connect() as db:
            _drop(db, name)
            sql = ("INSERT INTO conversation_fts (question, answer, sources, name, turn, user_id, date) "
                   "VALUES (?, ?, ?, ?, ?, ?, ?)")
            db.executemany(sql, [(t["question"], t["answer"], t["sources"], name, t["turn"], owner, name[:10])
                                 for t in turns])
            sql = "INSERT INTO conversation_indexed (name, stamp, title) VALUES (?, ?, ?)"
            db.execute(sql, (name, stamp, _title(text, path)))
        changed += 1
    return changed


def _drop(db: sqlite3.Connection, name: str) -> None:
    sql = "DELETE FROM conversation_fts WHERE name = ?"
    db.execute(sql, (name,))
    sql = "DELETE FROM conversation_indexed WHERE name = ?"
    db.execute(sql, (name,))


def forget(app: AppDb, name: str) -> int:
    """Drop a deleted conversation (its file name) from the index. Returns the questions dropped."""
    with app.connect() as db:
        sql = "SELECT COUNT(*) FROM conversation_fts WHERE name = ?"
        n = db.execute(sql, (name,)).fetchone()[0]
        _drop(db, name)
    return n


def fts_query(q: str, questions_only: bool = False) -> str | None:
    """The reader's words as an FTS5 query: each word quoted, so no character they type is read as
    FTS syntax, and all of them required. The last word is a prefix while it is being typed (no
    space after it yet). None if there are no words."""
    words = [w for w in WORD.findall(q) if w.strip("’'")]
    if not words:
        return None
    terms = [f'"{w}"' for w in words]
    if not q[-1:].isspace():
        terms[-1] += "*"
    expr = " ".join(terms)
    return f"question : ({expr})" if questions_only else expr


def search(app: AppDb, q: str, user_id: int | None, owner: bool, questions_only: bool = False,
           since: str = "", until: str = "", limit: int = LIMIT) -> list[dict]:
    """The questions matching q in the conversations of user_id (and, for the owner, those whose
    owner isn't known: from before accounts), best first and the newest first among equals.
    since/until: dates (YYYY-MM-DD) the conversation was started on or between. Each result:
    {name, title, date, turn, question, snippet, marks}: the snippet (of the answer, or of its
    sources) with MARK_START/MARK_END around each matched word, and marks the words matched (to
    emphasise in the question, and to highlight when it is opened)."""
    match = fts_query(q, questions_only)
    if match is None:
        return []
    sql = ("SELECT f.name, c.title, f.date, f.turn, f.question, "
           "snippet(conversation_fts, 1, char(2), char(3), '…', 24) AS answer, "
           "snippet(conversation_fts, 2, char(2), char(3), '…', 16) AS sources, "
           "highlight(conversation_fts, 0, char(2), char(3)) AS asked "
           "FROM conversation_fts f JOIN conversation_indexed c ON c.name = f.name "
           "WHERE conversation_fts MATCH ? "
           "AND (f.user_id = ? OR (f.user_id IS NULL AND ?)) "
           "AND f.date >= ? AND (? = '' OR f.date <= ?) "
           "ORDER BY bm25(conversation_fts, 3.0, 1.0, 1.0), f.date DESC, f.turn LIMIT ?")
    args = (match, user_id, int(owner), since, until, until, limit)
    try:
        with app.connect() as db:
            rows = db.execute(sql, args).fetchall()
    except sqlite3.OperationalError:          # a query FTS5 still refuses: nothing found
        return []
    marked = re.compile(f"{MARK_START}(.*?){MARK_END}", re.S)
    out = []
    for r in rows:
        # the answer where it matched, else the sources, else the answer's beginning (the question
        # matched, and is shown as well)
        snippet = next((x for x in (r["answer"], r["sources"]) if MARK_START in x), r["answer"])
        marks = {m.lower() for m in marked.findall(snippet + r["asked"]) if m.strip()}
        out.append({"name": r["name"], "title": r["title"], "date": r["date"], "turn": r["turn"],
                    "question": r["question"], "snippet": " ".join(MARKUP.sub("", snippet).split()),
                    "marks": sorted(marks)})
    return out
