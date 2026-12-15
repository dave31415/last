"""The verses that name a person or a place, for their pages (st.index.people.page,
st.index.places.page): grouped by book with runs joined ('Acts 13:1, 13:2, 13:3, 14:1' ->
'13:1–3; 14:1'; a run may cross a chapter, '13:52–14:2'), the span they cover ('Acts 4 –
Colossians 4'), and the first few verses' text in a chosen Bible.

A verse is (book number, chapter, verse), as the person_verses and place_verses tables keep it."""

from __future__ import annotations

import sqlite3

from st.bible import BOOKS, DISPLAY, Ref
from st.index import query as Q
from st.index.scripture import chapter_lengths

Verse = tuple[int, int, int]
SHOWN = 30          # verses shown in full on a page; the rest are listed as references


def book_name(book_ord: int) -> str:
    """The book's name as a heading: 'Psalms', not 'Psalm'."""
    name = BOOKS[book_ord - 1][0]
    return "Psalms" if name == "Psalms" else DISPLAY[name]


def runs(verses: list[Verse], lengths: dict[tuple[int, int], int] | None = None) -> list[tuple[Verse, Verse]]:
    """Runs of verses in a row, as (first, last). The last verse of a chapter (lengths: (book,
    chapter) -> its last verse) runs on into the first of the next."""
    out: list[list[Verse]] = []
    for v in sorted(set(verses)):
        if out:
            b, c, n = out[-1][1]
            follows = v == (b, c, n + 1) or (v == (b, c + 1, 1) and (lengths or {}).get((b, c)) == n)
            if follows:
                out[-1][1] = v
                continue
        out.append([v, v])
    return [(a, z) for a, z in out]


def run_text(first: Verse, last: Verse) -> str:
    """'13:1', '13:1–3' or '13:52–14:2' (without the book)."""
    if first == last:
        return f"{first[1]}:{first[2]}"
    if first[1] == last[1]:
        return f"{first[1]}:{first[2]}–{last[2]}"
    return f"{first[1]}:{first[2]}–{last[1]}:{last[2]}"


def by_book(verses: list[Verse], lengths: dict[tuple[int, int], int] | None = None) -> list[dict]:
    """[{book, refs: ['4:36', '9:27', '13:1–2'], count}] in canonical order."""
    books: dict[int, dict] = {}
    for first, last in runs(verses, lengths):
        g = books.setdefault(first[0], {"book": book_name(first[0]), "refs": [], "count": 0})
        g["refs"].append(run_text(first, last))
    for v in set(verses):
        books[v[0]]["count"] += 1
    return [books[b] for b in sorted(books)]


def span(verses: list[Verse]) -> str:
    """The chapters the verses run from and to: 'Acts 4 – Colossians 4', 'Acts 4–13' or 'Acts 16'."""
    if not verses:
        return ""
    a, z = min(verses), max(verses)
    if a[0] == z[0]:
        return f"{book_name(a[0])} {a[1]}" + (f"–{z[1]}" if z[1] != a[1] else "")
    return f"{book_name(a[0])} {a[1]} – {book_name(z[0])} {z[1]}"


def ref(v: Verse) -> str:
    return f"{book_name(v[0])} {v[1]}:{v[2]}".replace("Psalms ", "Psalm ")


def texts(db: sqlite3.Connection, verses: list[Verse], version: str) -> list[dict]:
    """The verses' text in this Bible: [{ref, book, text}] ('' where this Bible lacks one)."""
    out = []
    for b, c, n in verses:
        rows = Q.verses(db, Ref(BOOKS[b - 1][0], c, n, c, n), version)
        out.append({"ref": ref((b, c, n)), "book": book_name(b), "text": rows[0]["text"] if rows else ""})
    return out


def listing(db: sqlite3.Connection, verses: list[Verse], version: str, listed: bool = True) -> dict:
    """A page's Verses: how many and their span, every verse grouped by book, and the first
    SHOWN in full. Not `listed` (God, Jesus, the Holy Spirit: most of the Bible), only the count
    and span."""
    verses = sorted(set(verses))
    out = {"count": len(verses), "span": span(verses), "listed": listed, "groups": [], "shown": []}
    if listed:
        lengths: dict[tuple[int, int], int] = {}
        for b in sorted({v[0] for v in verses}):
            lengths.update({(b, c): n for c, n in chapter_lengths(db, b).items()})
        out["groups"] = by_book(verses, lengths)
        out["shown"] = texts(db, verses[:SHOWN], version)
    return out
