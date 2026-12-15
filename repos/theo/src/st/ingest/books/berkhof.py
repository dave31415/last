"""Louis Berkhof, Systematic Theology, CCEL ThML.

Structure: div1 = Part; div2 = a division within the Part ("The Being of God"),
or, in Part Four and part of Part Six, a chapter itself; div3 = chapter;
h4 headings inside a chapter = lettered sections (A., B., ...).
No page numbers in this edition: cite by Part / chapter / section.
"""

from __future__ import annotations

import re
from pathlib import Path

from lxml import etree

from st import catalog
from st.model import Node, Work, roman_to_int

SKIP = {"Title Page", "Preface", "Bibliography"}
PART_NUM = {"One": 1, "Two": 2, "Three": 3, "Four": 4, "Five": 5, "Six": 6}


def _text(el) -> str:
    parts = []
    for t in el.itertext():
        parts.append(t)
    return " ".join("".join(parts).split())


def _para(el, notes: list[str]) -> str:
    """Paragraph text with footnotes turned into [^n] markers."""
    out = []

    def rec(e):
        if e.tag == "note":
            notes.append(_text(e))
            out.append(f"[^{len(notes)}]")
            if e.tail:
                out.append(e.tail)
            return
        if e.text:
            out.append(e.text)
        for c in e:
            rec(c)
        if e.tail and e is not el:
            out.append(e.tail)

    rec(el)
    s = " ".join("".join(out).split())
    return re.sub(r"\s+(\[\^\d+\])", r"\1", s)


def _blocks(container, stop_tags=("div2", "div3")) -> list:
    return [c for c in container if c.tag not in stop_tags]


def _fill(node: Node, elements) -> None:
    """Fill node.text from paragraphs; each h4 starts a lettered child section."""
    notes: list[str] = []
    current = node
    texts: dict[str, list[str]] = {node.id: []}
    note_owner: dict[str, list[str]] = {node.id: notes}
    for el in elements:
        if el.tag in ("h2", "h3"):
            continue
        if el.tag == "h4":
            title = _text(el)
            m = re.match(r"^([A-Z])\.\s*(.*)$", title)
            letter = m.group(1) if m else str(len(node.children) + 1)
            rest = m.group(2) if m else title
            child = Node(id=f"{node.id}.{letter.lower()}", level="Section",
                         number=f"{letter}" if m else "", title=_tidy_caps(rest))
            node.children.append(child)
            current = child
            texts[child.id] = []
            notes = []
            note_owner[child.id] = notes
            continue
        if el.tag in ("p", "blockquote", "table"):
            t = _para(el, notes)
            if t:
                texts[current.id].append(t)
    for n in [node] + node.children:
        body = "\n\n".join(texts.get(n.id, []))
        fn = note_owner.get(n.id, [])
        if fn:
            body += "\n\n" + "\n".join(f"[^{i}]: {t}" for i, t in enumerate(fn, 1))
        n.text = body.strip()


def _tidy_caps(s: str) -> str:
    """'THE DOCTRINE OF JUSTIFICATION INHISTORY.' -> 'The Doctrine of Justification Inhistory'"""
    s = s.strip().rstrip(".")
    if s.isupper():
        small = {"of", "the", "and", "in", "to", "a", "an", "or", "for", "on", "with", "by", "as", "at"}
        words = s.lower().split()
        s = " ".join(w if (i and w in small) else w.capitalize() for i, w in enumerate(words))
    return s


# title="" attributes that are truncated or misspelt in the ThML (the <h2> text is right)
TITLE_FIXES = {"The Communicable": "The Communicable Attributes",
               "Soteriologu in General": "Soteriology in General",
               "Millenial Views": "Millennial Views"}


def _chapter_node(parent: Node, el, ordinal: int) -> Node:
    title = el.get("title").strip()
    m = re.match(r"^([IVXLC]+)(?:\.\s*|\s+)(.*)$", title)
    num = m.group(1) if m else ""
    n = roman_to_int(num) if num else 0     # unnumbered = introductory chapter
    if not num:
        return Node(id=f"{parent.id}.intro", level="Chapter", title=title)
    t = m.group(2) if m else title
    t = TITLE_FIXES.get(t.strip(), t)
    return Node(id=f"{parent.id}.ch{n}", level="Chapter",
                number=f"Chapter {num}" if num else "", title=t)


def build(texts_dir: Path) -> Work:
    tree = etree.parse(str(catalog.path(texts_dir, "berkhof")))
    body = tree.find(".//ThML.body")
    root = Node(id="berkhof", level="Work", title="Systematic Theology")
    for d1 in body.findall("div1"):
        title = d1.get("title")
        if title in SKIP:
            continue
        m = re.match(r"^Part (\w+):\s*(.*)$", title)
        assert m, title
        pn = PART_NUM[m.group(1)]
        part = Node(id=f"berkhof.part{pn}", level="Part", number=f"Part {m.group(1)}", title=m.group(2))
        root.children.append(part)
        _fill(part, _blocks(d1))
        for i2, d2 in enumerate(d1.findall("div2"), 1):
            d3s = d2.findall("div3")
            if d3s:
                div = Node(id=f"{part.id}.d{i2}", level="Division", title=d2.get("title").strip())
                part.children.append(div)
                _fill(div, _blocks(d2))
                for i3, d3 in enumerate(d3s, 1):
                    ch = _chapter_node(div, d3, i3)
                    div.children.append(ch)
                    _fill(ch, _blocks(d3))
            else:
                ch = _chapter_node(part, d2, i2)
                part.children.append(ch)
                _fill(ch, _blocks(d2))
    return Work(
        id="berkhof", author="Louis Berkhof", title="Systematic Theology", year=1938,
        tradition="Dutch Reformed", levels=["Part", "Division", "Chapter", "Section"],
        file_level="Chapter", root=root,
        page_note="This edition (CCEL) has no page numbers; cite by Part, chapter and lettered section.",
    )
