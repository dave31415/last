"""Shared steps for PDF books: footnotes per page, then distribute them to nodes."""

from __future__ import annotations

import re

from st.ingest.pdf import attach_footnotes, finish
from st.model import Node

_PAGE = re.compile(r"<!-- p\.(?:pdf )?(\S+?) -->")


def distribute_footnotes(nodes: list[Node], raw_texts: list[str],
                         notes_by_page: dict[int, list[tuple[str, str]]],
                         page_of_label=lambda s: int(s)) -> None:
    """Finish each node's text, attaching each page's footnotes to the first
    node on that page whose text contains the marker."""
    taken: set[tuple[int, str]] = set()
    for node, raw in zip(nodes, raw_texts):
        text = finish(raw)
        pages = []
        for m in re.finditer(r"<!-- p\.(.+?) -->", raw):
            try:
                pages.append(page_of_label(m.group(1)))
            except ValueError:
                pass
        mine = []
        for p in dict.fromkeys(pages):
            for n, note in notes_by_page.get(p, []):
                if (p, n) in taken:
                    continue
                if re.search(rf"(?<=[A-Za-z.,;:!?”\"’)\]]){n}(?!\d)", text):
                    mine.append((n, note))
                    taken.add((p, n))
        node.text = attach_footnotes(text, mine) if mine else text
