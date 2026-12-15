"""Wayne Grudem, Systematic Theology (1994). PDF with a flat outline.

Structure: Part > Chapter > Section (A., B., …) > Subsection (1., 2., …).
The outline is flat, so levels are inferred from the titles. Each chapter's
study aids (questions for application, special terms, bibliography, memory
passage, hymn) are split into a child node of kind 'apparatus', kept out of
search by default but available for reading. The bibliographies cross-
reference other systematic theologies by page and may help build the topic map.

No printed page numbers survive in this PDF: pages are cited as PDF pages.
"""

from __future__ import annotations

import re
from pathlib import Path

from st.ingest.books.common import distribute_footnotes
from st.ingest.pdf import Head, assemble, normalize, outline, page_texts, split_footnotes
from st import catalog
from st.model import Node, Work

FRONT = {"SYSTEMATIC THEOLOGY", "Dedication", "Abbreviations", "Preface"}
APPARATUS = ["QUESTIONS FOR PERSONAL APPLICATION", "SPECIAL TERMS", "BIBLIOGRAPHY",
             "SCRIPTURE MEMORY PASSAGE", "HYMN"]
# Appendices that are not Grudem's own text (creeds, song lists, bibliographies).
SKIP_APPENDIX = {"1", "2", "3", "4", "5"}


def build(texts_dir: Path) -> Work:  # noqa: C901
    path = catalog.path(texts_dir, "grudem")
    pages = [normalize(t) for t in page_texts(path)]
    notes_by_page: dict[int, list[tuple[str, str]]] = {}
    for i, t in enumerate(pages):
        body, notes = split_footnotes(t)
        pages[i] = "\n".join(l for l in body.split("\n") if l.strip() != "EXPLANATION AND SCRIPTURAL BASIS")
        if notes:
            notes_by_page[i + 1] = notes

    items = outline(path)
    root = Node(id="grudem", level="Work", title="Systematic Theology")
    heads: list[Head] = []
    part: Node | None = None
    chapter: Node | None = None
    section: Node | None = None
    skip = False
    end_page = len(pages) + 1
    k = 0
    while k < len(items):
        it = items[k]
        t = it.title.strip()
        k += 1
        if t in FRONT or t == "EXPLANATION AND SCRIPTURAL BASIS":
            continue
        if t in ("Hymn Index", "Figure Index"):
            skip = True
            continue
        if t == "Glossary":
            skip = False
            g = Node(id="grudem.glossary", level="Glossary", title="Glossary")
            root.children.append(g)
            heads.append(Head(it.page, t, g))
            part = chapter = section = None
            continue
        m = re.match(r"^Appendix (\d+)$", t)
        if m:
            skip = m.group(1) in SKIP_APPENDIX
            if not skip:
                sub = items[k].title.strip() if k < len(items) else ""
                k += 1
                a = Node(id=f"grudem.app{m.group(1)}", level="Appendix",
                         number=f"Appendix {m.group(1)}", title=sub)
                root.children.append(a)
                heads.append(Head(it.page, t, a))
                part = chapter = section = None
            continue
        if skip:
            continue
        if t == "Introduction" and part is None:
            part = Node(id="grudem.intro", level="Part", title="Introduction")
            root.children.append(part)
            heads.append(Head(it.page, t, part, find=False))
            continue
        m = re.match(r"^Part (\d+)\s+(.*)$", t)
        if m:
            part = Node(id=f"grudem.part{m.group(1)}", level="Part",
                        number=f"Part {m.group(1)}", title=m.group(2))
            root.children.append(part)
            heads.append(Head(it.page, t, part))
            chapter = section = None
            continue
        m = re.match(r"^Chapter (\d+)\s+(.*)$", t)
        if m:
            chapter = Node(id=f"grudem.ch{m.group(1)}", level="Chapter",
                           number=f"Chapter {m.group(1)}", title=m.group(2).strip())
            assert part is not None                # a chapter comes after its part
            part.children.append(chapter)
            heads.append(Head(it.page, t, chapter))
            section = None
            continue
        if chapter is None:
            continue   # chapter question shown under a Part heading
        if "?" in t and not re.match(r"^([A-Z]|\d+)\.\s", t):
            continue   # the chapter's subtitle question: stays in the chapter's own text
                       # (but "D. Should Women be Church Officers?" is a real heading)
        m = re.match(r"^([A-Z])\.\s+(.*)$", t)
        if m:
            section = Node(id=f"{chapter.id}.{m.group(1).lower()}", level="Section",
                           number=m.group(1), title=m.group(2).strip())
            chapter.children.append(section)
            heads.append(Head(it.page, t, section))
            continue
        m = re.match(r"^(\d+)\.\s+(.*)$", t)
        if m and section is not None:
            subsection = Node(id=f"{section.id}{m.group(1)}", level="Subsection",
                              number=f"{m.group(1)}", title=m.group(2).strip())
            section.children.append(subsection)
            heads.append(Head(it.page, t, subsection))
            continue
        # anything else inside chapter 1 ("Other Works", bibliography lists) is apparatus text
    # Add each chapter's study-aids node, found in the text.
    heads = _add_apparatus(heads, pages)
    texts, missing = assemble(pages, heads, end_page)
    nodes = [h.payload for h in heads]
    distribute_footnotes(nodes, texts, notes_by_page)
    for h, n in zip(heads, nodes):
        n.page_start = str(h.page)
    _page_ends(root)
    if missing:
        print(f"grudem: {len(missing)} headings not found in text, e.g. {missing[:5]}")
    return Work(
        id="grudem", author="Wayne Grudem", title="Systematic Theology", year=1994,
        tradition="Evangelical (Reformed Baptist)", levels=["Part", "Chapter", "Section", "Subsection"],
        file_level="Chapter", root=root,
        page_note="PDF page numbers ('pdf N'); this PDF does not carry the printed pagination.",
    )


def _add_apparatus(heads: list[Head], pages: list[str]) -> list[Head]:
    """Insert a 'Study aids' head where each chapter's apparatus begins."""
    i = 0
    while i < len(heads):
        h = heads[i]
        if h.payload.level == "Chapter":
            ch: Node = h.payload
            j = i + 1
            while j < len(heads) and heads[j].payload.level not in ("Chapter", "Part", "Appendix", "Glossary"):
                j += 1
            last_head = heads[j - 1]
            next_page = heads[j].page if j < len(heads) else len(pages)
            found = None
            for p in range(last_head.page, min(next_page, len(pages)) + 1):
                for line in pages[p - 1].split("\n"):
                    if line.strip() in APPARATUS:
                        found = (p, line.strip())
                        break
                if found:
                    break
            if found and not any(c.kind == "apparatus" for c in ch.children):
                aid = Node(id=f"{ch.id}.aids", level="Study aids", title="Study Aids", kind="apparatus")
                ch.children.append(aid)
                heads.insert(j, Head(found[0], found[1], aid))
                i = j + 1
                continue
        i += 1
    return heads


def _page_ends(root: Node) -> None:
    flat = [n for n in root.walk()][1:]
    for i, n in enumerate(flat):
        desc = {d.id for d in n.walk()}
        nxt = next((m for m in flat[i + 1:] if m.id not in desc), None)
        n.page_end = nxt.page_start if nxt else n.page_start
