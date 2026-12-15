"""Citations and Sources lines for nodes, in each work's citation style.

A work's style is its catalog `cite.style`, else its shelf's `cite` (catalog.yaml `shelves:`),
else "divisions":

  classic        the six systematics: 'Hodge, ST III Pt III ch. XVII § 2, p. 118'
  confessional   'WCF 11.1', 'WSC Q. 33', 'HC Q. 1 (LD 1)', 'The Nicene Creed (381)'
  sermon         'Spurgeon, MTP 17, No. 979 II, pdf p. 7'
  divisions      every division, numbered ones by number, the rest by title:
                 'Henry, Commentary "Romans" ch. VIII, p. 363'

Whatever the style, a section on a Bible passage (a commentary's) is cited by it:
'Calvin on Romans 8:28', 'Henry on Acts 1:6–11, p. 1'.
"""

from __future__ import annotations

import re
import sqlite3
from dataclasses import dataclass
from functools import lru_cache

from st import catalog
from st.errors import NotFound
from st.model import strip_markers
from st.text import CAPS_RUN, tidy_title


@dataclass(frozen=True)
class _Catalog:
    """What catalog.yaml says about citing each work."""
    entries: dict[str, catalog.Entry]
    short: dict[str, str]            # work → the name it is cited by; else the author's surname
    book_abbr: dict[str, str]        # work → abbreviation, for the classic style
    pdf_paged: frozenset[str]        # works whose pages are PDF pages
    unpaged: frozenset[str]          # works cited without pages
    shelf_style: dict[str, str]      # category → its shelf's citation style


@lru_cache(maxsize=1)
def _catalog() -> _Catalog:
    cat = catalog.entries()
    return _Catalog(
        entries=cat,
        short={w: e.cite["name"] for w, e in cat.items() if e.cite.get("name")},
        book_abbr={w: e.cite["abbr"] for w, e in cat.items() if e.cite.get("style") == "classic"},
        pdf_paged=frozenset(w for w, e in cat.items() if e.kind == "work" and e.pages == "pdf"),
        unpaged=frozenset(w for w, e in cat.items() if e.kind == "work" and e.pages == "none"),
        shelf_style={c["id"]: s.cite for s in catalog.shelves() for c in s.categories if s.cite})


def style(w: sqlite3.Row) -> str:
    """The citation style of a work (a row of the works table)."""
    c = _catalog()
    e = c.entries.get(w["id"])
    return (e and e.cite.get("style")) or c.shelf_style.get(w["category"] or "") or "divisions"


def ancestors(db: sqlite3.Connection, node_id: str) -> list[sqlite3.Row]:
    """The node and every node above it, from the top of the work down."""
    rows = []
    node_row = "SELECT * FROM nodes WHERE id=?"
    cur = db.execute(node_row, (node_id,)).fetchone()
    while cur is not None:
        rows.append(cur)
        cur = db.execute(node_row, (cur["parent_id"],)).fetchone()
    return list(reversed(rows))


def _work(db: sqlite3.Connection, anc: list[sqlite3.Row]) -> sqlite3.Row:
    sql = "SELECT * FROM works WHERE id=?"
    return db.execute(sql, (anc[0]["work_id"],)).fetchone()


def cite(db: sqlite3.Connection, node_id: str, page: str | None = None) -> str:
    """Citation in the author's own divisions, e.g. 'Hodge, ST III, Ch. XVII § 2, p. 118'."""
    anc = ancestors(db, node_id)
    if not anc:
        return node_id
    w = _work(db, anc)
    s = style(w)
    if s == "confessional":
        return _cite_confessional(w, anc)
    if s == "sermon":
        return _cite_sermon(w, anc, page)
    pg = page or anc[-1]["page_start"]
    passage = _passage(db, w, anc, node_id)
    if passage is not None:
        pgs = f", p. {pg}" if w["id"] not in _catalog().unpaged and pg else ""
        return f"{_name(w)} on {passage}{pgs}"
    parts = _classic_parts(anc) if s == "classic" else _division_parts(anc)
    pgs = f", {'pdf ' if w['id'] in _catalog().pdf_paged else ''}p. {pg}" if w["id"] not in _catalog().unpaged and pg else ""
    abbr = _catalog().book_abbr.get(w["id"]) or w["short"] or ""
    return f"{_name(w)}, {abbr} {' '.join(parts)}{pgs}".replace("  ", " ").replace(" ,", ",")


def source_line(db: sqlite3.Connection, node_id: str) -> str:
    """One readable bullet for a Sources list: author, book, the path of headings, pages."""
    anc = ancestors(db, node_id)
    if not anc:
        raise NotFound(f"No such node: {node_id}")
    w = _work(db, anc)
    path = " › ".join(r["heading"] for r in anc)
    s = style(w)
    if s == "confessional":
        return f"*{w['title']}* — {path} ({cite(db, node_id)})"
    if s == "sermon":
        return _sermon_source(w, anc)
    n = anc[-1]
    pages = ""
    if w["id"] not in _catalog().unpaged and n["page_start"]:
        a, b = n["page_start"], n["page_end"]
        pdf = "pdf " if w["id"] in _catalog().pdf_paged else ""
        pages = f" ({pdf}pp. {a}–{b})" if b and b != a else f" ({pdf}p. {a})"
    return f"{w['author']}, *{w['title']}* — {path}{pages}"


# --------------------------------------------------------------------- the pieces

def _surname(author: str) -> str:
    return author.split(" and ")[0].split(",")[0].split()[-1] if author else ""


def _name(w: sqlite3.Row) -> str:
    return _catalog().short.get(w["id"]) or _surname(w["author"]) or w["id"]


def _passage(db: sqlite3.Connection, w, anc: list[sqlite3.Row], node_id: str) -> str | None:
    """The Bible passage a commentary section is on, if the node is one."""
    passage = next((r["title"] for r in reversed(anc) if r["level"] == "Passage"), None)
    if passage is None and w["category"] == "commentaries":
        try:          # a section headed by its passage, without CCEL markers ('Daniel 9:24')
            sql = "SELECT span FROM passages WHERE node_id=? AND kind='commentary'"
            row = db.execute(sql, (node_id,)).fetchone()
            passage = row[0] if row and ":" in row[0] else None
        except sqlite3.OperationalError:
            pass
    return passage


def _classic_parts(anc: list[sqlite3.Row]) -> list[str]:
    parts = []
    for r in anc:
        num = r["number"] or ""
        lvl = r["level"]
        if lvl == "Volume":
            parts.append(num.replace("Volume ", ""))
        elif lvl in ("Chapter", "Part", "Section") and num:
            parts.append(num.replace("Chapter ", "ch. ").replace("Section ", "sec. ").replace("Part ", "Pt "))
        elif lvl == "Part":
            parts.append(f'"{r["title"]}"')
        elif lvl == "§":
            parts.append(num)
        elif num:
            parts.append(num.rstrip("."))
        elif lvl in ("Division", "Study aids", "Glossary", "Appendix"):
            parts.append(f'"{r["title"]}"')
    return parts


def _division_parts(anc: list[sqlite3.Row]) -> list[str]:
    """Works added later: every division counts, numbered ones by number, the rest by title
    ('Henry, Commentary "Romans" ch. V'; 'Calvin, Romans ch. 5 "Romans 5:12-14"')."""
    parts = []
    for r in anc:
        num = (r["number"] or "").replace("Chapter ", "ch. ").replace("Section ", "sec. ") \
            .replace("Part ", "Pt ").replace("Book ", "Bk ").replace("Lecture ", "Lect. ")
        if num:
            parts.append(num)
        elif r["title"] and r["level"] not in ("Letter",):
            parts.append(f'"{r["title"]}"')
    return parts


def _cite_confessional(w: sqlite3.Row, anc: list[sqlite3.Row]) -> str:
    n = anc[-1]
    label = (n["number"] or "").replace("Chapter ", "ch. ").replace("Article ", "Art. ")
    if not label:
        label = f'"{n["title"]}"' if w["short"] else n["title"]
    lds = [r for r in anc if r["level"] == "Lord’s Day"]
    if lds and n["level"] != "Lord’s Day":
        label += f" ({lds[0]['number'].replace('Lord’s Day', 'LD')})"
    return f"{w['short']} {label}".strip()


def _cite_sermon(w: sqlite3.Row, anc: list[sqlite3.Row], page: str | None = None) -> str:
    """Volumes 1–6 are NPSP (New Park Street Pulpit), the rest MTP."""
    vol = next((r for r in anc if r["level"] == "Volume"), None)
    serm = next((r for r in anc if r["level"] == "Sermon"), None)
    div = next((r for r in anc if r["level"] == "Division"), None)
    vno = int(vol["number"].split()[-1]) if vol else 0
    out = f"{_surname(w['author'])}, {'NPSP' if vno and vno <= 6 else 'MTP'} {vno}" if vol else w["title"]
    if serm:
        out += f", {serm['number']}" + (f" {div['number']}" if div else "")
    pg = page or anc[-1]["page_start"]
    return out + (f", pdf p. {pg}" if pg else "")


def _sermon_source(w: sqlite3.Row, anc: list[sqlite3.Row]) -> str:
    """'C. H. Spurgeon, *Metropolitan Tabernacle Pulpit* 17, No. 991, “The Fourfold Treasure”
    (1 Corinthians 1:30-31), I: Our Spiritual Existence (pdf pp. 1–3)'."""
    vol = next((r for r in anc if r["level"] == "Volume"), None)
    serm = next((r for r in anc if r["level"] == "Sermon"), None)
    div = next((r for r in anc if r["level"] == "Division"), None)
    vno = int(vol["number"].split()[-1]) if vol else 0
    book = "New Park Street Pulpit" if vno and vno <= 6 else "Metropolitan Tabernacle Pulpit"
    out = f"{w['author']}, *{book}* {vno}" if vol else f"{w['author']}, *{w['title']}*"
    if serm:
        m = re.match(r"^(.*?)\s*(\([^()]*\d[^()]*\))?$", serm["title"])
        assert m                                   # the pattern matches any title
        out += f", {serm['number']}, “{m.group(1).strip('“”')}”" + (f" {m.group(2)}" if m.group(2) else "")
    if div:
        def caps_in(src):
            return next((c.group(0) for c in CAPS_RUN.finditer(src)
                         if len(c.group(0).replace(" ", "")) >= 4), None)
        title = div["title"] or ""
        opening = re.sub(r"^\s*[IVXL]+\.\s*", "", strip_markers(div["text"] or "")[:600])  # skip "VIII."
        if caps_in(title):                       # 'Our third point is, THE REASON FOR…'
            label = tidy_title(caps_in(title).strip(" ,;—"))
        elif title and not title.endswith("…"):  # already a clean heading
            label = title
        else:                                    # clipped title: the phrase from the head's own sentence
            caps = caps_in(opening)
            label = tidy_title(caps.strip(" ,;—")) if caps else title
        out += f", {div['number']}: {label}"
    n = anc[-1]
    if n["page_start"]:
        a, b = n["page_start"], n["page_end"]
        out += f" (pdf pp. {a}–{b})" if b and b != a else f" (pdf p. {a})"
    return out
