"""A. H. Strong, Systematic Theology (1907; Judson Press, 3 vols in 1), from Project Gutenberg.

Gutenberg's HTML (ebooks 44035, 44555, 45283: one file per volume) is made from a TEI edition: each
heading is a real <h1>–<h6>, and each print page is a "[pg 467]" marker (<span class="tei-pb">). The
tree is read from the headings in order; a heading's text says its level, as the book prints it:

Structure: Part > Chapter > [Section] > I. > [First division] > 1. > A.

Lesser headings that aren't numbered this way ("(a) What is ordination?", "First,—Regeneration")
stay in the text, in bold. Parts IV and VI span two volumes ("Continued"), and are merged. Each
volume's Gutenberg pages, contents and preface, and the indexes, are left out.
"""

from __future__ import annotations

import re
from pathlib import Path

from lxml import html

from st import catalog
from st.model import Node, Work, roman_to_int

PATTERNS = [
    ("Part", re.compile(r"^Part ([IVX]+)\.\s*(.*)$")),
    ("Chapter", re.compile(r"^Chapter ([IVX]+)\.\s*(.*)$")),
    ("Section", re.compile(r"^Section ([IVX]+)\.\s*[—-]+\s*(.*)$")),
    ("Division", re.compile(r"^(First|Second|Third|Fourth|Fifth|Sixth) [Dd]ivision\.\s*[—-]+\s*(.*)$")),
    ("Topic", re.compile(r"^([IVXL]+)\.\s*(?:—\s*)?(.*)$")),
    ("Point", re.compile(r"^(\d+)\.\s+(.*)$")),
    ("Subpoint", re.compile(r"^([A-H])\.\s+(.*)$")),
    ("Subpoint", re.compile(r"^(\d+(?:st|nd|rd|d|th))\.\s+(.*)$")),
]
RANK = {"Part": 0, "Chapter": 1, "Section": 2, "Topic": 3, "Division": 4, "Point": 5, "Subpoint": 6}
SEG = {"Chapter": "ch{r}", "Section": "sec{r}", "Topic": "t{r}", "Division": "div{l}", "Point": "p{n}",
       "Subpoint": "{l}"}
NUMBER = {"Chapter": "Chapter {n}", "Section": "Section {n}", "Division": "{n} division", "Topic": "{n}",
          "Point": "{n}", "Subpoint": "{n}"}
SKIP = re.compile(r"^(the project gutenberg|contents|preface|indexes|index of|the full project gutenberg)", re.I)
HEADINGS = {"h1", "h2", "h3", "h4", "h5", "h6"}
PG = re.compile(r"\[pg\s+(\d+)\]")


def _clean(s: str) -> str:
    return " ".join(s.split())


def _classes(e) -> str:
    return e.get("class") or ""


def _level(title: str) -> tuple[str, str, str] | None:
    for level, pat in PATTERNS:
        m = pat.match(title)
        if m:
            return level, m.group(1), m.group(2).strip().rstrip(".")
    return None


class _Reader:
    """Walks the volumes in reading order, building the tree and each node's Markdown text."""

    def __init__(self):
        self.root = Node(id="strong", level="Work", title="Systematic Theology")
        self.stack: list[Node] = [self.root]
        self.by_id: dict[str, Node] = {}
        self.node: Node | None = None       # the node text goes to; None while skipping
        self.paras: dict[str, list[str]] = {}
        self.page: str | None = None

    # ---- text
    def _inline(self, el) -> str:
        out: list[str] = []

        def rec(e, top=False):
            tag = e.tag if isinstance(e.tag, str) else ""
            cls = _classes(e)
            if "tei-pb" in cls:
                m = PG.search(e.text_content())
                if m:
                    self._turn(m.group(1))
                    out.append(f" <!-- p.{int(m.group(1))} --> ")
            elif tag in ("i", "em") or "italic" in (e.get("style") or ""):
                inner = _clean(e.text_content())
                out.append(f"*{inner}*" if inner else "")
            elif tag == "br":
                out.append(" ")
            else:
                if e.text:
                    out.append(e.text)
                for c in e:
                    rec(c)
            if not top and e.tail:
                out.append(e.tail)

        rec(el, top=True)
        return _clean("".join(out))

    def _turn(self, n: str) -> None:
        self.page = str(int(n))
        if self.node is not None:
            if self.node.page_start is None:
                self.node.page_start = self.page
            self.node.page_end = self.page

    def _add(self, text: str) -> None:
        if self.node is not None and text:
            self.paras.setdefault(self.node.id, []).append(text)

    # ---- structure
    def _heading(self, title: str) -> None:
        if SKIP.match(title):
            self.node = None
            return
        found = _level(title)
        if found is None:
            if self.node is not None:
                self._add(f"**{title}**")
            return
        level, num, rest = found
        if level == "Part":
            nid = f"strong.part{roman_to_int(num)}"
            node = self.by_id.get(nid)
            if node is None:
                node = Node(id=nid, level="Part", number=f"Part {num}",
                            title=re.sub(r"\s*\(Continued\)$", "", rest).rstrip("."))
                self.root.children.append(node)
                self.by_id[nid] = node
            self.stack = [self.root, node]
        else:
            while len(self.stack) > 1 and RANK[self.stack[-1].level] >= RANK[level]:
                self.stack.pop()
            parent = self.stack[-1]
            seg = SEG[level].format(r=roman_to_int(num) if level in ("Chapter", "Section", "Topic") else "",
                                    l=num.lower(), n=num)
            nid = f"{parent.id}.{seg}"
            k = 2
            while nid in self.by_id:          # a number printed twice
                nid = f"{parent.id}.{seg}x{k}"
                k += 1
            node = Node(id=nid, level=level, number=NUMBER[level].format(n=num), title=rest)
            parent.children.append(node)
            self.by_id[nid] = node
            self.stack.append(node)
        self.node = node
        if node.page_start is None and self.page:
            node.page_start = node.page_end = self.page

    def walk(self, el) -> None:
        tag = el.tag if isinstance(el.tag, str) else ""
        cls = _classes(el)
        if tag in HEADINGS or (tag == "div" and "tei-head" in cls.split()):
            # below <h6> Gutenberg marks a heading as <div class="tei-head"> (the six theories of
            # the atonement, "1st."–"6th.")
            self._heading(_clean(el.text_content()))
        elif "tei-pb" in cls:
            m = PG.search(el.text_content())
            if m:
                self._turn(m.group(1))
                self._add(f"<!-- p.{int(m.group(1))} -->")
        elif tag == "p" or "tei-lg" in cls:
            if "tei-lg" in cls:
                text = " / ".join(t for t in (self._inline(l) for l in el.iter() if "tei-l" in _classes(l)
                                              and "tei-lg" not in _classes(l)) if t)
            else:
                text = self._inline(el)
            self._add(text)
        elif tag in ("table", "ul", "ol"):
            self._add(self._inline(el))
        else:
            for c in el:
                self.walk(c)

    def finish(self) -> None:
        for n in self.root.walk():
            paras = self.paras.get(n.id, [])
            text = "\n\n".join(paras)
            text = re.sub(r"\s*(<!-- p\.\d+ -->)\s*", r"\n\n\1\n\n", text).strip()
            text = re.sub(r"(<!-- p\.\d+ -->\s*)+$", "", text).strip()      # a marker with nothing after it
            text = re.sub(r"(<!-- p\.\d+ -->)\s+(?=<!-- p\.)", "", text)     # two in a row: keep the last
            text = re.sub(r"^(<!-- p\.\d+ -->\s*)+", "", text).strip()       # before any text: the page is known
            n.text = text
        for n in self.root.walk():          # parents span their children
            if n.children:
                ps = [int(c.page_start) for c in n.walk() if c.page_start]
                pe = [int(c.page_end) for c in n.walk() if c.page_end]
                if ps:
                    n.page_start = str(min(ps))
                if pe:
                    n.page_end = str(max(pe))


def build(texts_dir: Path) -> Work:
    r = _Reader()
    for role in (None, "vol2", "vol3"):
        doc = html.parse(str(catalog.path(texts_dir, "strong", role)), html.HTMLParser(encoding="utf-8")).getroot()
        r.node = None                       # each volume starts with Gutenberg's own pages
        r.walk(doc.find("body"))
    r.finish()
    return Work(
        id="strong", author="Augustus Hopkins Strong", title="Systematic Theology", year=1907,
        tradition="Baptist (Calvinistic)",
        levels=["Part", "Chapter", "Section", "Topic (I.)", "Division", "Point (1.)", "Subpoint (A.)"],
        file_level="Chapter", root=r.root,
        page_note="Print-edition page numbers (Judson Press, 1907, one-volume pagination), from the "
                  "[pg N] markers of Project Gutenberg's edition.",
    )
