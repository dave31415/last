"""The pictures on a public page: the maps, family trees and timelines its answers draw, and what
each lets a visitor see.

A public page draws each picture in a frame (/pub/<key>/picture/<n>) with the app's own
components (web/src/pictures.tsx). Their requests go to /api/public/<key>/…, which answers only
what the page's pictures show (allowed()): the places a map names (or its passage names), the
family of the person a tree is about and of each of their relatives, the events a timeline names
(or its passage covers) and the places of those events. Nothing else in the library can be looked up from a public page.
"""

from __future__ import annotations

import re
import sqlite3
from dataclasses import dataclass, field

from st.bible import parse
from st.index import events, people, places

KINDS = ("map", "family", "timeline")
BLOCK = re.compile(r"^```(map|family|timeline)[ \t]*\n(.*?)^```[ \t]*$", re.S | re.M)
_KEY = re.compile(r"^\s*([A-Za-z]+)(?:\s*\([^)]*\))?\s*:\s*(.*)$")


def blocks(answers: list[str]) -> list[tuple[str, str]]:
    """Every picture block in these answers, in order: (kind, its text)."""
    return [(m.group(1), m.group(2)) for a in answers for m in BLOCK.finditer(a)]


def _keys(text: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in text.splitlines():
        m = _KEY.match(line)
        if m:
            out[m.group(1).lower()] = m.group(2).strip()
    return out


def passage(text: str) -> str:
    """A map's or timeline's passage: its `passage:` line, or the whole block when it has no keys."""
    keys = _keys(text)
    return keys.get("passage", "") if keys else text.strip()


def _words(text: str) -> set[str]:
    """The IDs a block may name: every word of its lines but the title and passage."""
    out: set[str] = set()
    for line in text.splitlines():
        m = _KEY.match(line)
        if m and m.group(1).lower() in ("title", "passage", "range", "years"):
            continue
        value = m.group(2) if m else line
        out |= {w.strip().lower() for w in re.split(r",|→|->", value) if w.strip()}
    return out


def _refs(text: str):
    try:
        return parse(text) if text.strip() else []
    except ValueError:
        return []


@dataclass
class Allowed:
    """What a page's pictures show: IDs (lower case) a visitor may ask for, and passages."""
    places: set[str] = field(default_factory=set)
    place_passages: set[str] = field(default_factory=set)
    people: set[str] = field(default_factory=set)
    events: set[str] = field(default_factory=set)
    event_passages: set[str] = field(default_factory=set)


def _map(db: sqlite3.Connection, text: str, a: Allowed) -> None:
    words, where = _words(text) if _keys(text) else set(), passage(text)
    a.places |= words | {p["id"].lower() for p in places.by_ids(db, sorted(words))[0]}
    if where:
        a.place_passages.add(where)
        a.places |= {p["id"].lower() for p in places.for_refs(db, _refs(where))}


def _family(db: sqlite3.Connection, text: str, a: Allowed) -> None:
    keys = _keys(text)
    for want in {keys.get("root") or ("" if keys else text.strip()), keys.get("focus", "")} - {""}:
        p = people.resolve(db, want)
        if not p:
            continue
        f = people.family(db, p["id"]) or {}
        a.people |= {p["id"].lower(), want.lower()}
        for group in ("parents", "spouses", "children", "siblings"):
            a.people |= {r["id"].lower() for r in f.get(group, [])}


def _timeline(db: sqlite3.Connection, text: str, a: Allowed) -> None:
    words, when = _words(text) if _keys(text) else set(), passage(text)
    a.events |= words | {e["id"].lower() for e in events.by_ids(db, sorted(words))[0]}
    if when:
        a.event_passages.add(when)
        a.events |= {e["id"].lower() for e in events.for_refs(db, _refs(when))}


def allowed(db: sqlite3.Connection, pictures: list[tuple[str, str]]) -> Allowed:
    a = Allowed()
    have_events = events.has_events(db)
    for kind, text in pictures:
        if kind == "map":
            _map(db, text, a)
        elif kind == "family":
            _family(db, text, a)
        elif kind == "timeline" and have_events:
            _timeline(db, text, a)
    for eid in sorted(a.events):                   # an event's details show its places on a map
        d = events.detail(db, eid) if events.get(db, eid) else None
        if d:
            a.places |= {p["id"].lower() for p in d["places"]}
    return a


def ids(text: str) -> list[str]:
    return [i.strip() for i in text.split(",") if i.strip()]
