"""Finished `st topic` results, kept so that running the same topic again is immediate.

A result is the same as long as the question is (topic and options), the reader is (ST_HIDE: the
works they may not see) and the library is (the index, its vectors and the topic map): the key
covers all of these, so a rebuilt index or an edited topic map is simply a new key. Results are
small text files in DATA/cache/topics; old ones can be deleted at any time.

An incomplete result (some Jev judgments failed) is kept only for PARTIAL_SECONDS: long enough for
the agent paging through it, short enough that a passing failure is tried again.
"""

from __future__ import annotations

import hashlib
import json
import os
import time
from pathlib import Path

from st.index import vectors as V
from st.topics import LOCI

PARTIAL_SECONDS = 30 * 60


def _stamp(p: Path) -> float:
    return p.stat().st_mtime if p.exists() else 0.0


def folder(data: Path) -> Path:
    """Where the results are kept, in the data folder (st.settings: data)."""
    return data / "cache" / "topics"


def key(index_path: Path, topic_id: str, works, category, tag, k, threshold, hidden: frozenset[str]) -> str:
    """The name a result is kept under: what was asked, who is asking, and the library's state
    (when this index, its vectors and the topic map were last written)."""
    parts = {"topic": topic_id, "works": works, "category": category, "tag": tag, "k": k,
             "threshold": threshold, "hidden": sorted(hidden),
             "library": [_stamp(p) for p in (index_path, *V.files(index_path), LOCI)]}
    return hashlib.sha256(json.dumps(parts, sort_keys=True).encode()).hexdigest()[:32]


def get(DIR: Path, k: str) -> str | None:
    """The result kept in the folder DIR under this key, if there is one."""
    for name, max_age in ((f"{k}.md", None), (f"{k}.partial.md", PARTIAL_SECONDS)):
        p = DIR / name
        try:
            if max_age is not None and time.time() - p.stat().st_mtime > max_age:
                continue
            return p.read_text(encoding="utf-8")
        except OSError:
            continue
    return None


def put(DIR: Path, k: str, text: str, complete: bool = True) -> None:
    """Keep a result in the folder DIR, if it can be (a read-only library just goes without)."""
    try:
        DIR.mkdir(parents=True, exist_ok=True)
        tmp = DIR / f"{k}.{os.getpid()}.tmp"
        tmp.write_text(text, encoding="utf-8")
        tmp.replace(DIR / (f"{k}.md" if complete else f"{k}.partial.md"))   # whole, or not at all
    except OSError:
        pass
