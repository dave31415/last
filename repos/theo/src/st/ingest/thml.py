"""Generic importer for CCEL ThML books (https://ccel.org).

The book's own <div1>…<div6> hierarchy becomes the Node tree. Numbers are read from
titles ("BOOK FIRST", "Chapter 3.", "Lecture IV.", "IX. …") to give readable IDs
(`inst.b1.ch3`) and citations; unnumbered divisions are cited by heading.

- <pb n="…"/> page breaks become `<!-- p.N -->` markers and node page ranges
  (print pages of the edition CCEL transcribed). Many CCEL books have none.
- <note> becomes a Markdown footnote on the node that contains it.
- <glossary><term/><def/></glossary> (dictionaries) becomes one child node per entry.
- Commentaries (Spec.commentary): each <div class="Commentary" id="Bible:Rom.1.5"> that follows a
  <scripCom> marker becomes its own section, titled by its passage ("Romans 1:5", "Acts 1:1–5"),
  so every comment is reachable by reference (st.index.passages). Text before the first one
  (an introduction, the author's translation) stays with the enclosing division.
- Title pages, indexes, tables of contents and acknowledgements are skipped;
  prefaces and dedications are kept but marked front matter (left out of search
  unless --all).
"""

from __future__ import annotations

import copy
import re
from dataclasses import dataclass, field
from pathlib import Path

from lxml import etree

from st.bible import Ref, book_name
from st.model import Node, Work, roman_to_int, slugify

SKIP = re.compile(r"^(title page|indexes|index\b|contents|table of contents|acknowledg|index to notes)", re.I)
FRONT = re.compile(r"^(preface|prefatory|dedication|translator|editor|advertisement|to the reader|postscript)", re.I)
ORDINAL = {"first": 1, "second": 2, "third": 3, "fourth": 4, "fifth": 5, "sixth": 6, "seventh": 7,
           "eighth": 8, "ninth": 9, "tenth": 10}
NUMBERED = re.compile(
    # 'Question. 2 - …' (the Summa's form) as well as 'Question 2'
    r"^(?:(book|part|chapter|lecture|section|sermon|article|question|discourse|essay|letter|period|"
    r"division|lect\.|ch\.|chap\.)\.?\s+)?"
    r"([ivxlc]+|\d+|" + "|".join(ORDINAL) + r")\b[.:—–-]?\s*(.*)$", re.I)
DIVS = [f"div{i}" for i in range(1, 7)]
BLOCK = {"p", "blockquote", "h1", "h2", "h3", "h4", "h5", "h6", "table", "ul", "ol", "dl", "pre", "verse"}


@dataclass
class Spec:
    path: Path
    id: str
    author: str
    title: str
    year: int
    tradition: str
    category: str
    short: str = ""
    levels: list[str] = field(default_factory=lambda: ["Part", "Chapter", "Section", "Subsection"])
    file_level: str | None = None          # default "Top": one Markdown file per top-level division
    tags: list[str] = field(default_factory=list)
    skip: list[str] = field(default_factory=list)   # extra div titles (regexes) to skip
    # CCEL div title, or div id where titles repeat ("iv.i"), → the edition's own heading
    retitle: dict[str, str] = field(default_factory=dict)
    # CCEL div title → a regex for the rows of its parallel-column table that start a new section
    # (the Formula of Concord in Schaff: Latin | English, articles headed by capitals rows)
    split_table: dict[str, str] = field(default_factory=dict)
    note: str = ""
    commentary: bool = False               # split at CCEL <div class="Commentary"> passages
    # A regex for paragraphs that start a section inside a division, for books whose sections CCEL
    # leaves unmarked (Boyce's "II. ALMOST UNIVERSAL BELIEF IN GOD."): group 1 the number (Roman or
    # Arabic), group 2 the title. The text after one, to the next or the division's end, is its own.
    sections: str = ""


def _tidy(s: str) -> str:
    s = " ".join(s.split()).strip()
    if s.isupper() and len(s) > 3:
        small = {"of", "the", "and", "in", "to", "a", "an", "or", "for", "on", "with", "by", "as", "at", "from"}
        words = s.lower().split()
        s = " ".join(w if (i and w in small) else w.capitalize() for i, w in enumerate(words))
    return s.rstrip(" .")


def _split_table(el, heading: str) -> None:  # noqa: C901
    """Turn a division's parallel-column table into sections, in place: rows whose last (English)
    cell matches `heading` start a new child division; every other row's last cell becomes text in
    the current one. Other columns (the Latin) are dropped. Page breaks from the first table on
    (between the tables or inside them) move with the text, so pages stay right."""
    tables = list(el.iter("table"))
    if not tables:
        return
    tag = f"div{int(el.tag[3:]) + 1}"
    lead: list = []                            # text before the first heading stays in the division
    sections: list = []
    seen_pages: set[str] = set()
    started = False
    for x in list(el.iter("table", "tr", "pb")):
        if x is tables[0]:
            started = True
        if not started or x.tag == "table":
            continue
        put = sections[-1].append if sections else lead.append
        if x.tag == "pb":
            if x.get("n") and x.get("n") not in seen_pages:
                seen_pages.add(x.get("n"))
                put(etree.Element("pb", n=x.get("n")))
            if x.getparent() is not None:
                x.getparent().remove(x)
            continue
        cells = [c for c in x if isinstance(c.tag, str) and c.tag in ("td", "th")]
        if not cells:
            continue
        cell = cells[-1]
        text = " ".join("".join(cell.itertext()).split())
        if not text:
            continue
        if re.fullmatch(heading, text):
            sections.append(etree.Element(tag, title=text.rstrip(",;: ")))
            continue
        blocks = [c for c in cell if isinstance(c.tag, str) and c.tag in BLOCK]
        if blocks:
            for b in blocks:
                put(copy.deepcopy(b))
        else:
            para = etree.Element("p")
            para.text = cell.text
            for c in cell:
                para.append(copy.deepcopy(c))
            put(para)
    for table in tables:
        if table.getparent() is not None:
            table.getparent().remove(table)
    for x in lead + sections:
        el.append(x)


def _number(title: str) -> tuple[str, str, int | None, str]:
    """→ (label, numstr, value, rest). 'BOOK FIRST. OF THE…' → ('Book', '1', 1, 'Of the…')."""
    m = NUMBERED.match(title)
    if not m:
        return "", "", None, title
    label, num, rest = m.group(1) or "", m.group(2), m.group(3)
    if not label and not re.fullmatch(r"[IVXLC]+|\d+", num):   # bare "first" is a word, not a number
        return "", "", None, title
    val = ORDINAL.get(num.lower()) or (int(num) if num.isdigit() else roman_to_int(num))
    if val is None:
        return "", "", None, title
    shown = str(val) if num.lower() in ORDINAL else num.upper() if not num.isdigit() else num
    label = {"lect.": "Lecture", "ch.": "Chapter", "chap.": "Chapter"}.get(label.lower(), label.title())
    return label, shown, val, rest


class Builder:
    def __init__(self, spec: Spec):
        self.spec = spec
        self.page: str | None = None       # current print page

    # ---- text
    def _inline(self, el, notes: list[str]) -> str:
        out: list[str] = []

        def rec(e, top=False):
            tag = e.tag if isinstance(e.tag, str) else ""
            if tag == "note":
                notes.append(" ".join("".join(e.itertext()).split()))
                out.append(f"[^{len(notes)}]")
            elif tag == "pb":
                n = e.get("n")
                if n:
                    self.page = n
                    out.append(f" <!-- p.{n} --> ")
            elif tag in ("i", "em") or (tag == "span" and "ital" in (e.get("class") or "")):
                inner = " ".join("".join(e.itertext()).split())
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
        s = " ".join("".join(out).split())
        return re.sub(r"\s+(\[\^\d+\])", r"\1", s)

    def _block(self, el, notes) -> str:
        tag = el.tag
        if tag in ("h1", "h2", "h3", "h4", "h5", "h6"):
            t = self._inline(el, notes)
            return f"**{_tidy(t)}**" if t else ""
        if tag in ("ul", "ol"):
            return "\n".join("- " + self._inline(li, notes) for li in el if li.tag == "li")
        if tag == "blockquote":
            inner = [self._inline(c, notes) for c in el if c.tag in BLOCK] or [self._inline(el, notes)]
            return "\n>\n".join("> " + t for t in inner if t)
        return self._inline(el, notes)

    # ---- tree
    PREFIX = {"Book": "b", "Part": "pt", "Chapter": "ch", "Lecture": "l", "Section": "s", "Sermon": "sermon",
              "Article": "a", "Question": "q", "Discourse": "d", "Essay": "e", "Letter": "letter", "Period": "period",
              "Division": "div"}

    def _seg(self, label: str, val: int | None, i: int, used: set[str]) -> str:
        """'Book', 3 → 'b3'; unlabelled 'IX.' → 'n9'; unnumbered → 'x<position>'."""
        seg = f"{self.PREFIX.get(label, 'n')}{val}" if val is not None else f"x{i}"
        if val is None and re.fullmatch(r"[A-Z]", raw_title := self._raw):
            seg = raw_title.lower()
        if seg in used:
            seg = f"x{i}"
        used.add(seg)
        return seg

    def div(self, el, parent: Node, depth: int, i: int, used: set[str]) -> Node | None:
        raw = (el.get("title") or "").strip()
        raw = self.spec.retitle.get(el.get("id") or "", self.spec.retitle.get(raw, raw))
        if not raw or SKIP.match(raw) or any(re.search(p, raw, re.I) for p in self.spec.skip):
            # a page break inside a skipped division still moves the page on
            for pb in el.iter("pb"):
                if pb.get("n"):
                    self.page = pb.get("n")
            return None
        if re.fullmatch(r"[A-Z]", raw):            # a dictionary letter, not the numeral C or I
            label, num, val, rest = "", "", None, raw
        else:
            label, num, val, rest = _number(raw)
        if raw in self.spec.split_table:
            _split_table(el, self.spec.split_table[raw])
        levels = self.spec.levels
        level = label or (levels[depth - 1] if depth - 1 < len(levels) else "Section")
        self._raw = raw
        node = Node(id=f"{parent.id}.{self._seg(label, val, i, used)}", level=level,
                    number=f"{label} {num}".strip() if num else "",
                    title=_tidy(rest.lstrip("-–—: ")) if num else _tidy(raw),
                    kind="front_matter" if FRONT.match(raw) else "body")
        node.page_start = self.page
        self._fill(node, el, depth, raw)
        return node

    def _fill(self, node: Node, el, depth: int, raw: str) -> None:  # noqa: C901
        """The division's text, footnotes and child divisions."""
        notes: list[str] = []
        paras: list[str] = []
        kids_used: set[str] = set()
        k = 0
        section_re = re.compile(self.spec.sections) if self.spec.sections else None
        own: tuple[list[str], list[str]] | None = None    # the division's own text, once a section starts
        section: Node | None = None                         # the section text goes to
        marker = ""                     # osisRef of the last <scripCom type="Commentary"> seen
        items = list(self._flat(el))
        while items:
            c = items.pop(0)
            tag = c.tag if isinstance(c.tag, str) else ""
            if self.spec.commentary and tag:
                for m in ([c] if tag == "scripCom" else c.iter("scripCom")):
                    if m.get("type") == "Commentary" and m.get("osisRef"):
                        marker = m.get("osisRef")
            if self._is_commentary(c):
                if not self._refs_for(c, marker):          # no passage to file it under:
                    items[:0] = list(self._flat_inside(c))  # its content stays with this division
                    continue
                child = self.commentary(c, node, depth + 1, kids_used, marker)
                if child is not None:
                    node.children.append(child)
            elif tag in DIVS:
                k += 1
                child = self.div(c, node, depth + 1, k, kids_used)
                if child is not None:
                    node.children.append(child)
            elif tag == "glossary":
                self.glossary(c, node, kids_used)
            elif tag == "pb":
                if c.get("n"):
                    self.page = c.get("n")
                    paras.append(f"<!-- p.{self.page} -->")
            elif tag in BLOCK:
                if tag in ("h1", "h2", "h3") and not paras and _tidy(self._inline(c, [])) .lower() in \
                        (raw.lower().rstrip(". "), _tidy(raw).lower()):
                    continue                    # the division's own title repeated as a heading
                m = section_re.fullmatch(" ".join(self._inline(c, []).split())) if section_re else None
                if m:
                    if own is None:
                        own = (paras, notes)
                    else:
                        assert section is not None
                        self._set_text(section, paras, notes)
                    k += 1
                    num = m.group(1)
                    val = int(num) if num.isdigit() else roman_to_int(num.upper())
                    level = self.spec.levels[depth] if depth < len(self.spec.levels) else "Section"
                    self._raw = ""
                    child = Node(id=f"{node.id}.{self._seg('Section', val, k, kids_used)}", level=level,
                                 number=num.upper() if not num.isdigit() else num,
                                 title=_tidy(m.group(2)), kind=node.kind)
                    child.page_start = self.page
                    node.children.append(child)
                    section = child
                    paras, notes = [], []
                    continue
                t = self._block(c, notes)
                if t:
                    paras.append(t)
        if own is not None:                     # the last section's text, then the division's own
            assert section is not None
            self._set_text(section, paras, notes)
            paras, notes = own
        self._set_text(node, paras, notes)

    def _set_text(self, node: Node, paras: list[str], notes: list[str]) -> None:
        text = "\n\n".join(paras)
        if notes:
            text += "\n\n" + "\n".join(f"[^{j}]: {n}" for j, n in enumerate(notes, 1))
        node.text = text.strip()
        node.page_end = self.page

    def _is_commentary(self, c) -> bool:
        return (self.spec.commentary and isinstance(c.tag, str) and c.tag == "div"
                and "Commentary" in (c.get("class") or ""))

    def _refs_for(self, el, marker: str) -> list:
        own = el.get("id") or ""
        return osis_refs(own if own.startswith("Bible:") else marker)

    def _flat_inside(self, el):
        """A Commentary div's own content, looked through like any plain wrapper."""
        saved, self.spec.commentary = self.spec.commentary, False
        try:
            return list(self._flat(el))
        finally:
            self.spec.commentary = saved

    def commentary(self, el, parent: Node, depth: int, used: set[str], marker: str = "") -> Node | None:
        """A <div class="Commentary"> as a section titled by its passage: from its own id
        ("Bible:Acts.1.1-Acts.1.5") or else from the <scripCom> marker just before it."""
        refs = self._refs_for(el, marker)
        if not refs:
            return None
        title = "; ".join(str(r) for r in refs)
        r = refs[0]
        seg = f"v{r.v1}" if r.ch1 == r.ch2 and r.v1 == r.v2 else \
              f"v{r.v1}-{r.v2}" if r.ch1 == r.ch2 else f"v{r.ch1}_{r.v1}-{r.ch2}_{r.v2}"
        if r.v1 is None:
            seg = f"c{r.ch1}" if r.ch1 == r.ch2 else f"c{r.ch1}-{r.ch2}"
        base, n = seg, 2
        while seg in used:
            seg, n = f"{base}_{n}", n + 1
        used.add(seg)
        node = Node(id=f"{parent.id}.{seg}", level="Passage", title=title, kind="body")
        node.page_start = self.page
        self._fill(node, el, depth, "")
        return node

    def _flat(self, el):
        """Children, looking through plain wrappers (<div class=…>, <section>) that are not
        numbered divisions or text blocks: commentaries keep their prose inside them."""
        for c in el:
            tag = c.tag if isinstance(c.tag, str) else ""
            if self._is_commentary(c):
                yield c                         # a passage section of its own, not a wrapper
            elif tag in ("div", "section", "span") and any(
                    isinstance(g.tag, str) and (g.tag in BLOCK or g.tag in DIVS or g.tag in ("div", "pb"))
                    for g in c):
                yield from self._flat(c)
            else:
                yield c

    def glossary(self, el, parent: Node, used: set[str]) -> None:
        term = None
        for c in el:
            if c.tag == "term":
                term = " ".join("".join(c.itertext()).split())
            elif c.tag == "def" and term:
                notes: list[str] = []
                body = "\n\n".join(t for t in (self._block(p, notes) for p in c if p.tag in BLOCK) if t) \
                    or self._inline(c, notes)
                if notes:
                    body += "\n\n" + "\n".join(f"[^{j}]: {n}" for j, n in enumerate(notes, 1))
                seg = slugify(term, 40).replace("-", "_") or f"e{len(parent.children) + 1}"
                if seg[0].isdigit():
                    seg = "e" + seg
                base, n = seg, 2
                while seg in used:
                    seg, n = f"{base}_{n}", n + 1
                used.add(seg)
                parent.children.append(Node(id=f"{parent.id}.{seg}", level="Entry", title=term,
                                            text=body, page_start=self.page, page_end=self.page))
                term = None

    def build(self) -> Work:
        s = self.spec
        tree = etree.parse(str(s.path), etree.XMLParser(recover=True, huge_tree=True))
        body = tree.find(".//ThML.body")
        root = Node(id=s.id, level="Work", title=s.title)
        used: set[str] = set()
        tops = [c for c in body if isinstance(c.tag, str) and c.tag in DIVS]
        # a single wrapping div1 ("Of the Mortification of Sin in Believers") is the work itself
        kept = [c for c in tops if not SKIP.match(s.retitle.get(t := (c.get("title") or "").strip(), t))]
        if len(kept) == 1 and any(isinstance(g.tag, str) and g.tag in DIVS for g in kept[0]):
            tops = [g for g in kept[0] if isinstance(g.tag, str) and g.tag in DIVS]
        for k, c in enumerate(tops, 1):
            n = self.div(c, root, 1, k, used)
            if n is not None:
                root.children.append(n)
        pages = any(n.page_start for n in root.walk())
        note = s.note or ("Print pages from CCEL page breaks." if pages else
                          "This CCEL edition has no page numbers; cite by division.")
        return Work(id=s.id, author=s.author, title=s.title, year=s.year, tradition=s.tradition,
                    levels=s.levels, file_level=s.file_level or "Top", root=root, page_note=note, category=s.category, short=s.short, tags=s.tags)


OSIS_BOOK = {"Phlm": "Philemon", "Song": "Song of Solomon", "Rev": "Revelation of John"}


def osis_refs(osis: str) -> list:
    """'Bible:Acts.1.1-Acts.1.5 Bible:Luke.6.20-Luke.6.26' → [Ref, Ref]; whole chapters
    ('Bible:Acts.1') have no verses."""
    out = []
    for part in osis.split():
        m = re.fullmatch(r"Bible:([1-3]?[A-Za-z]+)\.(\d+)(?:\.(\d+))?(?:-(?:[1-3]?[A-Za-z]+\.)?(\d+)(?:\.(\d+))?)?",
                         part)
        if not m:
            continue
        code, c1, v1, c2, v2 = m.groups()
        book = OSIS_BOOK.get(code) or book_name(code)
        if not book:
            continue
        c1 = int(c1)
        if v1 is None:                                   # a whole chapter (or chapters)
            out.append(Ref(book, c1, None, int(c2) if c2 else c1, None))
        elif c2 and v2:                                  # Acts.1.1-Acts.1.5 or across chapters
            out.append(Ref(book, c1, int(v1), int(c2), int(v2)))
        elif c2:                                         # Rom.1.1-5 (verse only after the dash)
            out.append(Ref(book, c1, int(v1), c1, int(c2)))
        else:
            out.append(Ref(book, c1, int(v1), c1, int(v1)))
    return out


def build(spec: Spec) -> Work:
    return Builder(spec).build()
