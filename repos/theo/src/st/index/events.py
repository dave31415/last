"""Events in the Bible and in church history, for timelines: Theographic Bible Metadata's events
(CC BY-SA 4.0), with the corrections, disputed dates, periods and church-history events of
data/timeline.yaml.

Theographic dates its events by one chronology, Ussher's as revised by Floyd Nolen Jones
(CHRONOLOGY), in astronomical years (0 is 1 BC); the index keeps historical years, negative for
BC with no year 0, so -1491 is 1491 BC. A disputed date keeps the chronology's year and lists the
other proposals, with who holds them; `lo` and `hi` span them all, so a timeline can draw the band.

An event's ID is its title as a slug ('exodus-from-egypt'); the hand-written ones choose their
own ('council-of-nicaea'). Each event has its verses, people (st.index.people) and places
(st.index.places: Theographic's places are matched to OpenBible.info's through their links to
it), and a church-history event its sources in the library (node IDs, which `build` checks).

Looked up by ID (`get`, `detail`, `by_ids`), by passage (`for_refs`), person (`for_person`),
place (`for_place`), years (`in_range`) and title (`search`); `lookup` tries each in turn.
"""

from __future__ import annotations

import json
import math
import re
import sqlite3
from pathlib import Path

import yaml

from st import catalog
from st.bible import BOOKS, Ref, parse
from st.cite import cite
from st.index import people, places, schema, verselist
from st.index import query as Q
from st.index.scripture import chapter_lengths
from st.paths import ROOT

TIMELINE = ROOT / "data" / "timeline.yaml"
CREDIT = "Events: Theographic Bible Metadata (CC BY-SA 4.0)"
CHURCH_CREDIT = "Church history: Theo"
CHRONOLOGY = ("Theographic's biblical dates follow one chronology, Ussher's as revised by Floyd Nolen "
              "Jones (creation in 4004 BC, the Exodus in 1491 BC, Solomon's death in 975 BC); others "
              "date many events differently, and the disputed ones show each proposal.")
KINDS = ("bible", "church", "period")
ABOUT_BEFORE = -1095        # Theographic's dates before Saul's reign are printed "c."
UNSTATED = 2                # the weight of an event that stands on its own; 1 for a birth, death,
#                             lifetime or part of another, unless data/timeline.yaml says otherwise
_ORDER = {name: i + 1 for i, (name, _) in enumerate(BOOKS)}


def slug(title: str) -> str:
    """'Construction of Solomon's Temple' -> 'construction-of-solomons-temple'."""
    return re.sub(r"[^a-z0-9]+", "-", title.lower().replace("'", "").replace("’", "")).strip("-")


def historical(astronomical: int) -> int:
    """Theographic's astronomical year (0 is 1 BC) as a historical one (-1 is 1 BC, no year 0)."""
    return astronomical - 1 if astronomical <= 0 else astronomical


def _astronomical(year: int) -> int:
    return year + 1 if year < 0 else year


def _start(date: str) -> int | None:
    """'-1490', '0030-04-04', '28' -> the astronomical year; None if there is none."""
    m = re.match(r"^\s*(-?\d+)", date or "")
    return int(m.group(1)) if m else None


def _years(duration: str) -> float:
    """'40Y', '7Y6M', '3M10D', '2.5Y', '1W' -> how many years."""
    per = {"Y": 1, "M": 1 / 12, "W": 7 / 365.25, "D": 1 / 365.25}
    return sum(float(n) * per[u] for n, u in re.findall(r"(\d+(?:\.\d+)?)([YMWD])", duration or ""))


def year_text(year: int, about: bool = False, era: bool = False) -> str:
    """-1491 -> '1491 BC'; 30 -> '30', or 'AD 30' with `era`; 'c. ' first when `about`."""
    c = "c. " if about else ""
    return f"{c}{-year} BC" if year < 0 else f"{c}AD {year}" if era else f"{c}{year}"


def date_text(e: dict) -> str:
    """An event's date in words: 'c. 1491 BC', '1055–1015 BC', '4 BC – AD 30', 'AD 70', '1643–1653'."""
    y, z, about = e["year"], e["end_year"], bool(e["about"])
    era = (z if z is not None else y) < 1000 and y > 0
    if z is None:
        return year_text(y, about, era)
    if y < 0 and z < 0:
        return f"{'c. ' if about else ''}{-y}–{-z} BC"
    if y < 0:
        return f"{year_text(y, about)} – {year_text(z, False, True)}"
    return f"{'c. ' if about else ''}{'AD ' if era else ''}{y}–{z}"


def proposal_text(p: dict) -> str:
    """'c. 1446 BC — early date: 1 Kings 6:1 (…)'."""
    when = year_text(p["year"], bool(p.get("about")), 0 < p["year"] < 1000)
    return f"{when} — {p['label']}: {p['basis']}" if p.get("basis") else f"{when} — {p['label']}"


# ---- data/timeline.yaml --------------------------------------------------------------------------

def load_timeline(path: Path = TIMELINE) -> dict:
    """data/timeline.yaml, each part present (weights, dates, disputed, bible, periods, church)."""
    data = (yaml.safe_load(path.read_text(encoding="utf-8")) if path.exists() else None) or {}
    return {"weights": data.get("weights") or {}, "dates": data.get("dates") or {},
            "disputed": data.get("disputed") or {},
            "bible": data.get("bible") or [], "periods": data.get("periods") or [],
            "church": data.get("church") or []}


def _check_year(where: str, e: dict) -> None:
    for k in ("year", "end"):
        if k in e and e[k] is not None and (not isinstance(e[k], int) or e[k] == 0):
            raise ValueError(f"{where}: {e.get('id')}: {k} must be a whole year, not 0: {e[k]!r}")
    if e.get("end") is not None and e.get("year") is not None and e["end"] <= e["year"]:
        raise ValueError(f"{where}: {e.get('id')}: end ({e['end']}) must come after year ({e['year']})")


def _proposals(where: str, eid: str, d: dict) -> list[dict]:
    out = []
    for p in d.get("proposals") or []:
        if not isinstance(p.get("year"), int) or p["year"] == 0 or not p.get("label"):
            raise ValueError(f"{where}: disputed {eid}: each proposal needs a year (not 0) and a label: {p}")
        out.append({"year": p["year"], "label": str(p["label"]), "basis": " ".join(str(p.get("basis", "")).split()),
                    "about": bool(p.get("about"))})
    if len(out) < 2:
        raise ValueError(f"{where}: disputed {eid}: give at least two proposals")
    return out


# ---- building ------------------------------------------------------------------------------------

def _verse_refs(verses_file: Path) -> dict[str, tuple[int, int, int]]:
    refs = {}
    for v in json.loads(verses_file.read_text(encoding="utf-8")):
        vid = str(v["fields"].get("verseID", ""))
        if len(vid) == 8 and vid.isdigit():
            refs[v["id"]] = (int(vid[:2]), int(vid[2:5]), int(vid[5:]))
    return refs


def _place_ids(places_file: Path, geo: Path) -> dict[str, str]:
    """Theographic's place record ID -> OpenBible.info's place ID (the places table's), through
    the link to OpenBible each Theographic place carries."""
    ancient = geo / "OpenBible_Ancient-Places.jsonl"
    if not places_file.exists() or not ancient.exists():
        return {}
    slugs = {}
    for line in ancient.open(encoding="utf-8"):
        a = json.loads(line)
        slugs[a["id"]] = a["url_slug"]
    out = {}
    for p in json.loads(places_file.read_text(encoding="utf-8")):
        key = (p["fields"].get("openBibleUri") or "").rstrip("/").rsplit("/", 1)[-1]
        if key in slugs:
            out[p["id"]] = slugs[key]
    return out


def _ref_ranges(r: Ref):
    """(book number, chapter, first verse, last verse) for each chapter a reference covers."""
    for ch in range(r.ch1, r.ch2 + 1):
        lo = r.v1 if ch == r.ch1 and r.v1 else 0
        hi = r.v2 if ch == r.ch2 and r.v2 else 999
        if r.v1 and not r.v2 and r.ch1 == r.ch2:
            hi = r.v1
        yield _ORDER[r.book], ch, lo, hi


def _expand(db: sqlite3.Connection, refs: list[str]) -> list[tuple[int, int, int]]:
    """The verses (in the KJV) that references cover."""
    out: set[tuple[int, int, int]] = set()
    for text in refs:
        for r in parse(text):
            for b, ch, lo, hi in _ref_ranges(r):
                sql = "SELECT book_ord, chapter, verse FROM verses WHERE version='kjv' AND book_ord=? AND chapter=? AND verse BETWEEN ? AND ?"
                out |= {tuple(x) for x in db.execute(sql, (b, ch, lo, hi))}
    return sorted(out)


def _theographic(folder: Path, geo: Path, weights: dict) -> list[dict]:
    """Theographic's events as rows to insert, with their verses, people and places."""
    events_file, verses_file = folder / "Theographic_Events.json", folder / "Theographic_Verses.json"
    people_file = folder / "Theographic_People.json"
    if not events_file.exists() or not verses_file.exists() or not people_file.exists():
        return []
    refs = _verse_refs(verses_file)
    who = {r["id"]: r["fields"]["personLookup"] for r in json.loads(people_file.read_text(encoding="utf-8"))}
    where = _place_ids(folder / "Theographic_Places.json", geo)
    records = json.loads(events_file.read_text(encoding="utf-8"))
    records.sort(key=lambda r: (r["fields"].get("sortKey") or 0, r["fields"].get("eventID") or 0))
    out = []
    for r in records:
        f = r["fields"]
        start = _start(f.get("startDate", ""))
        year = historical(start) if start is not None else None
        span = math.floor(_years(f.get("duration", "")))
        end = historical(start + span) if start is not None and span >= 1 else None
        minor = bool(f.get("partOf")) or re.match(r"(Birth|Death|Lifetime) of ", f["title"]) is not None
        eid = slug(f["title"])
        out.append({
            "id": eid, "title": f["title"].strip(), "kind": "bible", "year": year, "end_year": end,
            "about": int(year is not None and year < ABOUT_BEFORE), "proposals": None,
            "weight": weights.get(eid, 1 if minor else UNSTATED), "sources": None,
            "note": " ".join((f.get("notes") or "").split()) or None,
            "verses": sorted({refs[v] for v in f.get("verses", []) if v in refs}),
            "people": [who[p] for p in dict.fromkeys(f.get("participants", [])) if p in who],
            "places": [where[p] for p in dict.fromkeys(f.get("locations", [])) if p in where],
        })
    return out


def _known(db: sqlite3.Connection, table: str, ids: list[str]) -> set[str]:
    found = set()
    for i in ids:
        sql = f"SELECT 1 FROM {table} WHERE id=?"
        if db.execute(sql, (i,)).fetchone():
            found.add(i)
    return found


def _sources(db: sqlite3.Connection, e: dict, where: str) -> list[str]:
    """An event's sources, checked: each in a work the catalog knows and, if the index holds the
    work, a node that exists. A work the index doesn't hold (one not fetched) is left out."""
    works = catalog.entries()
    out = []
    for s in e.get("sources") or []:
        wid = s.split(".")[0]
        if wid not in works:
            raise ValueError(f"{where}: {e['id']}: source {s!r}: no work {wid!r} in catalog.yaml")
        if not _known(db, "works", [wid]):
            continue
        if not _known(db, "nodes", [s]):
            raise ValueError(f"{where}: {e['id']}: no node {s!r} in the library")
        out.append(s)
    return out


def _hand_written(db: sqlite3.Connection, tl: dict, where: str) -> list[dict]:
    """data/timeline.yaml's biblical and church events, checked: their years, people, places and
    sources (_sources)."""
    out = []
    for kind in ("bible", "church"):
        for e in tl[kind]:
            if not e.get("id") or not e.get("title") or "year" not in e:
                raise ValueError(f"{where}: each {kind} event needs an id, a title and a year: {e}")
            _check_year(where, e)
            who, at = list(e.get("people") or []), list(e.get("places") or [])
            for table, ids, what in (("people", who, "person"), ("places", at, "place")):
                missing = set(ids) - _known(db, table, ids)
                if missing:
                    raise ValueError(f"{where}: {e['id']}: no {what} {sorted(missing)}")
            out.append({
                "id": e["id"], "title": e["title"], "kind": kind, "year": e["year"], "end_year": e.get("end"),
                "about": int(bool(e.get("about"))), "proposals": None, "weight": int(e.get("weight", UNSTATED)),
                "sources": _sources(db, e, where) if kind == "church" or "sources" in e else None,
                "note": " ".join(str(e.get("note") or "").split()) or None,
                "verses": _expand(db, e.get("verses") or []), "people": who, "places": at,
            })
    return out


def _periods(tl: dict, by_id: dict[str, dict], where: str, have_theographic: bool) -> list[dict]:
    """The periods, as rows; one dated by an event of Theographic's is left out without its data."""
    out = []
    for p in tl["periods"]:
        if not p.get("id") or not p.get("title"):
            raise ValueError(f"{where}: each period needs an id and a title: {p}")
        if p.get("event") and not have_theographic:
            continue
        if p.get("event"):
            src = by_id.get(p["event"])
            if src is None:
                raise ValueError(f"{where}: period {p['id']}: no event {p['event']!r}")
            year, end = src["year"], src["end_year"]
        else:
            _check_year(where, p)
            year, end = p.get("year"), p.get("end")
        if year is None or end is None:
            raise ValueError(f"{where}: period {p['id']}: give year and end, or an event with both")
        out.append({"id": p["id"], "title": p["title"], "kind": "period", "year": year, "end_year": end,
                    "about": int(bool(p.get("about"))), "proposals": None, "weight": 3,
                    "sources": None, "note": p.get("kind", "bible"), "verses": [], "people": [], "places": []})
    return out


def _redate(by_id: dict[str, dict], tl: dict, where: str, have_theographic: bool) -> None:
    """Apply data/timeline.yaml's `dates`: Theographic's dates corrected within its chronology."""
    for eid, d in tl["dates"].items():
        if eid not in by_id:
            if have_theographic:
                raise ValueError(f"{where}: dates: no event {eid!r}")
            continue
        d = {"id": eid, **(d or {})}
        if "year" not in d:
            raise ValueError(f"{where}: dates: {eid}: needs a year")
        _check_year(where, d)
        by_id[eid]["year"], by_id[eid]["end_year"] = d["year"], d.get("end")


def _correct(by_id: dict[str, dict], tl: dict, where: str, have_theographic: bool) -> None:
    """Apply data/timeline.yaml's corrected and disputed dates to the events. Without
    Theographic's data (not fetched) there is nothing of its to correct; with it, an ID that isn't
    an event is an error."""
    if have_theographic:
        for eid in tl["weights"]:
            if eid not in by_id:
                raise ValueError(f"{where}: weights: no event {eid!r}")
    _redate(by_id, tl, where, have_theographic)
    for eid, d in tl["disputed"].items():
        if eid not in by_id:
            if have_theographic:
                raise ValueError(f"{where}: disputed: no event {eid!r}")
            continue
        e = by_id[eid]
        e["proposals"] = _proposals(where, eid, d or {})
        if (d or {}).get("note"):
            note = " ".join(str(d["note"]).split())
            e["note"] = f"{e['note']} {note}" if e["note"] else note


def _insert(db: sqlite3.Connection, seq: int, r: dict) -> None:
    years = [y for y in [r["year"], r["end_year"]] + [p["year"] for p in r["proposals"] or []] if y is not None]
    insert_events = "INSERT INTO events VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)"
    db.execute(insert_events, (
        r["id"], r["title"], r["kind"], r["year"], r["end_year"], r["about"],
        min(years) if years else None, max(years) if years else None,
        json.dumps(r["proposals"]) if r["proposals"] else None, r["weight"], seq,
        json.dumps(r["sources"]) if r["sources"] is not None else None, r["note"]))
    insert_event_verses = "INSERT INTO event_verses VALUES (?,?,?,?)"
    db.executemany(insert_event_verses, [(r["id"], *v) for v in r["verses"]])
    insert_event_people = "INSERT INTO event_people VALUES (?,?)"
    db.executemany(insert_event_people, [(r["id"], p) for p in r["people"]])
    insert_event_places = "INSERT INTO event_places VALUES (?,?)"
    db.executemany(insert_event_places, [(r["id"], p) for p in r["places"]])


def build(db: sqlite3.Connection, folder: Path, geo: Path, timeline: Path = TIMELINE) -> int:
    """(Re)build the events tables from Theographic's events (texts/people/) and data/timeline.yaml.
    Run after the works, Bibles, places and people are in: the hand-written events are checked
    against them, and an ID that isn't there is an error, so a typo can't pass unnoticed. Returns
    how many events and periods."""
    db.executescript(schema.load("events"))
    for t in ("events", "event_verses", "event_people", "event_places"):
        delete = f"DELETE FROM {t}"
        db.execute(delete)
    where = timeline.name
    tl = load_timeline(timeline)
    rows = _theographic(folder, geo, tl["weights"])
    have_theographic = bool(rows)
    rows += _hand_written(db, tl, where)
    by_id: dict[str, dict] = {}
    for r in rows + _periods(tl, {r["id"]: r for r in rows}, where, have_theographic):
        if r["id"] in by_id:
            raise ValueError(f"{where}: two events or periods with the ID {r['id']!r}")
        by_id[r["id"]] = r
    _correct(by_id, tl, where, have_theographic)
    rows = list(by_id.values())
    # in date order; Theographic's own order (by its sortKey) within a year, as `rows` has it
    order = sorted(range(len(rows)), key=lambda i: (rows[i]["year"] if rows[i]["year"] is not None else math.inf,
                                                     rows[i]["kind"] != "period", i))
    for seq, i in enumerate(order, 1):
        _insert(db, seq, rows[i])
    return len(rows)


# ---- looking up ----------------------------------------------------------------------------------

def _row(r: sqlite3.Row) -> dict:
    d = dict(r)
    d["about"] = bool(d["about"])
    d["proposals"] = json.loads(d["proposals"]) if d["proposals"] else []
    d["sources"] = json.loads(d["sources"]) if d["sources"] is not None else None
    if d["kind"] == "period":
        d["period_of"] = d.pop("note") or "bible"      # a period's note is which history it belongs to
        d["note"] = None
    d["date"] = date_text(d)
    return d


def has_events(db: sqlite3.Connection) -> bool:
    """Whether this index has the events tables (one built before them hasn't)."""
    sql = "SELECT 1 FROM sqlite_master WHERE name='events'"
    return db.execute(sql).fetchone() is not None


def get(db: sqlite3.Connection, eid: str) -> dict | None:
    db.row_factory = sqlite3.Row
    sql = "SELECT * FROM events WHERE id=?"
    r = db.execute(sql, (eid.strip(),)).fetchone()
    return _row(r) if r else None


def by_ids(db: sqlite3.Connection, ids: list[str]) -> tuple[list[dict], list[str]]:
    """The events with these IDs, in the order given, and the IDs not found. An ID that isn't one
    may be an event's title ('The Exodus from Egypt' finds exodus-from-egypt)."""
    found, missing, seen = [], [], set()
    for want in ids:
        e = get(db, want) or get(db, slug(want)) or get(db, slug(re.sub(r"^the\s+", "", want, flags=re.I)))
        if not e:
            missing.append(want)
        elif e["id"] not in seen:
            seen.add(e["id"])
            found.append(e)
    return found, missing


def _many(db: sqlite3.Connection, sql: str, args: tuple, kind: str | None) -> list[dict]:
    db.row_factory = sqlite3.Row
    out = [_row(r) for r in db.execute(sql, args)]
    return [e for e in out if (e["kind"] == kind if kind else e["kind"] != "period")]


def for_refs(db: sqlite3.Connection, refs: list[Ref], kind: str | None = None) -> list[dict]:
    """The events whose verses fall in a passage, in date order."""
    ids: dict[str, None] = {}
    for r in refs:
        for b, ch, lo, hi in _ref_ranges(r):
            sql = "SELECT DISTINCT event_id FROM event_verses WHERE book_ord=? AND chapter=? AND verse BETWEEN ? AND ?"
            ids.update((x[0], None) for x in db.execute(sql, (b, ch, lo, hi)))
    found, _ = by_ids(db, list(ids))
    return sorted([e for e in found if not kind or e["kind"] == kind], key=lambda e: e["seq"])


def for_person(db: sqlite3.Connection, pid: str, kind: str | None = None) -> list[dict]:
    """The events a person takes part in, in date order."""
    sql = "SELECT e.* FROM event_people p JOIN events e ON e.id = p.event_id WHERE p.person_id=? ORDER BY e.seq"
    return _many(db, sql, (pid,), kind)


def for_place(db: sqlite3.Connection, place_id: str, kind: str | None = None) -> list[dict]:
    """The events that happen at a place, in date order."""
    sql = "SELECT e.* FROM event_places p JOIN events e ON e.id = p.event_id WHERE p.place_id=? ORDER BY e.seq"
    return _many(db, sql, (place_id,), kind)


def in_range(db: sqlite3.Connection, lo: int, hi: int, kind: str | None = None) -> list[dict]:
    """The events (or, with kind 'period', the periods) that overlap the years lo..hi."""
    sql = "SELECT * FROM events WHERE year IS NOT NULL AND lo <= ? AND coalesce(end_year, hi) >= ? ORDER BY seq"
    return _many(db, sql, (hi, lo), kind)


def periods(db: sqlite3.Connection, lo: int, hi: int) -> list[dict]:
    return in_range(db, lo, hi, "period")


def search(db: sqlite3.Connection, q: str, kind: str | None = None, limit: int = 30) -> list[dict]:
    """Events whose title has these words, the more important first, then by date."""
    words = [w for w in re.findall(r"[\w']+", q.lower()) if w not in {"the", "of", "a"}]
    if not words:
        return []
    sql = "SELECT * FROM events WHERE " + " AND ".join("lower(title) LIKE ?" for _ in words) + " ORDER BY weight DESC, seq"
    return _many(db, sql, tuple(f"%{w}%" for w in words), kind)[:limit]


_SIDE = re.compile(r"^(?:(AD|BC)\s*)?(-?\d+)\s*(AD|BC)?$", re.I)


def parse_years(text: str) -> tuple[int, int] | None:
    """'-1050..-580', '1500..1650', '1050 BC..580 BC', '1050..580 BC', '4 BC..AD 70' -> (lo, hi)."""
    sides = re.split(r"\s*(?:\.\.|–|—|\bto\b)\s*", text.strip())
    if len(sides) != 2:
        return None
    parsed = [_SIDE.match(x.strip()) for x in sides]
    if not all(parsed):
        return None
    eras = [((m.group(1) or m.group(3) or "").upper(), int(m.group(2))) for m in parsed if m]
    if eras[1][0] == "BC" and not eras[0][0]:
        eras[0] = ("BC", eras[0][1])                    # '1050..580 BC': both BC
    a, b = (-abs(n) if era == "BC" else n for era, n in eras)
    return (a, b) if a <= b else (b, a)


def lookup(db: sqlite3.Connection, query: str, kind: str | None = None) -> tuple[str, list[dict]]:
    """What `st events` and the API answer: the events a range of years, a passage, a person, a
    place (an ID, then a name) or a title names, tried in that order. Returns what was found ('the years 1500–1650',
    'Abraham') and the events."""
    span = parse_years(query)
    if span:
        return date_text({"year": span[0], "end_year": span[1], "about": False}), in_range(db, *span, kind)
    try:
        refs = parse(query)
    except ValueError:
        refs = []
    if refs:
        return ", ".join(str(r) for r in refs), for_refs(db, refs, kind)
    p = people.get(db, query.strip())
    if p:
        return p["title"], for_person(db, p["id"], kind)
    found, _ = places.by_ids(db, [query.strip()])
    if found and found[0]["id"] == query.strip():
        return found[0]["name"], for_place(db, found[0]["id"], kind)
    p = people.resolve(db, query)
    if p and for_person(db, p["id"], kind):
        return p["title"], for_person(db, p["id"], kind)
    titled = search(db, query, kind)
    if titled:
        return f"titles with \u201c{query.strip()}\u201d", titled
    if found:
        return found[0]["name"], for_place(db, found[0]["id"], kind)
    return query.strip(), []


def detail(db: sqlite3.Connection, eid: str) -> dict | None:
    """One event in full: its date and proposals, note, verses (grouped by book), people, places
    (with their locations, for a small map) and sources in the library, each with its citation;
    a source in a work this connection hides is left out."""
    e = get(db, eid)
    if not e:
        return None
    sql = "SELECT book_ord, chapter, verse FROM event_verses WHERE event_id=? ORDER BY book_ord, chapter, verse"
    vs = [tuple(v) for v in db.execute(sql, (e["id"],))]
    lengths = {(b, c): n for b in {v[0] for v in vs} for c, n in chapter_lengths(db, b).items()}
    e["verses"] = verselist.by_book(vs, lengths)
    e["verse_count"] = len(vs)
    e["passage"] = _passage(db, vs)
    sql = "SELECT person_id FROM event_people WHERE event_id=?"
    e["people"] = [{"id": p["id"], "title": p["title"]} for x in db.execute(sql, (e["id"],))
                   if (p := people.get(db, x[0]))]
    sql = "SELECT place_id FROM event_places WHERE event_id=?"
    found, _ = places.by_ids(db, [x[0] for x in db.execute(sql, (e["id"],))])
    e["places"] = [{"id": p["id"], "name": p["name"], "kind": p["kind"], "lon": p["lon"], "lat": p["lat"],
                    "certainty": places.certainty(p["score"])} for p in found]
    if e["sources"] is not None:
        e["sources"] = [{"id": s, "cite": cite(db, s)} for s in e["sources"] if Q.node(db, s) is not None]
    return e


def _passage(db: sqlite3.Connection, vs: list[tuple[int, int, int]]) -> str:
    """The first run of verses, as a reference to open: 'Exodus 12:31–42'."""
    if not vs:
        return ""
    lengths = {(b, c): n for b in {vs[0][0]} for c, n in chapter_lengths(db, b).items()}
    runs = verselist.runs(vs, lengths)
    first, last = runs[0]
    return f"{verselist.book_name(first[0]).replace('Psalms', 'Psalm')} {verselist.run_text(first, last)}"


def of_person(db: sqlite3.Connection, pid: str) -> list[dict]:
    """A person's page's Events (st.index.people.page has the rest): what a timeline draws of each."""
    return [summary(e) for e in for_person(db, pid)] if has_events(db) else []


def of_place(db: sqlite3.Connection, place_id: str) -> list[dict]:
    """A place's page's Events (st.index.places.page has the rest)."""
    return [summary(e) for e in for_place(db, place_id)] if has_events(db) else []


def timeline(db: sqlite3.Connection, found: list[dict], named: list[dict], missing: list[str]) -> dict:
    """What a timeline draws (/api/events): the events found, each once; the periods named or
    found, or else those the events begin in; the IDs not found; the chronology and credits."""
    rows = list({e["id"]: e for e in found}.values())
    shown = [summary(e) for e in rows if e["kind"] != "period"]
    bands = [summary(e) for e in named + [e for e in rows if e["kind"] == "period"]]
    dated = [e for e in shown if e["year"] is not None]
    if not bands and dated:
        lo, hi = min(e["year"] for e in dated), max(e["year"] for e in dated)
        bands = [summary(p) for p in periods(db, lo, hi) if any(p["year"] <= e["year"] <= p["end_year"] for e in dated)]
    kinds = {e["kind"] for e in rows} | {e.get("period_of", "") for e in bands}
    return {
        "events": shown,
        "periods": list({b["id"]: b for b in bands}.values()),
        "missing": missing,
        "chronology": CHRONOLOGY,
        "credits": [c for k, c in (("bible", CREDIT), ("church", CHURCH_CREDIT)) if k in kinds] or [CREDIT],
    }


def summary(e: dict) -> dict:
    """What a timeline draws of an event (the API's list)."""
    keys = ("id", "title", "kind", "year", "end_year", "about", "lo", "hi", "proposals", "weight", "seq", "date")
    return {k: e[k] for k in keys} | ({"period_of": e["period_of"]} if e["kind"] == "period" else {})
