"""Herman Bavinck, Magnalia Dei / The Wonderful Works of God (Monergism, 2024).

This edition is a modern rendering prepared with AI assistance "under careful
human oversight" (front matter); it is not the 1909 Dutch text or the 1956
Eerdmans translation. Quotations are of this edition's wording.

Structure: 24 chapters (from the PDF outline). The edition's "Study Questions
for Reflection" at the end of each chapter are modern additions and are dropped.
No printed page numbers: pages are cited as PDF pages.
"""

from __future__ import annotations

import re
from pathlib import Path

from st.ingest.pdf import Head, assemble, finish, normalize, outline, page_texts
from st import catalog
from st.model import Node, Work

# Variants found in this edition: "Study Questions for Reflection", "Study Questions
# for Relection", "Questions for Reflection" (each on a line of its own).
STUDY_Q = re.compile(r"^\s*(Study\s+)?Questions\s+for\s+Re\w*ections?\s*$", re.M | re.I)


def build(texts_dir: Path) -> Work:
    path = catalog.path(texts_dir, "bavinck")
    pages = [normalize(t) for t in page_texts(path)]
    items = [i for i in outline(path) if re.match(r"^\d+\.", i.title)]
    root = Node(id="bavinck", level="Work", title="The Wonderful Works of God")
    heads = []
    for it in items:
        m = re.match(r"^(\d+)\.\s*(.*)$", it.title)
        assert m, it.title
        n = int(m.group(1))
        title = m.group(2).strip().rstrip(".")
        node = Node(id=f"bavinck.ch{n}", level="Chapter", number=f"Chapter {n}", title=title,
                    page_start=str(it.page))
        root.children.append(node)
        heads.append(Head(it.page, it.title, node))
    texts, missing = assemble(pages, heads, len(pages) + 1)
    for h, t in zip(heads, texts):
        m = STUDY_Q.search(t)
        if m:
            t = t[:m.start()]
        else:
            print(f"bavinck: no study questions found in {h.payload.id}")
        h.payload.text = finish(t)
    for a, b in zip(root.children, root.children[1:] + [None]):
        a.page_end = str(int(b.page_start) - 1) if b and b.page_start else str(len(pages))
    if missing:
        print(f"bavinck: headings not found: {missing}")
    return Work(
        id="bavinck", author="Herman Bavinck", title="The Wonderful Works of God (Magnalia Dei)",
        year=1909, tradition="Dutch Reformed", levels=["Chapter"], file_level="Chapter", root=root,
        page_note=("PDF page numbers of the Monergism 2024 edition, an AI-assisted modern rendering; "
                   "quotations are of this edition's wording, not Bavinck's original or the 1956 translation."),
    )
