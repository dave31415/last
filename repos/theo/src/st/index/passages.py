"""The passage index: which Bible passage each commentary section or sermon is *on*.

A commentary section headed "Romans 8:28-30" (Calvin), a chapter "Romans › Chapter VIII"
(Henry), and a sermon titled "… (Matthew 22:30)" (Spurgeon) each get a row with the verses
they cover. That makes "commentary on Rom 8:28" an exact lookup (st commentary, the Bible
reader), not a text search that also finds every passing mention of the verse.

Headings are read in context: a "Chapter VIII" takes its book from an ancestor heading
("Romans", "First Peter") or from the work's title ("Commentary on Romans").
"""

from __future__ import annotations

from st.index import schema

import re
import sqlite3

from pathlib import Path

import yaml

from st import bible
from st.paths import ROOT


KINDS = {"commentaries": "commentary", "sermons": "sermon"}
HEAD_REF = re.compile(r"\(([^()]*\d[^()]*)\)\s*$")          # 'Faith and Regeneration (1 John 5:1)'
# 'Chapter VIII', with the chapter's own heading after it ('Chapter III. The Nature and Design…'),
# or Wesley's 'Commentary on Chapter XVI' / 'Introduction to Chapter 7'
CHAPTER = re.compile(r"^(?:(?:commentary|notes)\s+on\s+|introduction\s+to\s+)?(?:chapter|chap\.?|psalm)\s+"
                     r"([ivxlc]+|\d+)\b(?:\.?$|\.\s+\S)", re.I)
BARE = re.compile(r"^([ivxlc]+|\d+)\.?$", re.I)        # 'III' alone: a chapter, under a book's heading
ROMAN = {"i": 1, "v": 5, "x": 10, "l": 50, "c": 100}


def _roman(s: str) -> int | None:
    if s.isdigit():
        return int(s)
    total, prev = 0, 0
    for ch in reversed(s.lower()):
        v = ROMAN.get(ch)
        if v is None:
            return None
        total += -v if v < prev else v
        prev = max(prev, v)
    return total or None


def _book(text: str) -> str | None:
    """The Bible book a heading or title names on its own: 'Romans', 'First Peter',
    'Commentary on Romans', 'Epistle to the Ephesians', 'Romans 8' (but not 'Chapter 8')."""
    t = re.sub(r"^.*?\bon\s+(?:the\s+)?", "", text.strip(), flags=re.I)
    # Wesley's headings: 'The First Book of Moses Called Genesis', 'The Gospel According to St.
    # Matthew', "St. Paul's First Epistle to the Corinthians", 'The General Epistle of St. Jude'
    if m := re.search(r"\bbook\s+of\s+moses\s+called\s+(\w+)", t, re.I):
        t = m.group(1)
    t = re.sub(r"^(?:the\s+)?gospel\s+according\s+to\s+(?:st\.?|saint)\s+", "", t, flags=re.I)
    t = re.sub(r"^st\.?\s+paul'?s\s+", "", t, flags=re.I)
    t = re.sub(r"^(?:the\s+)?(?:(first|second|third)\s+)?(?:general\s+)?(?:book|epistle|gospel)(?:\s+general)?"
               r"\s+(?:of|to)\s+(?:the\s+)?(?:st\.?\s+)?", lambda m: (m.group(1) or "") + " ", t, flags=re.I).strip()
    t = re.sub(r"^(revelation|lamentations|acts)\s+of\s+.*$", r"\1", t, flags=re.I)
    t = re.sub(r"\s+\d.*$", "", t).strip(" .:")
    if not t or len(t) > 30:
        return None
    try:
        return bible.book_name(t)
    except Exception:
        return None


def _parse_parts(text: str) -> list:
    """The passages of a reference that may name several books: 'Matthew 5:1–12; Luke 6:20–26'
    (Calvin's Harmony), or one book again to start afresh ('Isaiah 21:1–10; Isaiah 38–39', where
    a bare '38' would be a verse of chapter 21). [] if any part isn't a reference."""
    out = []
    for part in re.split(r";\s*(?=(?:[1-3]\s*)?[A-Z][a-z])", text):
        try:
            out += bible.parse(part)
        except ValueError:
            return []
    return out


def _refs(heading: str, title: str | None, book: str | None, sermon: bool, headed: bool = False):
    """The passages a node is on, from its own heading or title. headed: `book` comes from an
    ancestor's heading, not the work's title, so a bare numeral ('III') under it is a chapter."""
    if sermon:
        m = HEAD_REF.search(title or "")
        if not m:
            return []
        try:
            return bible.parse(m.group(1))
        except ValueError:
            return []
    h = (heading or "").strip()
    # a passage in brackets at the end, which comes before any 'Chapter N' in the heading: George
    # Adam Smith's 'Chapter II. The Three Jerusalems (Isaiah 2–4)' is on Isaiah 2–4, not Isaiah 2
    if (m := HEAD_REF.search(h)) and _book(m.group(1)):
        out = _parse_parts(m.group(1))
        if out:
            return out
    if re.search(r"\d", h) and _book(h):              # 'Romans 8:28-30', 'Psalm 23'
        out = _parse_parts(h)
        if out:
            return out
    m = CHAPTER.match(h) or (BARE.match(h) if headed else None)
    if m and book:                                     # 'Chapter VIII' under 'Romans'
        n = _roman(m.group(1))
        if n:
            return [bible.Ref(book, n, None, n, None)]
    return []


def build(db: sqlite3.Connection) -> int:
    """(Re)build the passages table from the nodes and works tables. Returns the row count."""
    order = {name: i + 1 for i, (name, _) in enumerate(bible.BOOKS)}
    db.executescript(schema.load("passages"))
    delete_passages = "DELETE FROM passages"
    db.execute(delete_passages)
    rows = []
    select_works = "SELECT id, title, category FROM works"
    for w in db.execute(select_works).fetchall():
        kind = KINDS.get((w[2] or "").split("/")[0])
        if not kind:
            continue
        work_book = _book(w[1] or "")
        books: dict[str, str | None] = {}            # node id -> book in force there
        headed: dict[str, str | None] = {}           # the same, from headings only (not the title)
        translation: set[str] = set()                # nodes inside the author's own translation
        select_nodes = "SELECT id, parent_id, heading, title FROM nodes WHERE work_id=? ORDER BY seq"
        for nid, parent, heading, title in db.execute(select_nodes, (w[0],)):
            own = _book(heading or "") if not re.search(r"\d", heading or "") else None
            book = own or books.get(parent) or work_book
            books[nid] = book
            headed[nid] = own or headed.get(parent)
            # the author's own translation of the text ("Translation of Romans", "A Translation of
            # Calvin's Version of…", "Scripture Translations"), indexed apart from the commentary
            if parent in translation or re.search(r"\btranslations?\b", heading or "", re.I):
                translation.add(nid)
            node_kind = "translation" if nid in translation else kind
            for r in _refs(heading, title, book, kind == "sermon", headed=bool(headed[nid])):
                if r.book not in order:
                    continue
                start = r.ch1 * 1000 + (r.v1 or 0)
                stop = r.ch2 * 1000 + (r.v2 if r.v2 is not None else 999)
                rows.append((nid, w[0], node_kind, order[r.book], start, stop, str(r)))
    insert_passages = "INSERT INTO passages VALUES (?,?,?,?,?,?,?)"
    db.executemany(insert_passages, rows)
    db.commit()
    return len(rows)


def on(db: sqlite3.Connection, refs, kinds: tuple[str, ...] = ("commentary", "sermon")) -> list[sqlite3.Row]:
    """Nodes on a passage overlapping any of `refs`.

    Within each work: sections that fit inside the requested passage are listed at their
    largest (for "Romans 8", Calvin's section on 8:28-30 rather than each of its verses); a
    section larger than the request is listed only if nothing more specific matches (for
    "Rom 8:28", Calvin on 8:28 rather than his whole chapter)."""
    order = {name: i + 1 for i, (name, _) in enumerate(bible.BOOKS)}
    found: dict[str, tuple[sqlite3.Row, bool]] = {}           # node -> (row, fits inside the request)
    for r in refs:
        lo = r.ch1 * 1000 + (r.v1 or 0)
        hi = r.ch2 * 1000 + (r.v2 if r.v2 is not None else 999)
        q = ("SELECT p.*, (p.stop - p.start) AS width, w.author, w.title AS work_title, w.year, w.tradition "
             "FROM passages p JOIN works w ON w.id = p.work_id "
             f"WHERE p.book_ord=? AND p.start<=? AND p.stop>=? AND p.kind IN ({','.join('?' * len(kinds))})")
        for row in db.execute(q, (order[r.book], hi, lo, *kinds)):
            inside = row["start"] >= lo and row["stop"] <= hi
            prev = found.get(row["node_id"])
            found[row["node_id"]] = (row, inside or (prev[1] if prev else False))
    ids = set(found)

    def ancestors(nid: str):
        parts = nid.split(".")
        return {".".join(parts[:i]) for i in range(1, len(parts))} & ids

    keep = []
    for nid, (row, inside) in found.items():
        if inside:
            # drop it if an ancestor also fits inside the request (the ancestor is listed)
            if any(found[a][1] for a in ancestors(nid)):
                continue
        elif any(o != nid and o.startswith(nid + ".") for o in ids):
            continue                                            # something more specific matched
        keep.append(row)
    keep.sort(key=lambda x: (x["kind"] != "commentary", x["year"] or 0, x["work_id"], x["start"], x["width"]))
    return keep


# ---- a book's introductions: what the commentators and dictionaries say about a book as a whole

# The hand-kept list for where the rule below fails (a commentary the passage index doesn't know).
BOOK_INTROS = ROOT / "data" / "book_intros.yaml"
INTRO_HEADING = re.compile(r"\b(argument|introduct(?:ion|ory)|preface|prefatory)\b", re.I)
# Front matter about the edition, not the book: the translator's, an editor's, title pages.
NOT_INTRO = re.compile(r"translator|editor|dedicat|facsimile|title page|table of|contents|index|epigram|chapter", re.I)


# An introduction is this long; a longer part before chapter 1 is commentary (Calvin's "Preface
# to the Law" in his Harmony) and a shorter one a heading ("Lecture eighty first").
MIN_WORDS, MAX_WORDS = 30, 10_000
MANY_BOOKS = 4                          # Calvin's Harmony of the Law covers four


def _anothers(heading: str) -> bool:
    """A preface by someone other than the author ("Gallars' Preface to the Reader"), not his own
    ("Calvin's Preface", "The Author's Preface")."""
    m = re.match(r"^(?:the\s+)?(.+?)'s?\s", heading, re.I)
    return m is not None and not re.search(r"\b(calvin|author)\b", m.group(1), re.I)


def _hand_listed(book: str, path: Path = BOOK_INTROS) -> list[str]:
    if not path.exists():
        return []
    data = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
    return list((data.get(book) or {}).get("add") or [])


def _book_head(db: sqlite3.Connection, work_id: str, nid: str, book: str) -> str | None:
    """The book's own heading above the node `nid` in a commentary, the highest if several name it
    ("Commentary on Micah" › "Commentary on Micah" › "Micah 1:1"); None if none does."""
    sql = "SELECT id, parent_id, heading FROM nodes WHERE id=?"
    head = None
    row = db.execute(sql, (nid,)).fetchone()
    parent = row["parent_id"] if row else None
    while parent and parent != work_id:
        row = db.execute(sql, (parent,)).fetchone()
        if row is None:
            break
        h = row["heading"] or ""
        if not re.search(r"\d", h) and _book(h) == book:
            head = row["id"]
        parent = row["parent_id"]
    return head


def book_intros(db: sqlite3.Connection, book: str, listed: Path = BOOK_INTROS) -> list[str]:
    """The commentaries' introductions to a Bible book (st.bible.BOOKS name), in library order:
    in each commentary on the book, what comes before its first chapter. In a work on many books
    (Henry, JFB, Wesley, Barnes), everything between the book's own heading and its chapter 1; in
    a work on this book alone (Calvin, Smith), the top-level parts before it headed Argument,
    Introduction or Preface, but not a translator's or an editor's preface, or one by another
    hand. Plus the nodes data/book_intros.yaml lists for the book, where this rule fails. A
    connection that hides works leaves theirs out."""
    order = {name: i + 1 for i, (name, _) in enumerate(bible.BOOKS)}
    sql = ("SELECT p.work_id, n.id, n.seq FROM passages p JOIN nodes n ON n.id = p.node_id "
           "WHERE p.book_ord=? AND p.kind='commentary' ORDER BY p.work_id, n.seq")
    first: dict[str, tuple[str, int]] = {}
    for work_id, nid, seq in db.execute(sql, (order[book],)):
        first.setdefault(work_id, (nid, seq))
    out: list[str] = []
    books_sql = "SELECT count(DISTINCT book_ord) FROM passages WHERE work_id=? AND kind='commentary'"
    before_sql = "SELECT id, parent_id, heading, total_words FROM nodes WHERE work_id=? AND seq<? ORDER BY seq"
    for work_id, (nid, seq) in first.items():
        head = _book_head(db, work_id, nid, book)
        if head is None and db.execute(books_sql, (work_id,)).fetchone()[0] > MANY_BOOKS:
            continue                    # a work on many books, whose headings don't name this one
        for row in db.execute(before_sql, (work_id, seq)):
            h = row["heading"] or ""
            if not MIN_WORDS <= row["total_words"] <= MAX_WORDS or NOT_INTRO.search(h):
                continue
            if head is not None:
                if row["parent_id"] == head:
                    out.append(row["id"])
            elif row["parent_id"] == work_id and INTRO_HEADING.search(h) and not _anothers(h):
                out.append(row["id"])
    have_sql = "SELECT id FROM nodes WHERE id=?"
    out += [n for n in _hand_listed(book, listed) if n not in out and db.execute(have_sql, (n,)).fetchone()]
    return out


# The Bible dictionaries whose entries on a book introduce it.
DICTIONARIES = ("smith_dict", "easton")
BOOK_WORDS = re.compile(r"\b(books?|epistles?|gospel|prophecy|song|songs|lamentations)\b", re.I)
ORDINALS = {"first": 1, "second": 2, "third": 3}
# Headings that don't start with the book's last word, and others that name a book without
# saying "book" or "epistle"
DICTIONARY_NAMES = {"Song of Solomon": ("solomon", "solomons"), "Revelation of John": ("revelation",)}
DICTIONARY_ALSO = {"Acts": ("of the apostles",), "Revelation of John": ("of st. john",),
                   "Lamentations": ("of jeremiah",)}


def dictionary_entries(db: sqlite3.Connection, book: str) -> list[str]:
    """The Bible dictionaries' entries on a book of the Bible (Smith's, then Easton's): "Romans,
    Epistle to the", "Kings, First and Second Books of" (for both books of Kings), "John, Gospel of"
    (not "John, First Epistle of"), "Revelation of St. John"; else the one headed with the book's
    name alone ("Genesis", "Psalms")."""
    display = bible.DISPLAY[book]                                  # "1 Corinthians", "Psalm"
    m = re.match(r"^([123]) (.+)$", display)
    number, name = (int(m.group(1)), m.group(2)) if m else (None, book)
    keys = DICTIONARY_NAMES.get(book) or (name.split()[-1].lower(),)
    also = DICTIONARY_ALSO.get(book, ())
    out = []
    sql = "SELECT id, heading FROM nodes WHERE work_id=? AND depth=2 ORDER BY seq"
    for work_id in DICTIONARIES:
        booky, plain = [], []
        for nid, heading in db.execute(sql, (work_id,)):
            h = (heading or "").strip()
            first, _, rest = h.partition(",") if "," in h else h.partition(" ")
            if first.lower() not in keys:
                continue
            rest = rest.strip()
            if h.lower() in (name.lower(), book.lower()):
                plain.append(nid)
                continue
            if re.search(r"apocryph", rest, re.I) or not (BOOK_WORDS.search(rest) or rest.lower() in also):
                continue
            said = {n for w, n in ORDINALS.items() if re.search(rf"\b{w}\b", rest, re.I)}
            if said and number not in said:
                continue
            if not said and number is not None and not re.search(r"\b(books|epistles)\b", rest, re.I):
                continue                    # "John, Gospel of" isn't 1 John
            booky.append(nid)
        out += booky or plain[:1]
    return out


# A commentator's heading for a section of the book, on a line of its own at the section's start:
# JFB's "Ro 3:21-26. God's Justifying Righteousness through Faith in Jesus Christ…"
SECTION_HEAD = re.compile(r"^(?:[1-3] ?)?([A-Z][a-z]+)\.? (\d+:\d+(?:[-–]\d+(?::\d+)?)?)\.\s+(.{3,400}?)\s*$", re.M)


def _abbreviates(abbr: str, book: str) -> bool:
    """Whether `abbr` could be the book's abbreviation: its letters in order, from the first
    ("Mt", "Mr", "Php" for Philippians, "Re" for Revelation)."""
    name = iter(re.sub(r"^(I+|[1-3]) ", "", book).lower())
    a = abbr.lower()
    return a[:1] == re.sub(r"^(I+|[1-3]) ", "", book).lower()[:1] and all(c in name for c in a)


def book_node(db: sqlite3.Connection, book: str, work_id: str) -> str | None:
    """The node of a commentary on many books that holds this one ("Romans" in JFB), or None."""
    order = {name: i + 1 for i, (name, _) in enumerate(bible.BOOKS)}
    sql = ("SELECT p.node_id FROM passages p JOIN nodes n ON n.id = p.node_id "
           "WHERE p.work_id=? AND p.book_ord=? AND p.kind='commentary' ORDER BY n.seq LIMIT 1")
    row = db.execute(sql, (work_id, order[book])).fetchone()
    return _book_head(db, work_id, row[0], book) if row else None


def sections(db: sqlite3.Connection, book: str, work_id: str = "jfb") -> list[tuple[str, str]]:
    """A commentator's own division of a book into sections, in order: (passage, its heading),
    from the headings he puts at the start of each section (JFB has them for most books: "Ro
    1:1-17. Introduction."). [] if the work isn't on the book or is hidden."""
    head = book_node(db, book, work_id)
    if head is None:
        return []
    out: list[tuple[str, str]] = []
    text_sql = "SELECT text FROM nodes WHERE id > ? AND id < ? ORDER BY seq"
    for (text,) in db.execute(text_sql, (head + ".", head + "/")):
        for m in SECTION_HEAD.finditer(text or ""):
            # the book's abbreviation ("Ro", "Da", "Re"), which st.bible may not know
            if not _abbreviates(m.group(1), book):
                continue
            try:
                refs = bible.parse(f"{bible.DISPLAY[book]} {m.group(2)}")
            except ValueError:
                continue
            title = m.group(3).strip()
            if len(title) > 100:
                title = title[:100].rsplit(" ", 1)[0] + "…"
            if len(refs) == 1 and str(refs[0]) not in {s for s, _ in out}:
                out.append((str(refs[0]), title))
    return out
