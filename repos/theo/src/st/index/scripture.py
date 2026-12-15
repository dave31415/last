"""Reading the Bible back from the index: a chapter for the reader, a Bible's outline, and the
verses a modern version leaves out. References and versions themselves are st.bible."""

from __future__ import annotations

import sqlite3
from st.bible import BOOKS, DISPLAY, Ref, parse, versions
from st.errors import NotFound
from st.index import query as Q

# Bibles translated from the modern critical text, numbered like the KJV: where they lack a KJV
# verse, it's one the earliest manuscripts don't have (Acts 8:37, Matt. 17:21…), not a numbering
# difference, so it can be shown from the KJV with a note. (Not WEB or Geneva: their gaps include
# verses numbered differently.)
OMITS = {"asv", "rv", "bsb"}


def omitted(db: sqlite3.Connection, ref: Ref, version: str) -> list[tuple[int, int, str]]:
    """KJV verses in `ref` that `version` leaves out, as (chapter, verse, KJV text); [] for a
    Bible not in OMITS."""
    if version not in OMITS:
        return []
    have = {(r["chapter"], r["verse"]) for r in Q.verses(db, ref, version)}
    return [(r["chapter"], r["verse"], r["text"]) for r in Q.verses(db, ref, "kjv")
            if (r["chapter"], r["verse"]) not in have]


def outline(db: sqlite3.Connection, version: str = "kjv") -> list[dict]:
    """The books this Bible has, in canonical order, each with the number of verses in each of its
    chapters (the highest verse number, so a verse the Bible leaves out still counts), for the
    reader's book, chapter and verse pickers. ValueError for an unknown version."""
    if version not in {v for v, *_ in versions()}:
        raise ValueError(f"Unknown version: {version}")
    names = [n for n, _ in BOOKS]
    chapters: dict[int, dict[int, int]] = {}
    sql = ("SELECT book_ord, chapter, MAX(verse) FROM verses WHERE version=? "
           "GROUP BY book_ord, chapter")
    for o, c, v in db.execute(sql, (version,)):
        if 1 <= o <= len(names):
            chapters.setdefault(o, {})[c] = v
    return [{"name": DISPLAY[names[o - 1]], "ord": o, "testament": "ot" if o <= 39 else "nt",
             "verses": [chs.get(c, 0) for c in range(1, max(chs) + 1)]}
            for o, chs in sorted(chapters.items())]


def chapter_lengths(db: sqlite3.Connection, book_ord: int, version: str = "kjv") -> dict[int, int]:
    """Each chapter of a book and its last verse number, in this Bible: {1: 31, 2: 25, …}."""
    sql = "SELECT chapter, MAX(verse) FROM verses WHERE version=? AND book_ord=? GROUP BY chapter"
    return {c: v for c, v in db.execute(sql, (version, book_ord))}


def chapter(db: sqlite3.Connection, ref: str, version: str = "kjv") -> dict:
    """The chapter `ref` starts in, with the verses it names highlighted, and the chapters before
    and after it (across book boundaries) for paging. ValueError for an unknown version or a
    reference that can't be read; NotFound if this Bible lacks the chapter."""
    if version not in {v for v, *_ in versions()}:
        raise ValueError(f"Unknown version: {version}")
    refs = parse(ref)
    book, ch = refs[0].book, refs[0].ch1
    rows = Q.verses(db, Ref(book, ch, None, ch, None), version)
    if not rows:
        raise NotFound(f"{DISPLAY[book]} {ch} isn't in this Bible")
    gaps = omitted(db, Ref(book, ch, None, ch, None), version)
    highlight = sorted({r["verse"] for x in refs for r in Q.verses(db, x, version)
                        if x.v1 is not None and r["chapter"] == ch}
                       | {v for x in refs for c, v, _ in omitted(db, x, version) if x.v1 is not None and c == ch})
    names = [n for n, _ in BOOKS]
    sql = ("SELECT book_ord, MAX(chapter) FROM verses WHERE version=? "
           "GROUP BY book_ord")
    last = {o: m for o, m in db.execute(sql, (version,))}
    i = names.index(book)

    def chapter_ref(bi: int, c: int) -> str | None:
        return f"{DISPLAY[names[bi]]} {c}" if 0 <= bi < len(names) and (bi + 1) in last else None
    prev = chapter_ref(i, ch - 1) if ch > 1 else (chapter_ref(i - 1, last.get(i, 0)) if i > 0 else None)
    nxt = chapter_ref(i, ch + 1) if ch < last.get(i + 1, 0) else (chapter_ref(i + 1, 1) if i + 1 < len(names) else None)
    return {"ref": str(refs[0]) if len(refs) == 1 else ref, "book": DISPLAY[book], "chapter": ch,
            "version": version, "verses": [{"n": r["verse"], "text": r["text"]} for r in rows],
            "omitted": [{"n": v, "kjv": text} for _, v, text in gaps],
            "highlight": highlight, "prev": prev, "next": nxt}
