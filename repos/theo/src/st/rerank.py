"""Experimental Jev reranking: take a work's top candidates from hybrid search and order them by
Jev's probability that the passage actually addresses the question.

Each candidate node is represented by its chunk closest to the question (heading path + text,
about 400 tokens). One request per (question, passage) pair, as in TypeSafe's rerank cookbook;
answers are cached in data/vectors/rerank_cache.jsonl, so re-running the eval costs nothing.

Works whose licence doesn't allow judges (st.licence: Grudem, the 2024 Bavinck rendering) are not
sent unless include_copyrighted=True; their candidates keep the hybrid order.
"""

from __future__ import annotations

import hashlib
import json
import threading
from concurrent.futures import ThreadPoolExecutor
from functools import lru_cache
from pathlib import Path

import numpy as np

from st.index import query as Q
from st.index import vectors as V

from st import jev, licence


def _held(wid: str) -> bool:
    """Not to be sent to a judge (st.licence)."""
    return not licence.may_send(wid, "judges")


INSTRUCTIONS = (
    "`question` is a question someone brought to a library of theology books and sermons. "
    "`passage` is an excerpt from one book, with its chapter headings first. Does this passage "
    "address what the question asks, so that someone looking for an answer would want to read it?"
)
CRITERIA = {
    "true": "The passage discusses the subject of the question itself, even in different words "
            "or from a different angle: explaining, arguing, or applying it.",
    "false": "The passage is about something else, or mentions the subject only in passing.",
}


def _key(question: str, passage: str, instructions: str = INSTRUCTIONS) -> str:
    return hashlib.sha256(f"{instructions}\x00{question}\x00{passage}".encode()).hexdigest()


class Judge:
    """Asks Jev whether a passage addresses a question, and remembers every answer in a file beside
    the index's vectors, so asking again costs nothing. A command makes one and passes it to the
    functions that judge; it is safe to use from several threads."""

    def __init__(self, creds: jev.Credentials, index_path: Path) -> None:
        self.creds = creds
        self.file = V.files(index_path)[0].parent / "rerank_cache.jsonl"
        # of the latest rerank_hits: how many of its calls to Jev failed, and the first error
        self.failures: tuple[int, str] = (0, "")
        self._lock = threading.Lock()
        self._local = threading.local()
        self._answers: dict[str, float] | None = None

    def _cache(self) -> dict[str, float]:
        """Loaded once, under the lock, so worker threads never see a half-filled cache."""
        with self._lock:
            if self._answers is None:
                c = {}
                if self.file.exists():
                    for line in self.file.read_text().splitlines():
                        d = json.loads(line)
                        c[d["key"]] = d["noul"]
                self._answers = c
        return self._answers

    def _client(self):
        if not hasattr(self._local, "c"):
            self._local.c = jev.client(self.creds)
        return self._local.c

    def ask(self, question: str, passage: str, instructions: str = INSTRUCTIONS, criteria: dict = CRITERIA,
            subject_key: str = "question") -> float:
        """Jev's probability that `passage` addresses `question` (or, with other instructions, a
        topic). Cached by instructions + question + passage."""
        cache = self._cache()
        k = _key(question, passage, instructions)
        if k in cache:
            return cache[k]
        from typesafe_sdk import Noul            # here, not at the top: 0.14 s to import, only needed to ask Jev  # noqa: PLC0415
        r = self._client().system_one(state={subject_key: question, "passage": passage},
                                      questions={"addresses": Noul(instructions=instructions, criteria=criteria)})   # type: ignore[call-overload]
        p = float(r.nouls["addresses"].noul)
        with self._lock:
            cache[k] = p
            self.file.parent.mkdir(parents=True, exist_ok=True)
            with self.file.open("a") as f:
                f.write(json.dumps({"key": k, "noul": p}) + "\n")
        return p


@lru_cache(maxsize=1)
def _chunks_by_node(index_path: Path) -> dict[str, np.ndarray]:
    """node ID -> positions of its chunks in this index's vector arrays (built once per process)."""
    _, nodes, _, _ = V._load(index_path)
    order = np.argsort(nodes, kind="stable")
    keys, starts = np.unique(nodes[order], return_index=True)
    bounds = list(starts[1:]) + [len(order)]
    return {str(k): order[a:b] for k, a, b in zip(keys, starts, bounds)}


def best_passage(db: Q.Connection, node_id: str, qv: np.ndarray) -> str:
    """The node's chunk nearest the query, with its heading path."""
    ids, nodes, _, vecs = V._load(db.path)
    idx = _chunks_by_node(db.path).get(node_id, np.array([], dtype=int))
    j = idx[np.argmax(vecs[idx] @ qv)] if len(idx) else None
    if j is None:
        return ""
    path, text = Q.chunk(db, int(ids[j]))
    return f"{path}\n\n{text}"


def rerank(db: Q.Connection, judge: Judge, question: str, works: list[str], k_per_work: int = 10,
           candidates: int = 10, include_copyrighted: bool = False,
           threads: int = 8) -> list[tuple[str, str, float]]:
    qv = next(iter(V._model().query_embed([question])))
    qv = qv / np.linalg.norm(qv)
    out = []
    for w in works:
        cands = V.hybrid(db, question, [w], candidates)
        if _held(w) and not include_copyrighted:
            out += [(n, w, s) for n, w, s in cands[:k_per_work]]
            continue
        passages = [best_passage(db, n, qv) for n, _, _ in cands]
        with ThreadPoolExecutor(threads) as ex:
            probs = list(ex.map(lambda p: judge.ask(question, p), passages))
        # Jev's probability first; hybrid order breaks ties
        order = sorted(range(len(cands)), key=lambda i: (-round(probs[i], 3), i))
        out += [(cands[i][0], w, probs[i]) for i in order[:k_per_work]]
    return out


def rerank_hits(db: Q.Connection, judge: Judge, question: str, hits: list, k_per_work: int,
                threads: int = 8, include_copyrighted: bool = False) -> list[tuple[object, float | None]]:
    """Rerank a library-wide candidate list (query.Hit objects) for `st search --rerank`.

    Within each work, candidates are ordered by Jev's probability; works are ordered by their
    best probability. Works not sent to the service (copyrighted) keep their search order and
    come last, with probability None. Calls that failed are counted in judge.failures."""
    qv = V.embed_query(question)
    send = [h for h in hits if include_copyrighted or not _held(h.work_id)]
    passages = [best_passage(db, h.node_id, qv) for h in send]

    def safe(p):
        try:
            return judge.ask(question, p), None
        except Exception as e:                 # network, rate limit, bad key, SDK error
            return None, e
    with ThreadPoolExecutor(threads) as ex:
        results = list(ex.map(safe, passages))
    failed = [e for _, e in results if e is not None]
    judge.failures = (len(failed), repr(failed[0])[:160] if failed else "")
    probs = {h.node_id: p for h, (p, _) in zip(send, results) if p is not None}
    by_work: dict[str, list] = {}
    for i, h in enumerate(hits):
        by_work.setdefault(h.work_id, []).append((i, h))
    ranked, held = [], []
    for w, items in by_work.items():
        if _held(w) and not include_copyrighted:
            held += [(h, None) for _, h in items[:k_per_work]]
            continue
        if not any(h.node_id in probs for _, h in items):   # every call for this work failed
            held += [(h, None) for _, h in items[:k_per_work]]
            continue
        # judged candidates by probability; any whose call failed follow, in search order
        items.sort(key=lambda t: (t[1].node_id not in probs, -round(probs.get(t[1].node_id, 0), 3), t[0]))
        ranked.append([(h, probs.get(h.node_id)) for _, h in items[:k_per_work]])
    ranked.sort(key=lambda grp: -(grp[0][1] or 0))
    return [x for grp in ranked for x in grp] + held
