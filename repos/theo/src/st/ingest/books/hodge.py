"""Charles Hodge, Systematic Theology (3 vols), CCEL PDFs.

Structure: Volume > Part > Chapter > §. Every outline entry starts a new PDF
page, and each page begins with a running header (the current node's title),
so a node's text is simply its pages minus headers and page numbers.

Print-edition page numbers come from the hidden "Index of Pages of the Print
Edition" at the end of each volume: each label there links to the PDF page
where that print page begins.
"""

from __future__ import annotations

import re
from pathlib import Path

from st import catalog
from st.ingest.pdf import join_lines, link_targets, norm_key, normalize, outline, page_texts
from st.model import Node, Work, roman_to_int, strip_markers

VOLUMES = (1, 2, 3)                 # files: catalog.yaml roles vol1..vol3
SKIP_TOP = {"Cover", "About this book", "Table of Contents", "Title", "Prefatory", "Indexes"}
PRINT_INDEX = "Index of Pages of the Print Edition"
ROMAN_TITLES = ["I", "II", "III", "IV", "V", "VI"]

_NUM_LINE = re.compile(r"^\s*\d{1,4}\s*$")


def print_page_map(path: Path, pages: list[str], index_page: int) -> dict[int, str]:
    """PDF page -> print page shown at the top of that PDF page."""
    targets: list[int] = []
    labels: list[str] = []
    for p in range(index_page, len(pages) + 1):
        targets += link_targets(path, p)
        body = pages[p - 1].replace(PRINT_INDEX, " ")
        labels += re.findall(r"(?<!\S)(\d+|[ivxlc]+)(?!\S)", body)
    labels = fix_label_typos(labels[: len(targets)])
    starts = sorted(zip(targets, range(len(labels))), key=lambda t: (t[0], t[1]))
    top: dict[int, str] = {}
    current = None
    j = 0
    for pdfp in range(1, len(pages) + 1):
        # print pages that started on an earlier PDF page determine this page's top
        while j < len(starts) and starts[j][0] < pdfp:
            current = labels[starts[j][1]]
            j += 1
        # a print page beginning on this PDF page with nothing earlier: use it
        if current is None and j < len(starts) and starts[j][0] == pdfp:
            current = labels[starts[j][1]]
        if current is not None:
            top[pdfp] = current
    return top


def fix_label_typos(labels: list[str]) -> list[str]:
    """The CCEL index has occasional typos ('264' between 253 and 255).
    Arabic labels should run in sequence; replace any that don't fit their neighbours."""
    out = list(labels)
    for i in range(1, len(out) - 1):
        a, b, c = out[i - 1], out[i], out[i + 1]
        if a.isdigit() and b.isdigit() and c.isdigit():
            ia, ib, ic = int(a), int(b), int(c)
            if not (ia <= ib <= ic) and ic - ia in (1, 2):
                out[i] = str(ia + 1)
    return out


def clean_page(text: str, titles: set[str]) -> str:
    lines = normalize(text).split("\n")
    out = []
    first = True
    for l in lines:
        s = l.strip()
        if first and s:
            first = False
            if norm_key(s) in titles:       # running header
                continue
        if _NUM_LINE.match(l):
            continue
        k = norm_key(s)
        if k and k in titles:               # repeated heading lines ("§ 1. ...", "CHAPTER XVII.")
            continue
        out.append(l)
    return "\n".join(out).strip("\n")


def heading_keys(title: str, number: str) -> set[str]:
    keys = {norm_key(title)}
    # "2. Justification is a Forensic Act." also appears as "§ 2. Justification…"
    m = re.match(r"^(\d+)\.\s*(.*)$", title)
    if m:
        keys |= {norm_key(m.group(2)), norm_key("§" + title), norm_key(f"§ {m.group(1)}. {m.group(2)}")}
    m = re.match(r"^Chapter ([IVXLC]+)\.\s*(.*)$", title, re.I)
    if m:
        keys |= {norm_key(f"Chapter {m.group(1)}."), norm_key(m.group(2))}
    keys.discard("")
    return keys


def build(texts_dir: Path) -> Work:
    root = Node(id="hodge", level="Work", title="Systematic Theology")
    for vol in VOLUMES:
        path = catalog.path(texts_dir, "hodge", f"vol{vol}")
        pages = page_texts(path)
        items = outline(path)
        index_page = next(i.page for i in items if i.title == PRINT_INDEX)
        top_label = print_page_map(path, pages, index_page)
        volnode = Node(id=f"hodge.vol{vol}", level="Volume", number=f"Volume {ROMAN_TITLES[vol - 1]}",
                       title="")
        root.children.append(volnode)

        # Keep only the body: drop front matter and indexes.
        body: list[tuple[int, int, str]] = []   # (depth, page, title)
        skipping = False
        for it in items:
            if it.depth == 0:
                skipping = it.title in SKIP_TOP
            if not skipping:
                body.append((it.depth, it.page, it.title))
        end_page = next(i.page for i in items if i.title == "Indexes")

        stack: list[tuple[int, Node]] = [(-1, volnode)]
        all_titles: set[str] = set()
        for _, _, t in body:
            all_titles |= heading_keys(t, "")
        chapter_counter: dict[str, int] = {}
        for k, (depth, page, title) in enumerate(body):
            nxt = body[k + 1][1] if k + 1 < len(body) else end_page
            while stack[-1][0] >= depth:
                stack.pop()
            parent = stack[-1][1]
            node = make_node(parent, depth, title, chapter_counter)
            text_pages = []
            for p in range(page, min(nxt, end_page)):
                pg = clean_page(pages[p - 1], all_titles)
                label = top_label.get(p)
                text_pages.append(f"<!-- p.{label} -->\n{pg}" if label else pg)
            # If the next item is a child starting on the same page, this node has no own text.
            node.text = join_lines("\n\n".join(text_pages)) if text_pages else ""
            node.text = re.sub(r"\s*(<!-- p\.\S+ -->)\s*", r"\n\n\1\n\n", node.text).strip()
            if not strip_markers(node.text).strip():
                node.text = ""
            node.page_start = top_label.get(page)
            parent.children.append(node)
            stack.append((depth, node))
        set_page_ends(volnode, top_label, end_page)
    return Work(
        id="hodge", author="Charles Hodge", title="Systematic Theology", year=1871,
        tradition="Old Princeton (Reformed)", levels=["Volume", "Part", "Chapter", "§"],
        file_level="Chapter", root=root,
        page_note="Print-edition page numbers (Scribner, 1871–73), from the CCEL page index; accurate to about ±1 page.",
    )


def make_node(parent: Node, depth: int, title: str, counter: dict[str, int]) -> Node:
    title = title.strip()
    if depth == 0:   # Part or Introduction
        m = re.match(r"^Part ([IVX]+)\.?\s*(.*)$", title)
        if m:
            n = roman_to_int(m.group(1))
            assert n is not None
            rest = m.group(2).strip(". ")
            if "continued" in rest.lower():
                rest = PART_TITLES.get(n, "") + " (continued)"
            return Node(id=f"{parent.id}.part{n}", level="Part", number=f"Part {m.group(1)}",
                        title=rest.strip())
        return Node(id=f"{parent.id}.intro", level="Part", title=title.strip(". "))
    if depth == 1:   # Chapter
        m = re.match(r"^Chapter ([IVXLC]+)\.?\s*(.*)$", title, re.I)
        counter[parent.id] = counter.get(parent.id, 0) + 1
        if m:
            n = roman_to_int(m.group(1))
            assert n is not None
            counter[parent.id] = n
            return Node(id=f"{parent.id}.ch{n}", level="Chapter", number=f"Chapter {m.group(1).upper()}",
                        title=m.group(2).strip(". "))
        # Eschatology's later chapters are unnumbered in the outline.
        n = counter[parent.id]
        return Node(id=f"{parent.id}.ch{n}", level="Chapter", number=f"Chapter {ROMAN[n]}",
                    title=title.strip(". "))
    m = re.match(r"^(\d+)\.\s*(.*)$", title)
    if m:
        return Node(id=f"{parent.id}.s{m.group(1)}", level="§", number=f"§ {m.group(1)}",
                    title=m.group(2).strip(". "))
    counter[parent.id] = counter.get(parent.id, 0) + 1
    return Node(id=f"{parent.id}.x{counter[parent.id]}", level="§", title=title.strip(". "))


ROMAN = ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"]
PART_TITLES = {3: "Soteriology"}


def set_page_ends(vol: Node, top_label: dict[int, str], end_page: int) -> None:
    nodes = [n for n in vol.walk()][1:]
    for i, n in enumerate(nodes):
        # end = start of the next node in reading order that is not a descendant
        desc = {d.id for d in n.walk()}
        nxt = next((m for m in nodes[i + 1:] if m.id not in desc), None)
        n.page_end = (nxt.page_start if nxt else top_label.get(end_page - 1)) or n.page_start
