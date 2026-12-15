"""The topic map (data/loci.yaml) and `st topic`: each work's passages on a topic, found at query time.

For a topic, candidates come from two hybrid searches, one with the name and definition and one
with the synonyms (the books' own vocabulary, so old wording is found), merged per work. Jev then
judges each candidate against the topic's definition: does the passage treat the subject itself,
not merely mention it? Nothing is stored except Jev's answers in the rerank cache, so a repeat
costs nothing. Works whose licence keeps them local (Grudem, the Bavinck rendering) are not sent;
their best search candidates are listed as not judged.
"""

from __future__ import annotations

from typing import Any
import json
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from functools import lru_cache

import yaml

from st import licence
from st.errors import NotFound
from st.index import query as Q
from st.index import vectors as V
from st.paths import ROOT
from st.rerank import Judge, best_passage

LOCI = ROOT / "data" / "loci.yaml"

INSTRUCTIONS = (
    "`topic` is a subject in theology or the Christian life, with its definition and the other "
    "names it goes by. `passage` is an excerpt from one book, with its chapter headings first. "
    "Does this passage treat this subject itself (explaining, arguing, defending, preaching or "
    "applying it), so that someone studying the topic would want to read it?"
)
CRITERIA = {
    "true": "The subject of the passage is this topic, possibly under one of its other names or "
            "in older wording.",
    "false": "The passage is about something else, or mentions the topic only in passing or as "
             "an example.",
}


@dataclass
class Topic:
    id: str
    name: str
    definition: str
    synonyms: list[str] = field(default_factory=list)
    excludes: str | None = None
    locus: str = ""

    def statement(self) -> str:
        """The topic as Jev sees it (JSON, so its parts stay distinct)."""
        d = {"name": self.name, "definition": self.definition, "also called": self.synonyms}
        if self.excludes:
            d["not this topic"] = self.excludes
        return json.dumps(d, ensure_ascii=False)


@lru_cache(maxsize=1)
def load() -> tuple[list[dict], dict[str, Topic]]:
    d = yaml.safe_load(LOCI.read_text())
    topics = {}
    for locus in d["loci"]:
        for t in locus["topics"]:
            topics[t["id"]] = Topic(**t, locus=locus["id"])
    return d["loci"], topics


def lookup(name: str) -> Topic:
    """By ID, or by a unique match on name or synonym."""
    _, topics = load()
    if name in topics:
        return topics[name]
    key = name.lower().strip()
    hits = [t for t in topics.values()
            if key in t.name.lower() or any(key == s.lower() for s in t.synonyms)]
    if len(hits) == 1:
        return hits[0]
    if hits:
        raise NotFound(f"{name!r} matches several topics: " + ", ".join(t.id for t in hits))
    raise NotFound(f"No topic {name!r}. `uv run st topic` lists them.")


def find(db: Q.Connection, judge: Judge, t: Topic, works=None, categories=None, tags=None,
         k: int = 3, depth: int = 8,
         pool: int = 600, threshold: float = 0.5, threads: int = 16):
    """[(Hit, probability or None)], best works first: per work, up to k passages judged at or
    above `threshold`; then works kept local, unjudged, with their best search candidates."""
    definition = f"{t.name}. {t.definition}"
    # the synonyms as exact phrases: precise for keywords, and fast on 100K chunks
    phrases = " OR ".join('"' + x.replace('"', "") + '"' for x in [t.name] + t.synonyms)
    rank: dict[str, tuple[int, Any]] = {}

    def add(hits):
        per: dict[str, int] = {}
        for h in hits:
            per[h.work_id] = per.get(h.work_id, 0) + 1
            if h.node_id not in rank or per[h.work_id] < rank[h.node_id][0]:
                rank[h.node_id] = (per[h.work_id], h)
    add(V.hybrid_search(db, phrases, works, None, depth, False, categories, tags))
    # the definition by meaning only: its everyday words would only add keyword noise
    wids, allowed = V._allowed_nodes(db, works, None, False, categories, tags)
    add([V._hit_from_chunk(db, n, cid) for n, _, _, cid in V.search(db.path, definition, wids, depth, allowed)])
    # every work's best candidates first, then the next best, up to the pool size
    cands = [h for _, h in sorted(rank.values(), key=lambda x: (x[0], x[1].work_id))][:pool]
    local = [h for h in cands if not licence.may_send(h.work_id, "judges")]
    send = [h for h in cands if licence.may_send(h.work_id, "judges")]
    qv = V.embed_query(definition)
    passages = [best_passage(db, h.node_id, qv) for h in send]
    stmt = t.statement()

    def one(p):
        try:
            return judge.ask(stmt, p, INSTRUCTIONS, CRITERIA, subject_key="topic")
        except Exception:
            return None
    with ThreadPoolExecutor(threads) as ex:
        probs = list(ex.map(one, passages))
    by_work: dict[str, list] = {}
    for h, p in zip(send, probs):
        if p is not None and p >= threshold:
            by_work.setdefault(h.work_id, []).append((h, p))
    groups = [sorted(v, key=lambda x: -x[1])[:k] for v in by_work.values()]
    groups.sort(key=lambda g: -g[0][1])
    held: dict[str, list] = {}
    for h in local:
        held.setdefault(h.work_id, [])
        if len(held[h.work_id]) < k:
            held[h.work_id].append((h, None))
    failed = sum(1 for p in probs if p is None)
    return [x for g in groups for x in g] + [x for v in held.values() for x in v], failed
