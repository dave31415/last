"""Read and write the master copy in data/books/.

Layout: data/books/<category>/<work>/, where category is the folder path under
texts/ (theology/systematic, standards/confessions, apologetics, …). Directories mirror the
tree down to the work's file_level; each file_level node is one Markdown file,
and the nodes below it are headings inside it. A work whose file_level is
"Work" (a catechism, the creeds) is a single file.

Every node heading carries its ID and metadata:

    ## § 2. Justification is a Forensic Act {#hodge.vol3.part3.ch17.s2}
    <!-- node {"level": "§", "number": "§ 2", "title": "...", "pages": ["118", "134"]} -->

Node IDs are hierarchical (parent = ID minus its last segment), so the tree
is rebuilt from IDs alone; file and heading order give sibling order.
Nodes above file_level that have their own text get an `_index.md`.
"""

from __future__ import annotations

import json
import re
import shutil
from pathlib import Path

import yaml

from st.model import Node, Work, slugify


HEADING = re.compile(r"^(#{1,6}) (.*?) \{#([\w.-]+)\}\s*$")
META = re.compile(r"^<!-- node (\{.*\}) -->\s*$")


def _meta(n: Node) -> str:
    d = {"level": n.level, "number": n.number, "title": n.title,
         "pages": [n.page_start, n.page_end]}
    if n.kind != "body":
        d["kind"] = n.kind
    return "<!-- node " + json.dumps(d, ensure_ascii=False) + " -->"


def _name(ord_: int, n: Node) -> str:
    seg = n.id.rsplit(".", 1)[-1]
    slug = slugify(n.title) if n.title and n.level != "Volume" else ""
    return f"{ord_:02d}-{seg}" + (f"-{slug}" if slug and slug != seg else "")


def _render(n: Node, depth: int) -> list[str]:
    out = [f"{'#' * min(depth, 6)} {n.heading} {{#{n.id}}}", _meta(n), ""]
    if n.text:
        out += [n.text, ""]
    for c in n.children:
        out += _render(c, depth + 1)
    return out


def write_work(work: Work, books_dir: Path) -> Path:
    for old in books_dir.glob(f"**/{work.id}"):       # the work may have changed category
        if (old / "_book.yaml").exists():
            shutil.rmtree(old)
    wdir = books_dir / work.category / work.id
    if wdir.exists():
        shutil.rmtree(wdir)
    wdir.mkdir(parents=True)
    manifest = {
        "id": work.id, "author": work.author, "title": work.title, "year": work.year,
        "tradition": work.tradition, "levels": work.levels, "file_level": work.file_level,
        "page_note": work.page_note, "category": work.category, "short": work.short, "tags": work.tags,
    }
    (wdir / "_book.yaml").write_text(yaml.safe_dump(manifest, sort_keys=False, allow_unicode=True))

    def emit(n: Node, d: Path, ord_: int) -> None:
        is_file = n.level == work.file_level or not n.children or (work.file_level == "Top" and d == wdir)
        if is_file:
            (d / f"{_name(ord_, n)}.md").write_text("\n".join(_render(n, 1)).rstrip() + "\n")
            return
        sub = d / _name(ord_, n)
        sub.mkdir()
        (sub / "_index.md").write_text("\n".join(
            [f"# {n.heading} {{#{n.id}}}", _meta(n), ""] + ([n.text, ""] if n.text else [])
        ).rstrip() + "\n")
        for i, c in enumerate(n.children, 1):
            emit(c, sub, i)

    if work.file_level == "Work":
        lines: list[str] = []
        for c in work.root.children:
            lines += _render(c, 1)
        (wdir / f"{work.id}.md").write_text("\n".join(lines).rstrip() + "\n")
        return wdir
    for i, c in enumerate(work.root.children, 1):
        emit(c, wdir, i)
    return wdir


# --------------------------------------------------------------------- reading

def _parse_file(path: Path) -> list[tuple[str, dict, str]]:
    """[(id, meta, own_text)] in order."""
    nodes: list[tuple[str, dict, list[str]]] = []
    lines = path.read_text().split("\n")
    i = 0
    while i < len(lines):
        m = HEADING.match(lines[i])
        if m:
            meta = {}
            if i + 1 < len(lines) and (mm := META.match(lines[i + 1])):
                meta = json.loads(mm.group(1))
                i += 1
            nodes.append((m.group(3), meta, []))
        elif nodes:
            nodes[-1][2].append(lines[i])
        i += 1
    return [(nid, meta, "\n".join(body).strip()) for nid, meta, body in nodes]


def work_dir(work_id: str, books_dir: Path) -> Path:
    for p in books_dir.glob(f"**/{work_id}/_book.yaml"):
        return p.parent
    raise FileNotFoundError(f"No work {work_id!r} under {books_dir}")


def read_work(work_id: str, books_dir: Path) -> Work:
    wdir = work_dir(work_id, books_dir)
    man = yaml.safe_load((wdir / "_book.yaml").read_text())
    root = Node(id=work_id, level="Work", title=man["title"])
    by_id: dict[str, Node] = {work_id: root}
    files: list[Path] = []

    def collect(d: Path) -> None:
        if (d / "_index.md").exists():
            files.append(d / "_index.md")
        for p in sorted(d.iterdir()):
            if p.is_dir():
                collect(p)
            elif p.suffix == ".md" and p.name != "_index.md":
                files.append(p)

    collect(wdir)
    for f in files:
        for nid, meta, text in _parse_file(f):
            pages = meta.get("pages") or [None, None]
            n = Node(id=nid, level=meta.get("level", ""), title=meta.get("title", ""),
                     number=meta.get("number", ""), text=text,
                     page_start=pages[0], page_end=pages[1], kind=meta.get("kind", "body"))
            n.file = f"{f.relative_to(books_dir)}#{nid}"  # type: ignore[attr-defined]
            parent = by_id.get(nid.rsplit(".", 1)[0])
            if parent is None:
                raise ValueError(f"{f}: node {nid} has no parent in the tree")
            if nid in by_id:
                raise ValueError(f"{f}: duplicate node id {nid}")
            parent.children.append(n)
            by_id[nid] = n
    return Work(id=work_id, author=man["author"], title=man["title"], year=man["year"],
                tradition=man["tradition"], levels=man["levels"], file_level=man["file_level"],
                root=root, page_note=man.get("page_note", ""),
                category=str(wdir.parent.relative_to(books_dir)), short=man.get("short", ""),
                tags=man.get("tags") or [])


def work_ids(books_dir: Path) -> list[str]:
    return sorted(p.parent.name for p in books_dir.glob("**/_book.yaml"))
