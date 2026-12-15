"""Confessions and catechisms from Creeds.json (github.com/NonlinearFruit/Creeds.json): the
1647 Westminster Confession and Catechisms, shown to readers who may not see the PCA text.

Node IDs follow the PCA works' pattern under their own work ID (wcf1647.11.1, wsc1647.q33), so
`wcf.11.1` and `wcf1647.11.1` are the same section. Proof texts become footnotes.
"""

from __future__ import annotations

import json
from pathlib import Path

from st.ingest.confessional.common import format_refs, with_footnotes
from st.model import Node, Work


def _proofs(item: dict) -> dict[str, str]:
    return {str(p["Id"]): format_refs(p["References"]) for p in item.get("Proofs") or []}


def build(path: Path, wid: str, title: str, year: int, category: str, short: str) -> Work:
    d = json.loads(path.read_text(encoding="utf-8"))
    root = Node(id=wid, level="Work", title=title)
    fmt = d["Metadata"].get("CreedFormat")
    if fmt == "Confession":
        for ch in d["Data"]:
            n = ch["Chapter"]
            chapter = Node(id=f"{wid}.{n}", level="Chapter", number=f"Chapter {n}", title=ch.get("Title", ""))
            for s in ch["Sections"]:
                a = s["Section"]
                text = s.get("ContentWithProofs") or s["Content"]
                chapter.children.append(Node(id=f"{wid}.{n}.{a}", level="Section", number=f"{n}.{a}", title="",
                                             text=with_footnotes(text, _proofs(s), f"{n}.{a}.")))
            root.children.append(chapter)
        levels = ["Chapter", "Section"]
    elif fmt == "Catechism":
        for q in d["Data"]:
            n = q["Number"]
            text = q.get("AnswerWithProofs") or q["Answer"]
            root.children.append(Node(id=f"{wid}.q{n}", level="Question", number=f"Q. {n}", title=q["Question"],
                                      text=with_footnotes(text, _proofs(q), f"q{n}.")))
        levels = ["Question"]
    else:
        raise ValueError(f"{path}: unsupported CreedFormat {fmt!r}")
    return Work(id=wid, author="Westminster Assembly", title=title, year=year, tradition="Reformed (Presbyterian)",
                levels=levels, file_level="Work", root=root, category=category, short=short)
