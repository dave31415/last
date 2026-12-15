"""Small text helpers shared by the importers and the read side."""

from __future__ import annotations

import re

# a run of capitals, as old books set a heading inside a sentence: 'Our third point is, THE REASON FOR…'
CAPS_RUN = re.compile(r"[A-Z][A-Z’'\-]+(?:[\s,;—]+[A-Z][A-Z’'\-]*)*[?!]?(?![a-z])")
SMALL = {"of", "the", "and", "in", "to", "a", "an", "or", "for", "on", "with", "by", "as", "at",
         "from", "into", "unto", "upon", "nor", "but"}


def tidy_title(s: str) -> str:
    """'“BREAD ENOUGH AND TO SPARE”' -> '“Bread Enough and to Spare”'. Mixed case is left alone."""
    s = " ".join(s.split()).strip().rstrip(".")
    if not s.isupper():
        return s
    first = True

    def word(m: re.Match) -> str:
        nonlocal first
        w = m.group(0).lower()
        out = w if (not first and w in SMALL) else w[:1].upper() + w[1:]
        first = False
        return out
    return re.sub(r"[A-Za-z][A-Za-z’']*", word, s.lower())
