"""Core data model: each book is a tree of Nodes that follows its own hierarchy."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import Iterator


@dataclass
class Node:
    id: str                         # e.g. 'hodge.vol3.part3.ch17.s2'
    level: str                      # the book's own name for this level: 'Chapter', '§', ...
    title: str
    number: str = ""                # as printed: 'XVII', '§ 2', 'A.'
    text: str = ""                  # this node's own text only (before its first child)
    children: list[Node] = field(default_factory=list)
    page_start: str | None = None   # citation page (printed where known, else 'pdf N')
    page_end: str | None = None
    kind: str = "body"              # body | front_matter

    def walk(self) -> Iterator[Node]:
        yield self
        for c in self.children:
            yield from c.walk()

    @property
    def own_words(self) -> int:
        return len(strip_markers(self.text).split())

    @property
    def total_words(self) -> int:
        return sum(n.own_words for n in self.walk())

    @property
    def heading(self) -> str:
        """Heading as displayed: number + title, without duplicating the number."""
        if self.number and self.title:
            return f"{self.number}. {self.title}"
        return self.number or self.title


@dataclass
class Work:
    id: str
    author: str
    title: str
    year: int
    tradition: str
    levels: list[str]
    file_level: str
    root: Node
    page_note: str = ""             # how page numbers in citations should be read
    category: str = "theology/systematic"   # folder under texts/ and data/books/ ('standards/confessions')
    short: str = ""                 # citation abbreviation: 'WCF', 'WSC', 'Institutes'
    tags: list[str] = field(default_factory=list)   # cross-cutting: tradition, era ('reformed', 'puritan')


PAGE_MARKER = re.compile(r"<!-- p\.(\S+?) -->")


def strip_markers(text: str) -> str:
    return PAGE_MARKER.sub("", text)


ROMAN = {"I": 1, "V": 5, "X": 10, "L": 50, "C": 100, "D": 500, "M": 1000}


def roman_to_int(s: str) -> int | None:
    s = s.upper().strip(". ")
    if not s or any(ch not in ROMAN for ch in s):
        return None
    total, prev = 0, 0
    for ch in reversed(s):
        v = ROMAN[ch]
        total = total - v if v < prev else total + v
        prev = max(prev, v)
    return total


def slugify(s: str, maxlen: int = 50) -> str:
    s = s.lower()
    s = re.sub(r"[’'`]", "", s)
    s = re.sub(r"[^a-z0-9]+", "-", s).strip("-")
    return s[:maxlen].rstrip("-") or "untitled"
