"""Dense retrieval over the same chunks as the keyword index (DESIGN §7, phase 2).

Each chunk is embedded with its heading path, as in the FTS index, by a small local model
(BAAI/bge-small-en-v1.5 through fastembed/ONNX; nothing leaves the machine). `st index`
calls `build()` after writing the database. Vectors are cached by chunk-text hash in
data/vectors/<model>.npz, so a rebuild only embeds chunks whose text changed.

`hybrid_search` is what `st search` uses by default: BM25 and vector rankings of nodes fused
by reciprocal rank fusion, with the same filters, per-work balance and Hit output as
`query.search`.
"""

from __future__ import annotations

import hashlib
import sqlite3
import sys
import time
from functools import lru_cache
from pathlib import Path

import numpy as np

from st.index.database import IndexDb
from st.errors import NotReady
from st.index import query as Q

MODEL = "BAAI/bge-small-en-v1.5"
DIM = 384
# The vectors themselves, apart from OUT, as a plain float16 array that every process memory-maps:
# the operating system keeps one copy in memory however many `st` commands run at once.


def files(index_path: Path) -> tuple[Path, Path]:
    """Where the vectors of this index are kept, beside it: (out, vecs). `out` holds the chunk
    IDs, nodes, works, text hashes and the index build they belong to; `vecs` the vectors alone."""
    out = index_path.parent / "vectors" / (MODEL.split("/")[-1] + ".npz")
    return out, out.with_suffix(".vecs.npy")


BLOCK = 16_384
RRF_K = 60


def _rows(db: sqlite3.Connection) -> list[tuple[int, str, str, str]]:
    sql = """
        SELECT c.id, c.node_id, n.work_id, f.path_titles || '\n\n' || c.text
        FROM chunks c JOIN nodes n ON n.id = c.node_id JOIN chunks_fts f ON f.rowid = c.id
        ORDER BY c.id"""
    return db.execute(sql).fetchall()


def _hash(text: str) -> str:
    return hashlib.sha256(f"{MODEL}\x00{text}".encode()).hexdigest()[:20]


def _fingerprint(rows) -> str:
    h = hashlib.sha256()
    for cid, nid, _, text in rows:
        h.update(f"{cid}\t{nid}\t{_hash(text)}\n".encode())
    return h.hexdigest()[:16]


def _build_model():
    """For embedding the library (st index): all the threads it can use."""
    from fastembed import TextEmbedding      # here, not at the top: 0.3 s to import, and most st commands never embed  # noqa: PLC0415
    return TextEmbedding(MODEL)


@lru_cache(maxsize=1)
def _model():
    from fastembed import TextEmbedding      # (see _build_model)  # noqa: PLC0415
    # One thread: a query is a few words (milliseconds), and a process with a thread pool can't
    # be forked safely (st.server forks one per command).
    return TextEmbedding(MODEL, threads=1)


def build(index_db: IndexDb, quiet: bool = False) -> dict:
    """Embed every chunk of this index, reusing cached vectors for unchanged text."""
    OUT, VECS = files(index_db.path)
    db = index_db.connect()
    rows = _rows(db)
    hashes = [_hash(r[3]) for r in rows]
    cached: dict[str, np.ndarray] = {}
    if OUT.exists():
        z = np.load(OUT)
        old = np.load(VECS, mmap_mode="r") if VECS.exists() else z["vecs"] if "vecs" in z.files else None
        if "hashes" in z.files and old is not None and len(old) == len(z["hashes"]):
            # reuse a vector only for identical text (hash of model + text)
            cached = dict(zip(z["hashes"].tolist(), np.asarray(old)))
    todo = [i for i, h in enumerate(hashes) if h not in cached]
    vecs = np.zeros((len(rows), DIM), dtype=np.float16)
    for i, h in enumerate(hashes):
        if h in cached:
            vecs[i] = cached[h]
    t = time.time()
    if todo:
        for n, (i, v) in enumerate(zip(todo, _build_model().passage_embed((rows[i][3] for i in todo), batch_size=64))):
            vecs[i] = (v / np.linalg.norm(v)).astype(np.float16)
            if not quiet and n and n % 2000 == 0:
                print(f"  embedded {n:,}/{len(todo):,} ({n / (time.time() - t):.0f} chunks/s)", file=sys.stderr)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    tmp_vecs = VECS.with_suffix(".tmp.npy")
    np.save(tmp_vecs, vecs)
    tmp = OUT.with_suffix(".tmp.npz")
    np.savez(tmp, ids=np.array([r[0] for r in rows]), nodes=np.array([r[1] for r in rows]),
             works=np.array([r[2] for r in rows]), hashes=np.array(hashes),
             fingerprint=_fingerprint(rows), model=MODEL, build_id=_build_id(index_db.path))
    tmp_vecs.replace(VECS)               # vectors first: OUT's build ID is what says they're current
    tmp.replace(OUT)
    _load.cache_clear()
    available.cache_clear()
    return {"chunks": len(rows), "embedded": len(todo), "seconds": round(time.time() - t)}


def _build_id(index_path: Path) -> str:
    """The index build these vectors must match (written by st index)."""
    try:
        sql = "SELECT value FROM meta WHERE key='build_id'"
        row = IndexDb(index_path).connect().execute(sql).fetchone()
        return row[0] if row else ""
    except (sqlite3.Error, NotReady):
        return ""


@lru_cache(maxsize=1)
def available(index_path: Path) -> bool:
    """Vectors exist and belong to this index's current build. Checked cheaply, by build ID, so a
    search never re-reads the chunks; when they don't match, search falls back to keywords."""
    OUT, VECS = files(index_path)
    if not OUT.exists() or not VECS.exists():
        return False
    with np.load(OUT) as z:
        ok = "build_id" in z.files and str(z["build_id"]) == _build_id(index_path) != ""
    if not ok:
        print("(vectors are out of date with the index, so this is keyword search only: "
              "run `uv run st index`)", file=sys.stderr)
    return ok


@lru_cache(maxsize=1)
def _load(index_path: Path):
    """(chunk IDs, their nodes, their works, the vectors) of this index, read once per process."""
    OUT, VECS = files(index_path)
    if not OUT.exists():
        raise NotReady("No vectors yet. Run: uv run st index")
    if not available(index_path):
        raise NotReady("The vectors are out of date with the index: run `uv run st index`")
    z = np.load(OUT)
    if not VECS.exists():
        raise NotReady("The vectors are out of date with the index: run `uv run st index`")
    return z["ids"], z["nodes"], z["works"], np.load(VECS, mmap_mode="r")


def _similarities(vecs, qv: np.ndarray) -> np.ndarray:
    """Cosine of every chunk with the query, a block at a time, so no full-size copy of the
    (memory-mapped, float16) vectors is ever made."""
    out = np.empty(len(vecs), dtype=np.float32)
    for a in range(0, len(vecs), BLOCK):
        out[a:a + BLOCK] = vecs[a:a + BLOCK].astype(np.float32) @ qv
    return out


def embed_query(q: str) -> np.ndarray:
    v = next(iter(_model().query_embed([q])))
    return v / np.linalg.norm(v)


def search(index_path: Path, q: str, works: list[str] | None = None, k_per_work: int = 10,
           allowed: set[str] | None = None) -> list[tuple[str, str, float, int]]:
    """[(node_id, work_id, cosine, chunk_id)] ranked by each node's best chunk, top k per work,
    from the vectors of this index. `allowed` restricts to a set of node IDs (filters applied by
    the caller)."""
    ids, nodes, wks, vecs = _load(index_path)
    qv = embed_query(q)
    mask = np.isin(wks, works) if works else np.ones(len(ids), bool)
    if allowed is not None:
        mask &= np.isin(nodes, list(allowed))
    idx = np.nonzero(mask)[0]
    sims = _similarities(vecs, qv.astype(np.float32))[idx]
    out: list[tuple[str, str, float, int]] = []
    seen: set[str] = set()
    per: dict[str, int] = {}
    for pos in np.argsort(-sims):
        j = idx[pos]
        n, w = str(nodes[j]), str(wks[j])
        if n in seen or per.get(w, 0) >= k_per_work:
            continue
        seen.add(n)
        per[w] = per.get(w, 0) + 1
        out.append((n, w, float(sims[pos]), int(ids[j])))
        if works and all(per.get(x, 0) >= k_per_work for x in works):
            break
    return out


def hybrid(db: Q.Connection, q: str, works: list[str], k_per_work: int = 10,
           depth: int = 50) -> list[tuple[str, str, float]]:
    """Reciprocal rank fusion of BM25 and vector node rankings, one work at a time (for the eval)."""
    out = []
    for w in works:
        score: dict[str, float] = {}
        for rank, h in enumerate(Q.search(db, q, works=[w], k_per_work=depth), 1):
            score[h.node_id] = score.get(h.node_id, 0) + 1 / (RRF_K + rank)
        for rank, (n, _, _, _) in enumerate(search(db.path, q, [w], depth), 1):
            score[n] = score.get(n, 0) + 1 / (RRF_K + rank)
        out += [(n, w, s) for n, s in sorted(score.items(), key=lambda x: -x[1])[:k_per_work]]
    return out


# ------------------------------------------------------------------ st search, hybrid

def _allowed_nodes(db: sqlite3.Connection, works, within, include_apparatus, categories, tags) -> tuple[list[str] | None, set[str] | None]:
    """Work IDs and (if needed) node IDs passing the same filters as query.search."""
    wsql, wargs = [], []
    if works:
        wsql.append(f"id IN ({','.join('?' * len(works))})")
        wargs += works
    else:
        if categories and not within:      # as query.search: --within overrides the category
            wsql.append("(" + " OR ".join("category = ? OR category LIKE ?" for _ in categories) + ")")
            for c in categories:
                wargs += [c, c + "/%"]
        if tags:
            wsql.append("(" + " OR ".join("(',' || tags || ',') LIKE ?" for _ in tags) + ")")
            wargs += [f"%,{t},%" for t in tags]
    # the works table is a filtered view when the connection hides works (query.connect), and the
    # vectors cover every work, so then the visible works are always listed
    sql = "SELECT id FROM works" + (" WHERE " + " AND ".join(wsql) if wsql else "")
    wids = [r[0] for r in db.execute(sql, wargs)] if wsql or getattr(db, "hidden", None) else None
    nsql, nargs = [], []
    if within:
        nsql.append(Q.within_sql())
        nargs += Q.within_args(within)
    if not include_apparatus:
        nsql.append("kind = 'body'")
    allowed = None
    if within or not include_apparatus:
        q = "SELECT id FROM nodes WHERE " + " AND ".join(nsql)
        if wids is not None:
            q += f" AND work_id IN ({','.join('?' * len(wids))})"
            nargs += wids
        allowed = {r[0] for r in db.execute(q, nargs)}
    return wids, allowed


def hybrid_search(db: Q.Connection, q: str, works: list[str] | None = None, within: str | None = None,
                  k_per_work: int = 3, include_apparatus: bool = False,
                  categories: list[str] | None = None, tags: list[str] | None = None,
                  depth: int = 30, keywords: str | None = None, most_works: int | None = None) -> list[Q.Hit]:
    """Like query.search, but fusing BM25 with vector similarity. Reference queries
    ('Rom 5:12') go to query.search alone, since their matching is exact. Theo's library search
    passes `keywords`, the words for the BM25 half when not the query itself (it leaves out the
    words that match nearly everything, which take most of a search's time), and `most_works`:
    the hits of only that many works, those with the best hits, are made."""
    if Q._refs(q):
        return Q.search(db, q, works, within, k_per_work, include_apparatus, categories, tags)
    wids, allowed = _allowed_nodes(db, works, within, include_apparatus, categories, tags)
    if wids is not None and not wids:
        return []
    bm_query = keywords or q
    bm_rows: list[sqlite3.Row] = []
    match = ""
    if not Q._refs(bm_query):                  # (keywords that read as a reference: vectors alone)
        bm_rows, match = Q.matched(db, bm_query, works, within, depth, include_apparatus, categories, tags)
    vec = search(db.path, q, wids, depth, allowed)
    score: dict[str, float] = {}
    best_chunk: dict[str, int] = {}
    by_id = {r["node_id"]: r for r in bm_rows}
    for lst in (_ranks([r["node_id"] for r in bm_rows], [r["work_id"] for r in bm_rows]),
                _ranks([v[0] for v in vec], [v[1] for v in vec])):
        for n, r in lst.items():
            score[n] = score.get(n, 0) + 1 / (RRF_K + r)
    for n, _, _, cid in vec:
        best_chunk.setdefault(n, cid)
    work_of = {r["node_id"]: r["work_id"] for r in bm_rows} | {v[0]: v[1] for v in vec}
    per: dict[str, int] = {}
    hits = []
    for n in sorted(score, key=lambda x: -score[x]):
        w = work_of[n]
        if per.get(w, 0) >= k_per_work:
            continue
        if most_works is not None and w not in per and len(per) >= most_works:
            continue
        per[w] = per.get(w, 0) + 1
        h = Q.hit(db, by_id[n], match) if n in by_id else _hit_from_chunk(db, n, best_chunk[n])
        h.score = score[n]
        hits.append(h)
    return hits


def _ranks(nodes: list[str], works: list[str]) -> dict[str, int]:
    """Rank of each node within its own work (1 = best), so fusion compares like with like."""
    per: dict[str, int] = {}
    out = {}
    for n, w in zip(nodes, works):
        per[w] = per.get(w, 0) + 1
        out[n] = per[w]
    return out


def _hit_from_chunk(db: sqlite3.Connection, node_id: str, chunk_id: int) -> Q.Hit:
    select_nodes = "SELECT * FROM nodes WHERE id=?"
    node = db.execute(select_nodes, (node_id,)).fetchone()
    select_chunks = "SELECT text, page FROM chunks WHERE id=?"
    text, page = db.execute(select_chunks, (chunk_id,)).fetchone()
    words = text.split()
    snip = " ".join(words[:40]) + (" …" if len(words) > 40 else "")
    return Q.Hit(node_id=node_id, work_id=node["work_id"], heading=node["heading"],
                 path=Q.path_str(db, node_id), level=node["level"], words=node["total_words"],
                 page=page, snippet=snip, score=0.0, cite=Q.cite(db, node_id, page), chunk=chunk_id)
