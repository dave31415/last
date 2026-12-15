"""Read-side queries over data/theology.db: search, outline, read, neighbours. Citations are in
st.cite (re-exported here as cite and source_line)."""

from __future__ import annotations

import re
import sqlite3
from dataclasses import dataclass

from st import bible
from st import catalog as _catalog
from st.cite import ancestors, cite, source_line  # noqa: F401  (re-exported: Q.ancestors, Q.cite, Q.source_line)
from st.errors import NotFound
from st.index import passages
from st.index.database import Connection
from st.model import PAGE_MARKER, strip_markers


@dataclass
class Hit:
    node_id: str
    work_id: str
    heading: str
    path: str
    level: str
    words: int
    page: str | None
    snippet: str
    score: float
    cite: str
    chunk: int | None = None         # the chunk that matched best (none for a passage *on* a text)


def _fts_query(q: str) -> str:
    """Plain words are OR'd (BM25 ranks documents with more of them higher);
    quoted phrases and explicit FTS syntax pass through."""
    if re.search(r'"|\b(AND|OR|NOT|NEAR)\b|\*', q):
        return q
    terms = re.findall(r"[\w’']+", q, flags=re.UNICODE)
    terms = [t for t in terms if len(t) > 1]
    return " OR ".join(f'"{t}"' for t in terms) or '""'


def path_str(db: sqlite3.Connection, node_id: str) -> str:
    return " › ".join(r["heading"] for r in ancestors(db, node_id))


def _refs(q: str) -> list[bible.Ref] | None:
    """The query as Bible references, or None if it isn't one ('1 John 5:1', 'Ps 70')."""
    if not re.search(r"\d", q):
        return None
    try:
        return bible.parse(q.strip())
    except ValueError:
        return None


def _roman(n: int) -> str:
    out = ""
    for v, r in ((100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")):
        while n >= v:
            out, n = out + r, n - v
    return out


def _ref_query(refs: list[bible.Ref]) -> str:
    """FTS phrases for a reference as the books write it: 'Romans 5:12', 'Rom. 5:12', 'Rom. v. 12'."""
    abbrs = dict(bible.BOOKS)
    phrases = set()
    for r in refs:
        names = {bible.DISPLAY[r.book], r.book, *abbrs.get(r.book, [])}
        for name in names:
            toks = re.findall(r"\w+", name.lower())
            for ch in (str(r.ch1), _roman(r.ch1)):
                nums = [ch] + ([str(r.v1)] if r.v1 is not None else [])
                phrases.add(" ".join(toks + nums))
    return "text : (" + " OR ".join(f'"{p}"' for p in sorted(phrases)) + ")"


def _text_hits(db: sqlite3.Connection, refs: list[bible.Ref], filt: str, fargs: list) -> list[Hit]:
    """Nodes *on* a passage overlapping `refs`: commentary sections and chapters, and sermons
    preached on that text (the passages table, st.index.passages)."""
    try:
        rows = passages.on(db, refs)
    except sqlite3.OperationalError:          # an index built before the passages table
        return []
    out = []
    for r in rows:
        sql = f"SELECT n.* FROM nodes n WHERE n.id=? {filt}"
        n = db.execute(sql, (r["node_id"], *fargs)).fetchone()
        if not n:
            continue
        what = "on this text" if r["kind"] == "sermon" else "commentary on"
        out.append(Hit(node_id=n["id"], work_id=n["work_id"], heading=n["heading"],
                       path=path_str(db, n["id"]), level=n["level"], words=n["total_words"],
                       page=n["page_start"], snippet=f"{what}: {r['span']}", score=-1e9,
                       cite=cite(db, n["id"])))
    return out


def _filters(works, within, include_apparatus, categories, tags) -> tuple[list[str], list]:
    """The SQL conditions (on nodes n) that narrow a search to these works, shelves and tags, and
    their arguments."""
    where: list[str] = []
    args: list = []
    if categories and not works and not within:
        cond = " OR ".join("category = ? OR category LIKE ?" for _ in categories)
        where.append(f"n.work_id IN (SELECT id FROM works WHERE {cond})")
        for c in categories:
            args += [c, c + "/%"]
    if tags and not works:
        cond = " OR ".join("(',' || tags || ',') LIKE ?" for _ in tags)
        where.append(f"n.work_id IN (SELECT id FROM works WHERE {cond})")
        args += [f"%,{t},%" for t in tags]
    if works:
        where.append(f"n.work_id IN ({','.join('?' * len(works))})")
        args += works
    if within:
        where.append(within_sql("n.id"))
        args += within_args(within)
    if not include_apparatus:
        where.append("n.kind = 'body'")
    return where, args


def _capped(hits: list[Hit], k_per_work: int) -> list[Hit]:
    """The first k hits of each work, in order."""
    per: dict[str, int] = {}
    out = []
    for h in hits:
        if per.get(h.work_id, 0) < k_per_work:
            per[h.work_id] = per.get(h.work_id, 0) + 1
            out.append(h)
    return out


def _matches(db: Connection, match: str, where: list[str], args: list, skip: set[str]) -> list[sqlite3.Row]:
    """The best-matching chunk of each node whose text matches, best first, leaving out `skip`."""
    # The excerpt (snippet) is made only for the hits kept (_hit): making one for every row of
    # this query (up to 2,000) took more than half of a search's time.
    sql = f"""
      SELECT c.id AS chunk, c.node_id, n.work_id, c.page, bm25(chunks_fts, 2.0, 1.0) AS score
      FROM chunks_fts JOIN chunks c ON c.id = chunks_fts.rowid
      JOIN nodes n ON n.id = c.node_id
      WHERE {' AND '.join(["chunks_fts MATCH ?"] + where)}
      ORDER BY score LIMIT 2000
    """
    best: dict[str, sqlite3.Row] = {}
    for r in db.execute(sql, [match] + args):
        if r["node_id"] not in skip and r["node_id"] not in best:          # rows arrive best-first
            best[r["node_id"]] = r
    return list(best.values())


def _hit(db: Connection, r: sqlite3.Row, match: str) -> Hit:
    node_row = "SELECT * FROM nodes WHERE id=?"
    node = db.execute(node_row, (r["node_id"],)).fetchone()
    excerpt = ("SELECT snippet(chunks_fts, 1, '«', '»', ' … ', 24) FROM chunks_fts "
                         "WHERE chunks_fts MATCH ? AND rowid = ?")
    snip = db.execute(excerpt, (match, r["chunk"])).fetchone()[0]
    return Hit(node_id=r["node_id"], work_id=r["work_id"], heading=node["heading"],
               path=path_str(db, r["node_id"]), level=node["level"],
               words=node["total_words"], page=r["page"],
               snippet=" ".join(snip.split()), score=r["score"],
               cite=cite(db, r["node_id"], r["page"]), chunk=r["chunk"])


def matched(db: Connection, q: str, works: list[str] | None = None, within: str | None = None,
            k_per_work: int = 3, include_apparatus: bool = False, categories: list[str] | None = None,
            tags: list[str] | None = None) -> tuple[list[sqlite3.Row], str]:
    """search()'s ranking of a query that isn't a Bible reference, before any hit is made (making
    one cites it and cuts its excerpt, the slow part): the best chunk of each node, at most
    k_per_work per work, best first; and the FTS query, for hit()."""
    match = _fts_query(q)
    where, args = _filters(works, within, include_apparatus, categories, tags)
    per_work: dict[str, int] = {}
    rows = []
    for r in _matches(db, match, where, args, set()):
        if per_work.get(r["work_id"], 0) < k_per_work:
            per_work[r["work_id"]] = per_work.get(r["work_id"], 0) + 1
            rows.append(r)
    return rows, match


def hit(db: Connection, row: sqlite3.Row, match: str) -> Hit:
    """The Hit for a row of matched()."""
    return _hit(db, row, match)


def search(db: Connection, q: str, works: list[str] | None = None, within: str | None = None,
           k_per_work: int = 3, include_apparatus: bool = False,
           categories: list[str] | None = None, tags: list[str] | None = None) -> list[Hit]:
    """Keyword search. A query that is a Bible reference first lists the nodes preached on or
    headed by that passage, then text matches for the reference as a phrase."""
    refs = _refs(q)
    match = _ref_query(refs) if refs else _fts_query(q)
    where, args = _filters(works, within, include_apparatus, categories, tags)
    text_hits: list[Hit] = []
    if refs:                                               # -k applies to these too
        text_hits = _capped(_text_hits(db, refs, "".join(f" AND {w}" for w in where), args), k_per_work)
    seen = {h.node_id for h in text_hits}
    per_work: dict[str, int] = {}
    for h in text_hits:                      # heading matches count toward the same -k
        per_work[h.work_id] = per_work.get(h.work_id, 0) + 1
    hits = []
    for r in _matches(db, match, where, args, seen):
        if per_work.get(r["work_id"], 0) < k_per_work:
            per_work[r["work_id"]] = per_work.get(r["work_id"], 0) + 1
            hits.append(_hit(db, r, match))
    if refs and not hits and not text_hits and q != q.replace(":", " "):
        # no source writes the reference exactly so: fall back to the words
        hits = [h for h in search(db, q.replace(":", " "), works, within, k_per_work, include_apparatus,
                                  categories, tags) if h.node_id not in seen]
    return text_hits + hits


def get(db: sqlite3.Connection, node_id: str) -> sqlite3.Row:
    node_row = "SELECT * FROM nodes WHERE id=?"
    row = db.execute(node_row, (node_id,)).fetchone()
    if row is None:
        work_row = "SELECT * FROM works WHERE id=?"
        work = db.execute(work_row, (node_id,)).fetchone()
        if work is None:
            raise NotFound(f"No such node: {node_id}")
    return row


def node(db: sqlite3.Connection, node_id: str) -> sqlite3.Row | None:
    """The node's row, or None (get() raises instead)."""
    sql = "SELECT * FROM nodes WHERE id=?"
    return db.execute(sql, (node_id,)).fetchone()


NAME_MEANINGS = "hitchcock"   # the dictionary of what names mean: a page shows it apart


def dictionary_entries(db: sqlite3.Connection, titles: list[str]) -> list[dict]:
    """The Bible dictionaries' entries (the reference shelf's Entry nodes) under any of these
    titles, matched without regard to case: [{id, work_id, title, name: the author's surname,
    text}], by dictionary, then in the order the titles are given."""
    want = list(dict.fromkeys(t.lower() for t in titles if t.strip()))
    if not want:
        return []
    marks = ",".join("?" * len(want))
    sql = ("SELECT n.id, n.work_id, n.title, n.text, w.author FROM nodes n JOIN works w ON w.id = n.work_id "
           f"WHERE w.category='reference' AND n.level='Entry' AND lower(n.title) IN ({marks})")
    rows = db.execute(sql, want).fetchall()
    rows = sorted(rows, key=lambda x: (x["work_id"], want.index(x["title"].lower()), x["id"]))
    return [{"id": x["id"], "work_id": x["work_id"], "title": x["title"],
             "name": (x["author"] or "").split()[-1], "text": x["text"] or ""} for x in rows]


def chunk(db: sqlite3.Connection, chunk_id: int) -> tuple[str, str]:
    """(heading path, text) of one chunk."""
    sql = "SELECT f.path_titles, c.text FROM chunks c JOIN chunks_fts f ON f.rowid = c.id WHERE c.id = ?"
    row = db.execute(sql, (chunk_id,)).fetchone()
    return row[0], row[1]


def chunks_of(db: sqlite3.Connection, node_id: str) -> list[sqlite3.Row]:
    """A node's chunks (id, text, page), in order."""
    sql = "SELECT id, text, page FROM chunks WHERE node_id=? ORDER BY ord"
    return db.execute(sql, (node_id,)).fetchall()


def chunk_row(db: sqlite3.Connection, chunk_id: int) -> sqlite3.Row | None:
    """One chunk (id, node_id, text, page), or None (or hidden from this connection)."""
    sql = "SELECT id, node_id, text, page FROM chunks WHERE id=?"
    return db.execute(sql, (chunk_id,)).fetchone()


def children(db: sqlite3.Connection, node_id: str) -> list[sqlite3.Row]:
    sql = "SELECT * FROM nodes WHERE parent_id=? ORDER BY ord"
    return db.execute(sql, (node_id,)).fetchall()


def within_sql(col: str = "id") -> str:
    """SQL for "the node or anything under it", which can use the ID index (a prefix LIKE can't,
    and scans the whole table). Arguments: within_args(node_id)."""
    return f"({col} = ? OR ({col} > ? AND {col} < ?))"


def within_args(node_id: str) -> list[str]:
    # every ID under 'a.b' starts 'a.b.' and so sorts between 'a.b.' and 'a.b/' ('/' follows '.')
    return [node_id, node_id + ".", node_id + "/"]


def subtree(db: sqlite3.Connection, node_id: str) -> list[sqlite3.Row]:
    sql = f"SELECT * FROM nodes WHERE {within_sql()} ORDER BY seq"
    return db.execute(sql, within_args(node_id)).fetchall()


def work(db: sqlite3.Connection, work_id: str) -> sqlite3.Row | None:
    """One work's row, or None if there is none (or this connection doesn't show it)."""
    sql = "SELECT * FROM works WHERE id=?"
    return db.execute(sql, (work_id,)).fetchone()


def build_id(db: sqlite3.Connection) -> str:
    """Which build of the index this is ("" for one built before builds were numbered)."""
    sql = "SELECT value FROM meta WHERE key='build_id'"
    row = db.execute(sql).fetchone()
    return row[0] if row else ""


@dataclass
class WorkStats:
    """Figures per work ID, for a list of the library."""
    words: dict[str, int]              # words in the work
    covers: dict[str, list[int]]       # a commentary: the Bible books (by number) it covers
    sermons: dict[str, int]            # a sermon collection: how many sermons


def work_stats(db: sqlite3.Connection) -> WorkStats:
    """Reads through the node table: seconds while the index isn't in memory."""
    words_by_work = ("SELECT parent_id, SUM(total_words) FROM nodes WHERE parent_id IN "
                    "(SELECT id FROM works) GROUP BY parent_id")
    words = dict(db.execute(words_by_work))
    covers: dict[str, list[int]] = {}
    try:
        commentary_books = "SELECT DISTINCT work_id, book_ord FROM passages WHERE kind='commentary'"
        for wid, o in db.execute(commentary_books):
            covers.setdefault(wid, []).append(o)
    except sqlite3.OperationalError:               # an index built before the passages table
        pass
    sermons_by_work = "SELECT work_id, COUNT(*) FROM nodes WHERE level='Sermon' GROUP BY work_id"
    sermons = dict(db.execute(sermons_by_work))
    return WorkStats(words, covers, sermons)


def works(db: sqlite3.Connection) -> list[sqlite3.Row]:
    sql = "SELECT * FROM works ORDER BY year, id"
    rows = db.execute(sql).fetchall()
    rank = {c: i for i, c in enumerate(_catalog.category_order())}
    return sorted(rows, key=lambda r: rank.get(r["category"], len(rank)))


def verses(db: sqlite3.Connection, ref: bible.Ref, version: str) -> list[sqlite3.Row]:
    """Rows for one parsed Ref in one version."""
    ord_ = [n for n, _ in bible.BOOKS].index(ref.book) + 1
    lo = ref.ch1 * 1000 + (ref.v1 or 0)
    hi = ref.ch2 * 1000 + (ref.v2 or 999)
    sql = """SELECT chapter, verse, text FROM verses
                         WHERE version=? AND book_ord=? AND chapter*1000+verse BETWEEN ? AND ?
                         ORDER BY chapter, verse"""
    return db.execute(sql, (version, ord_, lo, hi)).fetchall()


def bible_search(db: sqlite3.Connection, q: str, versions: list[str], k: int = 10) -> list[sqlite3.Row]:
    marks = ",".join("?" * len(versions))
    sql = f"""
      SELECT v.version, v.book, v.chapter, v.verse, v.text, bm25(verses_fts) AS score
      FROM verses_fts JOIN verses v ON v.id = verses_fts.rowid
      WHERE verses_fts MATCH ? AND v.version IN ({marks})
      ORDER BY score LIMIT ?"""
    return db.execute(sql, [_fts_query(q), *versions, k]).fetchall()


_QUOTES = str.maketrans({"’": "'", "‘": "'", "“": '"', "”": '"', "—": "-", "–": "-"})


def normalise(s: str) -> str:
    """Text as `st find` compares it: page markers gone, curly quotes and dashes plain, lower case,
    single spaces (the glossary's quotations are checked the same way)."""
    return " ".join(strip_markers(s).translate(_QUOTES).lower().split())


def find(db: sqlite3.Connection, q: str, within: str, limit: int = 5, window: int = 120,
         whole_words: bool = False) -> tuple[int, list[tuple[str, str | None, str]]]:
    """Paragraphs inside `within` (a node or a whole work) that contain the query.
    "Quoted phrases" must appear exactly (case, spacing and curly quotes ignored);
    other words must all appear in the paragraph. Words match as prefixes ('predestinat'),
    unless whole_words ('Paris' without 'parish'). Returns (total, [(node_id, page, excerpt)])."""
    phrases = [normalise(p) for p in re.findall(r'"([^"]+)"', q)]
    words = [w for w in re.findall(r"[\w']+", re.sub(r'"[^"]*"', " ", q).translate(_QUOTES).lower()) if len(w) > 1]
    end = r"(?!\w)" if whole_words else ""
    pats = [re.compile(r"(?<!\w)" + re.escape(w) + end) for w in words]
    pats += [re.compile(r"(?<!\w)" + re.escape(p) + r"(?!\w)") for p in phrases] if whole_words else []
    if not phrases and not pats:
        return 0, []
    body_nodes = "SELECT * FROM nodes WHERE kind='body' ORDER BY work_id, seq"
    rows = (db.execute(body_nodes).fetchall()
            if within == "all" else subtree(db, within))
    if not rows:
        get(db, within)                     # raises "No such node"
        nodes_of_work = "SELECT * FROM nodes WHERE work_id=? ORDER BY seq"
        rows = db.execute(nodes_of_work, (within,)).fetchall()
    total = 0
    out: list = []
    for r in rows:
        page = r["page_start"]
        for para in re.split(r"\n\s*\n", r["text"] or ""):
            markers = PAGE_MARKER.findall(para)
            start_page = page
            if markers:
                page = markers[-1]
            n = normalise(para)
            if not n or not all(p in n for p in phrases) or not all(p.search(n) for p in pats):
                continue
            total += 1
            if len(out) >= limit:
                continue
            words_ = strip_markers(para).split()
            if len(words_) > 2 * window:          # cut a window around the first match
                key = phrases[0] if phrases else words[0]
                at = n.find(key)
                i = len(n[:at].split()) if at >= 0 else 0
                lo = max(0, i - window)
                excerpt = ("… " if lo else "") + " ".join(words_[lo:lo + 2 * window]) + " …"
            else:
                excerpt = " ".join(words_)
            out.append((r["id"], start_page, excerpt))
    return total, out


def passage_listing(db: sqlite3.Connection, refs: list[bible.Ref], kinds: tuple[str, ...] = ("commentary", "sermon")) -> list[dict]:
    """passages.on(), as plain records with each node's citation and size: what `st commentary` and the
    Bible reader's "On this passage" show."""
    out = []
    for r in passages.on(db, refs, kinds):
        out.append({"id": r["node_id"], "work_id": r["work_id"], "kind": r["kind"], "author": r["author"],
                    "work": r["work_title"], "span": r["span"], "cite": cite(db, r["node_id"]),
                    "words": get(db, r["node_id"])["total_words"]})
    return out


def book_introductions(db: sqlite3.Connection, book: str) -> dict:
    """What the library says about a Bible book as a whole (a st.bible.BOOKS name): the
    commentaries' introductions to it (passages.book_intros), the Bible dictionaries' entries on
    it, and JFB's division of it into sections ([(passage, heading)]) with JFB's node for the book
    (None if it has no sections). Each introduction and entry as a record with its work, author,
    heading, citation and size."""
    def record(nid: str) -> dict:
        n = get(db, nid)
        w = work(db, n["work_id"])
        return {"id": nid, "work_id": n["work_id"], "author": w["author"] if w else "",
                "work": w["title"] if w else "", "heading": n["heading"] or "", "cite": cite(db, nid),
                "words": n["total_words"]}
    return {"intros": [record(n) for n in passages.book_intros(db, book)],
            "dictionary": [record(n) for n in passages.dictionary_entries(db, book)],
            "sections": (found := passages.sections(db, book)),
            "sections_node": passages.book_node(db, book, "jfb") if found else None}
