"""Shared helpers for confessions and catechisms: proof-text references and footnotes."""

from __future__ import annotations

import re

from st.bible import DISPLAY, book_name

# OSIS-style book names used by the compendium YAML ("1Cor", "Ps", "Song")
_OSIS = {"Ps": "Psalms", "Song": "Song of Solomon", "Phlm": "Philemon", "Jas": "James",
         "Judg": "Judges", "Eccl": "Ecclesiastes", "Ezek": "Ezekiel", "Phil": "Philippians"}
ABBR = {"Genesis": "Gen.", "Exodus": "Exod.", "Leviticus": "Lev.", "Numbers": "Num.", "Deuteronomy": "Deut.",
        "Joshua": "Josh.", "Judges": "Judg.", "Ruth": "Ruth", "I Samuel": "1 Sam.", "II Samuel": "2 Sam.",
        "I Kings": "1 Kings", "II Kings": "2 Kings", "I Chronicles": "1 Chron.", "II Chronicles": "2 Chron.",
        "Ezra": "Ezra", "Nehemiah": "Neh.", "Esther": "Esth.", "Job": "Job", "Psalms": "Ps.", "Proverbs": "Prov.",
        "Ecclesiastes": "Eccl.", "Song of Solomon": "Song", "Isaiah": "Isa.", "Jeremiah": "Jer.",
        "Lamentations": "Lam.", "Ezekiel": "Ezek.", "Daniel": "Dan.", "Hosea": "Hos.", "Joel": "Joel",
        "Amos": "Amos", "Obadiah": "Obad.", "Jonah": "Jonah", "Micah": "Mic.", "Nahum": "Nah.",
        "Habakkuk": "Hab.", "Zephaniah": "Zeph.", "Haggai": "Hag.", "Zechariah": "Zech.", "Malachi": "Mal.",
        "Matthew": "Matt.", "Mark": "Mark", "Luke": "Luke", "John": "John", "Acts": "Acts", "Romans": "Rom.",
        "I Corinthians": "1 Cor.", "II Corinthians": "2 Cor.", "Galatians": "Gal.", "Ephesians": "Eph.",
        "Philippians": "Phil.", "Colossians": "Col.", "I Thessalonians": "1 Thess.",
        "II Thessalonians": "2 Thess.", "I Timothy": "1 Tim.", "II Timothy": "2 Tim.", "Titus": "Titus",
        "Philemon": "Philem.", "Hebrews": "Heb.", "James": "James", "I Peter": "1 Pet.", "II Peter": "2 Pet.",
        "I John": "1 John", "II John": "2 John", "III John": "3 John", "Jude": "Jude",
        "Revelation of John": "Rev."}
assert set(ABBR) == set(DISPLAY)


def _osis_one(r: str) -> tuple[str, int, int | None, int | None, int | None]:
    """'Rom.14.7' / 'Ps.19.1-Ps.19.3' / 'Deut.6' → (book, ch, v, ch2, v2)."""
    a, _, b = r.partition("-")
    pa = a.split(".")
    book = _OSIS.get(pa[0]) or book_name(pa[0])
    if book is None:
        raise ValueError(f"unknown book in {r!r}")
    ch = int(pa[1])
    v = int(pa[2]) if len(pa) > 2 else None
    ch2 = v2 = None
    if b:
        pb = b.split(".")
        ch2 = int(pb[1]) if len(pb) > 1 else None
        v2 = int(pb[2]) if len(pb) > 2 else None
    return book, ch, v, ch2, v2


def format_refs(osis: list[str]) -> str:
    """['Rom.14.7','Rom.14.8','1Cor.6.19'] → 'Rom. 14:7–8; 1 Cor. 6:19'."""
    # items: (book, ch, v1, v2) for in-chapter verses; cross-chapter/whole-chapter refs kept as text
    items: list[tuple[str, int, object]] = []
    for r in osis:
        try:
            book, ch, v, ch2, v2 = _osis_one(str(r).strip().strip("."))
        except (ValueError, IndexError):
            items.append(("?", 0, str(r)))         # keep anything unreadable as written
            continue
        if v is None:
            items.append((book, ch, str(ch) + (f"–{ch2}" if ch2 and ch2 != ch else "")))
        elif ch2 and ch2 != ch:
            items.append((book, ch, f"{ch}:{v}–{ch2}:{v2}"))
        else:
            lo, hi = v, v2 or v
            prev = items[-1] if items else None
            if prev and prev[0] == book and prev[1] == ch and isinstance(prev[2], list) and lo <= prev[2][-1][1] + 1:
                prev[2][-1][1] = max(prev[2][-1][1], hi)          # consecutive: extend the range
            elif prev and prev[0] == book and prev[1] == ch and isinstance(prev[2], list):
                prev[2].append([lo, hi])
            else:
                items.append((book, ch, [[lo, hi]]))
    out: list[str] = []
    last_book = None
    for book, ch, val in items:
        if isinstance(val, list):
            s = f"{ch}:" + ", ".join(f"{a}" if a == b else f"{a}–{b}" for a, b in val)
        else:
            s = str(val)
        if book == last_book:
            out[-1] += f"; {s}"
        else:
            out.append(f"{ABBR[book]} {s}" if book in ABBR else s)
        last_book = book
    return "; ".join(out)


def with_footnotes(text: str, proofs: dict[str, str], prefix: str) -> str:
    """Turn '[a]' markers into Markdown footnotes '[^<prefix>a]' and append the definitions.
    proofs: marker → formatted references."""
    text = " ".join(text.split()) if "\n\n" not in text else text.strip()
    used = []

    def rep(m: re.Match) -> str:
        k = m.group(1)
        if k in proofs:
            used.append(k)
            return f"[^{prefix}{k}]"
        return ""
    text = re.sub(r"\[(\w+)\]", rep, text)
    if not used:
        return text
    defs = [f"[^{prefix}{k}]: {proofs[k]}" for k in dict.fromkeys(used)]
    return text + "\n\n" + "\n".join(defs)
