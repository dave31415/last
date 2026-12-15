"""The library search on the Sources page: readers find passages themselves, by meaning or by
exact words, with the search the agent uses (st.index.vectors.hybrid_search), and open them at
the place. No model is called: it costs nothing and uses up no questions.

  - plain words: hybrid search (BM25 fused with the local embeddings), never reranked by Jev;
  - "quoted phrases": keywords alone (FTS5), for a remembered sentence; inside one work, `st find`;
  - a Bible reference on its own: the reader goes there instead (unless they ask otherwise);
  - the Bible shelf: the reader's Bible, by its words (query.bible_search).

Each hit carries an excerpt cut round its best sentence, with the matches marked by offsets
(st.excerpt), and the chunk it came from, which /api/node uses to open the passage there.

Searches are counted per reader, without their words (app.db `searches`), and limited per minute
(theo.state.AppState.searches_made)."""

from __future__ import annotations

import sqlite3
import time
from collections import deque
from datetime import datetime, timedelta, timezone

from st import bible
from st import excerpt as X
from st.index import query as Q
from st.index import vectors as V
from st.index.database import Connection
from theo.store import AppDb

PER_MINUTE = 60          # searches a reader may make in a minute: each embeds its query on the CPU
MOST_WORKS = 25          # works in a library-wide result
MOST_PER_WORK = 20


def allowed(made: dict[int, deque], user_id: int, now: float | None = None) -> bool:
    """Whether this reader may search now (and count this search). made: when each reader's
    searches in the last minute were (theo.state.AppState.searches_made)."""
    q, now = made.setdefault(user_id, deque()), time.time() if now is None else now
    while q and q[0] < now - 60:
        q.popleft()
    if len(q) >= PER_MINUTE:
        return False
    q.append(now)
    return True


def record(app: AppDb, user_id: int) -> None:
    """Count one search (no words are kept)."""
    sql = "INSERT INTO searches VALUES (?,?)"
    with app.connect() as db:
        db.execute(sql, (user_id, datetime.now(timezone.utc).isoformat()))


def counts(app: AppDb, days: int = 30) -> dict[int, int]:
    """Searches per reader in the last `days` days, for the admin page."""
    since = (datetime.now(timezone.utc) - timedelta(days=days)).isoformat()
    sql = "SELECT user_id, count(*) FROM searches WHERE at > ? GROUP BY user_id"
    with app.connect() as db:
        return dict(db.execute(sql, (since,)).fetchall())


def reference(q: str) -> str | None:
    """The query as a Bible reference, when it is nothing else ('Rom 8:28', 'john 3 16'): read
    forgivingly (st.bible.resolve), never by a model. A book name alone isn't one: 'Ruth' and
    'Job' are also words to search for."""
    if not any(c.isdigit() for c in q):
        return None
    found = bible.resolve(q)
    return found[0] if found else None


def _is_reference(q: str) -> bool:
    try:
        return any(c.isdigit() for c in q) and bool(bible.parse(q.strip()))
    except ValueError:
        return False


def library(db: Connection, q: str, shelf: str = "", author: str = "", work: str = "",
            within: str = "", k: int = 3, most_works: int = MOST_WORKS) -> dict:
    """Search the library (db: the index as this reader may see it). {"exact", "hits": [...]},
    the hits best first, at most k per work and from at most most_works works; with `work`, only
    that work, and with `within`, only that node or work."""
    query = X.parse(q)
    k = max(1, min(k, MOST_PER_WORK))
    works = [work] if work else None
    if author and not works:
        works = [w["id"] for w in Q.works(db) if w["author"] == author]
        if not works:
            return {"exact": query.exact, "hits": []}
    cats = [shelf] if shelf and not works else None
    if within and query.exact:
        return {"exact": True, "hits": _found(db, q, query, within, k)}
    if _is_reference(q):                            # asked to search for a reference: passages on it, then citing it
        hits = Q.search(db, q, works, within or None, k, False, cats)
    elif query.exact:
        hits = Q.search(db, X.fts(query), works, within or None, k, False, cats)
    elif not query.words:
        return {"exact": False, "hits": []}
    elif V.available(db.path):
        hits = V.hybrid_search(db, q, works, within or None, k, False, cats, keywords=X.keywords(query),
                               most_works=most_works)
    else:                                           # no vectors yet: keywords alone
        hits = Q.search(db, X.keywords(query), works, within or None, k, False, cats)
    keep: list[str] = []
    for h in hits:                                  # best first: the works in order of their best hit
        if h.work_id not in keep:
            keep.append(h.work_id)
    keep = keep[:most_works]
    return {"exact": query.exact, "hits": [_record(db, h, query) for h in hits if h.work_id in keep]}


def _record(db: Connection, h: Q.Hit, query: X.Query) -> dict:
    w = Q.work(db, h.work_id)
    chunk = Q.chunk_row(db, h.chunk) if h.chunk else None
    ex = X.excerpt(chunk["text"], query) if chunk else X.Excerpt(h.snippet, [], "")
    return _hit(w, h.node_id, h.path.split(" › "), h.page, h.cite, ex, h.chunk)


def _hit(w: sqlite3.Row | None, node_id: str, path: list[str], page: str | None, cite: str,
         ex: X.Excerpt, chunk: int | None) -> dict:
    return {"work_id": w["id"] if w else node_id.split(".")[0], "author": w["author"] if w else "",
            "title": w["title"] if w else "", "year": w["year"] if w else None,
            "node_id": node_id, "path": path, "page": page, "cite": cite,
            "snippet": {"text": ex.text, "marks": ex.marks}, "anchor": ex.anchor, "chunk_id": chunk}


def _found(db: Connection, q: str, query: X.Query, within: str, k: int) -> list[dict]:
    """Exact phrases inside one work or node, paragraph by paragraph (`st find`)."""
    _, rows = Q.find(db, X.balanced(q), within, limit=k, window=20)
    w = Q.work(db, within.split(".")[0])
    out = []
    for node_id, page, text in rows:
        ex = X.excerpt(text, query, words=60)
        out.append(_hit(w, node_id, Q.path_str(db, node_id).split(" › "), page, Q.cite(db, node_id, page),
                        ex, _chunk_with(db, node_id, ex.anchor)))
    return out


def _chunk_with(db: Connection, node_id: str, anchor: str) -> int | None:
    """The first of the node's chunks that holds these words, so the passage opens there."""
    want = X.plain(anchor)
    for c in Q.chunks_of(db, node_id):
        if want and want in X.plain(c["text"]):
            return c["id"]
    return None


def scripture(db: Connection, q: str, version: str, k: int = 50) -> dict:
    """Verses of one Bible by their words: {"exact", "verses": [{"ref", "snippet"}]}."""
    query = X.parse(q)
    if not query.exact and not query.words:
        return {"exact": False, "verses": []}
    match = X.fts(query) if query.exact else X.keywords(query)
    rows = Q.bible_search(db, match, [version], k)
    out = []
    for r in rows:
        ex = X.excerpt(r["text"], query, words=80)
        out.append({"ref": f"{bible.DISPLAY[r['book']]} {r['chapter']}:{r['verse']}",
                    "snippet": {"text": ex.text, "marks": ex.marks}})
    return {"exact": query.exact, "verses": out}


def chunk_start(db: Connection, node_id: str, chunk_id: int) -> str | None:
    """The opening words of one of this node's chunks, for /api/node to show the passage there."""
    c = Q.chunk_row(db, chunk_id)
    if not c or c["node_id"] != node_id:
        return None
    return c["text"].split("\n\n")[0][:80]
