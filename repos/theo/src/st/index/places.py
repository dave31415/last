"""Places in the Bible, for maps: OpenBible.info's Bible Geocoding Data (CC BY 4.0).

Every place the Bible names, with the verses that name it and where it is thought to be. A
place's location is its best-supported identification, with OpenBible's confidence (0–1000) and
the other proposals kept as alternatives, so a map can show an uncertain place as uncertain.
Regions and peoples are located at a representative point (Assyria at Nineveh), so they
are marked as such, not as a border.

Places are looked up by passage (`in_passage`: every place named in Isaiah 10) and by ID
(`get`: Philippi's verses, its alternatives and its entries in the Bible dictionaries).
"""

from __future__ import annotations

from st.index import schema

import json
import re
import sqlite3
from pathlib import Path

from st.bible import BOOKS, DISPLAY
from st.index import query as Q
from st.index import verselist

CREDIT = "Places: OpenBible.info (CC BY 4.0)"


def _lonlat(s: str | None) -> tuple[float, float] | None:
    try:
        lon, lat = (float(x) for x in (s or "").split(","))
        return lon, lat
    except ValueError:
        return None


def build(db: sqlite3.Connection, geo: Path) -> int:
    """(Re)build the places tables from texts/geo/. Returns how many places; 0 if the data
    hasn't been fetched (st fetch)."""
    db.executescript(schema.load("places"))
    delete_places = "DELETE FROM places"
    db.execute(delete_places)
    delete_place_verses = "DELETE FROM place_verses"
    db.execute(delete_place_verses)
    ancient, modern = geo / "OpenBible_Ancient-Places.jsonl", geo / "OpenBible_Modern-Locations.jsonl"
    if not ancient.exists() or not modern.exists():
        return 0
    sites = {}
    for line in modern.open(encoding="utf-8"):
        m = json.loads(line)
        sites[m["id"]] = (_lonlat(m.get("lonlat")), (m.get("precision") or {}).get("meters"))
    n = 0
    for line in ancient.open(encoding="utf-8"):
        a = json.loads(line)
        extra = json.loads(a["extra"]) if isinstance(a.get("extra"), str) else a.get("extra") or {}
        found = []
        for s in sorted(extra.get("associations", []), key=lambda s: -s.get("score", 0)):
            ll, prec = sites.get(s.get("modern_id"), (None, None))
            if ll and s.get("score", 0) > 0:
                found.append({"site": s.get("name"), "lon": ll[0], "lat": ll[1],
                              "score": s.get("score", 0), "precision": prec})
        best = found[0] if found else None
        verses = [(int(v["sort"][:2]), int(v["sort"][2:5]), int(v["sort"][5:])) for v in a.get("verses", [])
                  if re.fullmatch(r"\d{8}", v.get("sort", ""))]
        insert_places = "INSERT INTO places VALUES (?,?,?,?,?,?,?,?,?,?)"
        db.execute(insert_places, (
            a["url_slug"], re.sub(r" \d+$", "", a["friendly_id"]), (a.get("types") or ["place"])[0],
            best and best["lon"], best and best["lat"], best and best["site"], best and best["score"],
            best and best["precision"],
            json.dumps([{k: f[k] for k in ("site", "lon", "lat", "score")} for f in found[1:6]]),
            len(verses)))
        insert_place_verses = "INSERT INTO place_verses VALUES (?,?,?,?)"
        db.executemany(insert_place_verses, [(a["url_slug"], *v) for v in verses])
        n += 1
    return n


def _row(r: sqlite3.Row) -> dict:
    d = dict(r)
    d["alternatives"] = json.loads(d["alternatives"] or "[]")
    return d


def in_passage(db: sqlite3.Connection, book_ord: int, chapter: int, verse_from: int = 0,
               verse_to: int = 999) -> list[dict]:
    """The places named in a passage, in the order they first appear, each with its verses there."""
    db.row_factory = sqlite3.Row
    sql = ("SELECT p.*, group_concat(v.verse) AS here, min(v.verse) AS first FROM place_verses v "
           "JOIN places p ON p.id = v.place_id WHERE v.book_ord=? AND v.chapter=? AND v.verse BETWEEN ? AND ? "
           "GROUP BY p.id ORDER BY first, p.name")
    rows = db.execute(sql, (book_ord, chapter, verse_from, verse_to)).fetchall()
    out = []
    for r in rows:
        d = _row(r)
        d["here"] = sorted({int(x) for x in d.pop("here").split(",")})
        d.pop("first")
        out.append(d)
    return out


def for_refs(db: sqlite3.Connection, refs) -> list[dict]:
    """The places named in a list of st.bible.Ref (a passage that may span chapters), merged."""
    order = {name: i + 1 for i, (name, _) in enumerate(BOOKS)}
    seen: dict[str, dict] = {}
    for r in refs:
        for ch in range(r.ch1, r.ch2 + 1):
            lo = r.v1 if ch == r.ch1 and r.v1 else 0
            hi = r.v2 if ch == r.ch2 and r.v2 else 999
            if r.v1 and not r.v2 and r.ch1 == r.ch2:
                hi = r.v1
            for p in in_passage(db, order[r.book], ch, lo, hi):
                if p["id"] in seen:
                    seen[p["id"]]["here"] += [(ch, v) for v in p["here"]]
                else:
                    p["here"] = [(ch, v) for v in p["here"]]
                    seen[p["id"]] = p
    return list(seen.values())


def ref_text(book_ord: int, chapter: int, verse: int) -> str:
    return f"{DISPLAY[BOOKS[book_ord - 1][0]]} {chapter}:{verse}"


def get(db: sqlite3.Connection, place_id: str) -> dict | None:
    """One place: its location and alternatives, every verse naming it, and its Bible dictionary
    entries (by title) in the library."""
    db.row_factory = sqlite3.Row
    by_id = "SELECT * FROM places WHERE id=?"
    r = db.execute(by_id, (place_id,)).fetchone()
    if not r:
        return None
    d = _row(r)
    its_verses = "SELECT book_ord, chapter, verse FROM place_verses WHERE place_id=? ORDER BY book_ord, chapter, verse"
    d["refs"] = [tuple(v) for v in db.execute(its_verses, (place_id,))]
    d["dictionary"] = [{k: e[k] for k in ("id", "work_id", "name")} for e in Q.dictionary_entries(db, [d["name"]])]
    return d


def by_ids(db: sqlite3.Connection, ids: list[str]) -> tuple[list[dict], list[str]]:
    """The places with these IDs, in the order given (for a map in an answer), and the IDs not
    found. An ID that isn't one may still be a place's name ('Antioch'): it then means the place
    of that name the Bible names most often."""
    db.row_factory = sqlite3.Row
    found, missing, seen = [], [], set()
    for want in ids:
        by_name = "SELECT * FROM places WHERE lower(name)=lower(?) ORDER BY verses DESC LIMIT 1"
        by_id = "SELECT * FROM places WHERE id=?"
        r = db.execute(by_id, (want,)).fetchone() or db.execute(by_name, (want.replace("-", " "),)).fetchone()
        if not r:
            missing.append(want)
        elif r["id"] not in seen:
            seen.add(r["id"])
            found.append(_row(r) | {"here": []})
    return found, missing


def search(db: sqlite3.Connection, name: str, limit: int = 10) -> list[dict]:
    """Places whose name matches (exact names first, then by how often the Bible names them)."""
    db.row_factory = sqlite3.Row
    sql = "SELECT * FROM places WHERE name LIKE ? ORDER BY lower(name)=lower(?) DESC, verses DESC LIMIT ?"
    rows = db.execute(sql, (f"%{name}%", name, limit)).fetchall()
    return [_row(r) for r in rows]


def certainty(score: int | None) -> str:
    """OpenBible's confidence in words."""
    if score is None:
        return "not located"
    if score >= 900:
        return "certain"
    if score >= 500:
        return "probable"
    if score >= 200:
        return "possible"
    return "uncertain"


CO_NAMED = 25       # places shown on a person's page
CO_NAMED_PEOPLE = 40   # people shown on a place's page


def named_with_person(db: sqlite3.Connection, person_id: str, limit: int = CO_NAMED) -> list[dict]:
    """The located places named in the same verses as a person (st.index.people), the most often
    named together first, each with `together`: how many verses name both. Being named together
    is not a claim that the person was there."""
    db.row_factory = sqlite3.Row
    sql = ("SELECT p.*, count(*) AS together FROM person_verses v JOIN place_verses pv "
           "ON pv.book_ord = v.book_ord AND pv.chapter = v.chapter AND pv.verse = v.verse "
           "JOIN places p ON p.id = pv.place_id WHERE v.person_id=? AND p.lon IS NOT NULL "
           "GROUP BY p.id ORDER BY together DESC, p.verses DESC, p.name LIMIT ?")
    return [_row(r) | {"certainty": certainty(r["score"])} for r in db.execute(sql, (person_id, limit))]


def people_named_with(db: sqlite3.Connection, place_id: str, limit: int = CO_NAMED_PEOPLE) -> list[dict]:
    """The people (st.index.people) named in the same verses as a place, the most often named
    together first: [{id, title, verses, together}]. Being named together is not a claim that
    they were there."""
    sql = ("SELECT p.id, p.title, p.verses, count(*) AS together FROM place_verses v JOIN person_verses pv "
           "ON pv.book_ord = v.book_ord AND pv.chapter = v.chapter AND pv.verse = v.verse "
           "JOIN people p ON p.id = pv.person_id WHERE v.place_id=? "
           "GROUP BY p.id ORDER BY together DESC, p.verses DESC, p.title LIMIT ?")
    return [dict(r) for r in db.execute(sql, (place_id, limit))]


def page(db: sqlite3.Connection, place_id: str, version: str = "kjv") -> dict | None:
    """Everything a place's page shows: its location and the other proposed sites (with their
    certainty), its dictionary entries (Hitchcock's meaning of the name apart), its verses (st.index.verselist) and the people named in
    the same verses (people_named_with)."""
    d = get(db, place_id)
    if not d:
        return None
    d["certainty"] = certainty(d["score"])
    for a in d["alternatives"]:
        a["certainty"] = certainty(a["score"])
    entries = Q.dictionary_entries(db, [d["name"]])
    d["dictionary"] = [{k: e[k] for k in ("id", "work_id", "name", "title")}
                       for e in entries if e["work_id"] != Q.NAME_MEANINGS]
    d["meanings"] = [{k: e[k] for k in ("id", "title", "text")} for e in entries if e["work_id"] == Q.NAME_MEANINGS]
    d["verse_list"] = verselist.listing(db, d.pop("refs"), version)
    d["people"] = people_named_with(db, place_id)
    d["credit"] = CREDIT
    return d
