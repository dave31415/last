"""The glossary: theological and biblical terms, each defined in the words of the library's own
authors (data/glossary.yaml).

Every definition is a quotation from a node, and `st index` checks that the words are there (as
`st find` compares text: page markers, curly quotes, case and spacing ignored, and the Markdown
of italics and footnote marks too). A quotation may leave words out with "…"; its parts must then
appear in order. A problem anywhere fails the build with every problem listed, so a mistyped
quotation can't pass unnoticed. The glossary is shown to every reader, so it quotes only works
every reader may see (st.licence).

Each term has an ID ('infralapsarianism'), the name shown, other forms it goes by (`aka`), a
group (theology, bible, church, latin), whether answers underline it (`underline: false` for
everyday words with a theological sense: grace, faith), the definition the hover card shows
(`short`: a work ID) and related terms.

Looked up as a list for the client (`terms`), one entry with every definition (`entry`), and by
name (`resolve`, `search`). Definitions from works a reader doesn't see are left out, and a term
left with none isn't listed.
"""

from __future__ import annotations

import json
import re
import sqlite3
from pathlib import Path

import yaml

from st import catalog, licence
from st.index import query as Q
from st.index import schema
from st.model import PAGE_MARKER
from st.paths import ROOT

GLOSSARY = ROOT / "data" / "glossary.yaml"
GROUPS = {"theology": "Theology", "bible": "Bible", "church": "Church and worship",
          "latin": "Latin and Greek terms"}
WORDS = (8, 100)          # a quotation's length in words: long enough to define, short enough to read
_ID = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")
_MARKUP = re.compile(r"\[\^\w+\]|[*_]")      # footnote marks and the Markdown of italics and bold
_GAP = re.compile(r"…|\.\.\.")


def _plain(text: str) -> str:
    return Q.normalise(_MARKUP.sub("", text))


def names(t: dict) -> list[str]:
    """The names a term goes by: its own and its other forms."""
    return [t["term"], *t.get("aka", [])]


def _problems(t: dict, ids: list[str]) -> list[str]:
    """What is wrong with one term, apart from names shared with other terms."""
    tid = t.get("id", "")
    out = []
    if not _ID.fullmatch(tid):
        out.append("an ID is lower case words joined by hyphens")
    if ids.count(tid) > 1:
        out.append("the ID is used twice")
    if not t.get("term"):
        out.append("no term")
    if t.get("group") not in GROUPS:
        out.append(f"group must be one of {', '.join(GROUPS)}")
    defs = t.get("defs") or []
    if not defs:
        out.append("no definitions")
    for d in defs:
        n = len(str(d.get("quote", "")).split())
        if not d.get("node") or not (WORDS[0] <= n <= WORDS[1]):
            out.append(f"each definition needs a node and a quotation of {WORDS[0]}–{WORDS[1]} words "
                       f"({d.get('node')}: {n})")
    if t.get("short") and t["short"] not in {str(d.get("node", "")).split(".")[0] for d in defs}:
        out.append(f"short names {t['short']!r}, which none of its definitions is from")
    out += [f"related term {r!r} isn't in the glossary" for r in t.get("related") or [] if r not in ids or r == tid]
    return out


def load(path: Path = GLOSSARY) -> list[dict]:
    """The terms of data/glossary.yaml, checked for what can be checked without the books: IDs,
    groups, quotation lengths, `short` and `related`, and that no name belongs to two terms.
    Raises ValueError listing every problem."""
    if not path.exists():
        return []
    terms = (yaml.safe_load(path.read_text(encoding="utf-8")) or {}).get("terms") or []
    ids = [t.get("id", "") for t in terms]
    problems: list[str] = []
    seen: dict[str, str] = {}
    for t in terms:
        tid = t.get("id", "")
        where = f"{path.name}: {tid or t}"
        problems += [f"{where}: {p}" for p in _problems(t, ids)]
        for name in names(t) if t.get("term") else []:
            if seen.get(name.lower(), tid) != tid:
                problems.append(f"{where}: {name!r} is also a name of {seen[name.lower()]!r}")
            seen[name.lower()] = tid
    if problems:
        raise ValueError("The glossary has problems:\n" + "\n".join(f"- {p}" for p in problems))
    return terms


def _locate(text: str, quote: str) -> tuple[bool, str | None]:
    """Whether the quotation is in a node's text (its parts in order, if it has gaps), and the page
    its first words are on."""
    paras, page, offset = [], None, 0
    for para in re.split(r"\n\s*\n", text):
        markers = PAGE_MARKER.findall(para)
        plain = _plain(para)
        if plain:
            paras.append((offset, page))
            offset += len(plain) + 1
        if markers:
            page = markers[-1]
    whole = " ".join(p for p in (_plain(x) for x in re.split(r"\n\s*\n", text)) if p)
    at, first = 0, None
    for part in (_plain(p) for p in _GAP.split(quote)):
        if not part:
            continue
        found = whole.find(part, at)
        if found < 0:
            return False, None
        first = found if first is None else first
        at = found + len(part)
    start = [pg for off, pg in paras if off <= (first or 0)]
    return True, (start[-1] if start else None)


def build(db: sqlite3.Connection, path: Path = GLOSSARY) -> int:
    """(Re)build the glossary tables from data/glossary.yaml, checking every quotation against
    its node. Returns how many terms. Call it after the works are indexed."""
    db.executescript(schema.load("glossary"))
    for table in ("glossary", "glossary_defs"):
        delete = f"DELETE FROM {table}"
        db.execute(delete)
    terms = load(path)
    problems = []
    node_text = "SELECT text, page_start FROM nodes WHERE id=?"
    for t in terms:
        rows = []
        for i, d in enumerate(t["defs"]):
            node, quote = d["node"], " ".join(str(d["quote"]).split())
            wid = node.split(".")[0]
            if not licence.may_serve(wid) or catalog.entries()[wid].alternative_to:
                problems.append(f"{t['id']}: {wid} isn't shown to every reader, so the glossary can't quote it")
                continue
            r = db.execute(node_text, (node,)).fetchone()
            if r is None:
                problems.append(f"{t['id']}: no node {node}")
                continue
            found, page = _locate(r[0] or "", quote)
            if not found:
                problems.append(f"{t['id']}: the quotation isn't in {node}: {quote[:70]}…")
            rows.append((t["id"], node, quote, page or r[1], i))
        short = next((i for i, d in enumerate(t["defs"]) if d["node"].split(".")[0] == t.get("short")), 0)
        insert_glossary = "INSERT INTO glossary VALUES (?,?,?,?,?,?,?)"
        db.execute(insert_glossary, (t["id"], t["term"], json.dumps(t.get("aka") or []), t["group"],
                                     int(t.get("underline", True)), short, json.dumps(t.get("related") or [])))
        insert_glossary_defs = "INSERT INTO glossary_defs VALUES (?,?,?,?,?)"
        db.executemany(insert_glossary_defs, rows)
    if problems:
        raise ValueError(f"{path.name}: " + f"{len(problems)} problem(s):\n" + "\n".join(f"- {p}" for p in problems))
    return len(terms)


def _defs(db: sqlite3.Connection, term_id: str) -> list[dict]:
    """A term's definitions in the works this connection shows (`nodes` hides the others), each
    with its citation."""
    sql = ("SELECT d.node_id, d.quote, d.page, d.ord, n.work_id, w.author, w.title FROM glossary_defs d "
           "JOIN nodes n ON n.id = d.node_id JOIN works w ON w.id = n.work_id "
           "WHERE d.term_id=? ORDER BY d.ord")
    return [{"node": r["node_id"], "quote": r["quote"], "cite": Q.cite(db, r["node_id"], r["page"]),
             "author": r["author"], "work": r["title"], "ord": r["ord"]}
            for r in db.execute(sql, (term_id,))]


def _row(r: sqlite3.Row) -> dict:
    return {"id": r["id"], "term": r["term"], "aka": json.loads(r["aka"]), "group": r["grp"],
            "underline": bool(r["underline"]), "related": json.loads(r["related"])}


def terms(db: sqlite3.Connection) -> list[dict]:
    """Every term the reader can see a definition of, A–Z, each with its short definition."""
    db.row_factory = sqlite3.Row
    sql = "SELECT * FROM glossary ORDER BY lower(term)"
    out = []
    for r in db.execute(sql).fetchall():
        defs = _defs(db, r["id"])
        if not defs:
            continue
        short = next((d for d in defs if d["ord"] == r["short"]), defs[0])
        out.append({**_row(r), "short": {k: short[k] for k in ("node", "quote", "cite", "author")}})
    return out


def entry(db: sqlite3.Connection, term_id: str) -> dict | None:
    """One term with every definition the reader can see, and its related terms by name."""
    db.row_factory = sqlite3.Row
    sql = "SELECT * FROM glossary WHERE id=?"
    r = db.execute(sql, (term_id,)).fetchone()
    defs = _defs(db, term_id) if r else []
    if not defs:
        return None
    t = _row(r)
    sql = "SELECT id, term FROM glossary WHERE id=?"
    related = [db.execute(sql, (x,)).fetchone() for x in t["related"]]
    t["related"] = [{"id": x["id"], "term": x["term"]} for x in related if x and _defs(db, x["id"])]
    return {**t, "group_name": GROUPS[t["group"]], "defs": defs}


def search(db: sqlite3.Connection, name: str, limit: int = 12) -> list[dict]:
    """Terms whose name or other forms contain `name`, those starting with it first."""
    db.row_factory = sqlite3.Row
    like = f"%{name.strip().lower()}%"
    sql = ("SELECT * FROM glossary WHERE lower(term) LIKE ? OR lower(aka) LIKE ? "
           "ORDER BY lower(term) NOT LIKE ?, lower(term) LIMIT ?")
    return [_row(r) for r in db.execute(sql, (like, like, f"{name.strip().lower()}%", limit))]


def resolve(db: sqlite3.Connection, want: str) -> dict | None:
    """A term by its ID, its name or one of its other forms (any case): its entry."""
    key = want.strip().lower()
    found = entry(db, key.replace(" ", "-"))
    if found:
        return found
    for t in search(db, key, 50):
        if key in (n.lower() for n in names(t)):
            return entry(db, t["id"])
    return None
