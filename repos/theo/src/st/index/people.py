"""People in the Bible and their families, for family trees: Theographic Bible Metadata
(CC BY-SA 4.0), with corrections and notes from data/genealogy.yaml.

A family is a graph, not a tree (Abraham married his half-sister; Jacob had children by four
women), so the index keeps people and typed links between them:
- `parent` (a is b's parent), `spouse` (wives and concubines alike) and `sibling` (only where the
  data or a correction says so: most siblings are found through their shared parents);
- each link's evidence: the passages given in data/genealogy.yaml, or else where both people are
  named, in one verse or two in a row (a good guide, not proof), and any note on an inference or a disputed reading.
Names are not IDs: there are ten Josephs. Each person has Theographic's ID ('joseph_1715') and its
title ('Joseph (Mary's Husband)'); other names ('Abram') are kept for search.

Looked up by ID or name (`get`, `resolve`), by passage (`in_passage`), and as a family (`family`:
parents, spouses, children by their other parent, siblings full and half).
"""

from __future__ import annotations

from st.index import schema

import functools
import json
import sqlite3
from pathlib import Path

import yaml

from st.bible import BOOKS, parse
from st.index import places, verselist
from st.index import query as Q
from st.index.places import ref_text
from st.paths import ROOT

CORRECTIONS = ROOT / "data" / "genealogy.yaml"
CREDIT = "People: Theographic Bible Metadata (CC BY-SA 4.0)"
KINDS = ("parent", "spouse", "sibling")
BOTH_MAX = 6  # verses naming both people kept as a link's evidence
# God, Jesus and the Holy Spirit, whom Theographic counts among the people: named in much of the
# Bible, so their pages give the count of verses, not the list. Their dictionary entries are under
# several titles. God is shown as "God (Yahweh)".
DIVINE: dict[str, tuple[str, list[str]]] = {          # ID: (title on the page, dictionary titles)
    "god_1324": ("God (Yahweh)", ["God", "Jehovah", "Jah", "Lord"]),
    "jesus_905": ("Jesus Christ", ["Jesus", "Jesus Christ", "Christ", "Messiah", "Son of God"]),
    "holy_spirit_7400": ("Holy Spirit", ["Holy Spirit", "Holy Ghost", "Spirit", "Comforter"]),
}


def _key(kind: str, a: str, b: str) -> tuple[str, str, str]:
    lo, hi = sorted((a, b))
    return (kind, a, b) if kind == "parent" else (kind, lo, hi)


def load_corrections(path: Path = CORRECTIONS) -> list[dict]:
    """The entries of data/genealogy.yaml, each with its `kind`, `a` and `b`."""
    if not path.exists():
        return []
    out = []
    for e in (yaml.safe_load(path.read_text(encoding="utf-8")) or {}).get("links", []):
        kind = next((k for k in KINDS if k in e), None)
        if not kind or len(e[kind]) != 2:
            raise ValueError(f"{path.name}: each entry needs parent:, spouse: or sibling: [A, B]: {e}")
        out.append({**e, "kind": kind, "a": e[kind][0], "b": e[kind][1]})
    return out


def load_name_drops(path: Path = CORRECTIONS) -> dict[str, list[str]]:
    """data/genealogy.yaml's `names:`: person ID -> the other names (Theographic's alsoCalled) to
    drop, words the data took for names ("hosts" from "the LORD of hosts")."""
    if not path.exists():
        return {}
    names = (yaml.safe_load(path.read_text(encoding="utf-8")) or {}).get("names") or {}
    return {pid: list(e.get("drop", [])) for pid, e in names.items()}


def _drop_names(pid: str, aka: str, drops: dict[str, list[str]], corrections: Path) -> str:
    if pid not in drops:
        return aka
    have = [a.strip() for a in aka.split(",") if a.strip()]
    missing = [d for d in drops[pid] if d not in have]
    if missing:
        raise ValueError(f"{corrections.name}: {pid} isn't also called {', '.join(missing)}")
    return ",".join(a for a in have if a not in drops[pid])


def _ref_texts(refs: list[str]) -> list[str]:
    return [str(r) for ref in refs for r in parse(ref)]


def _verse_refs(verses_file: Path) -> dict[str, tuple[int, int, int]]:
    """Theographic's verse record ID -> (book number, chapter, verse)."""
    refs = {}
    for v in json.loads(verses_file.read_text(encoding="utf-8")):
        vid = str(v["fields"].get("verseID", ""))
        if len(vid) == 8 and vid.isdigit():
            refs[v["id"]] = (int(vid[:2]), int(vid[2:5]), int(vid[5:]))
    return refs


def _data_links(records: list[dict]) -> dict[tuple[str, str, str], dict]:
    """The family links Theographic gives: (kind, a, b) -> {half, refs, note}."""
    ids = {r["id"]: r["fields"]["personLookup"] for r in records}
    links: dict[tuple[str, str, str], dict] = {}

    def link(kind, a, b, half=None):
        cur = links.setdefault(_key(kind, a, b), {"half": half, "refs": None, "note": None})
        if half is not None and (cur["half"] is None or half > cur["half"]):
            cur["half"] = half                     # listed as both full and half: half

    for r in records:
        f = r["fields"]
        pid = f["personLookup"]
        for p in f.get("father", []) + f.get("mother", []):
            link("parent", ids[p], pid)
        for p in f.get("partners", []):
            link("spouse", pid, ids[p])
        for p in f.get("siblings", []):
            link("sibling", pid, ids[p], half=0)   # Theographic's `siblings` are full siblings
        for p in f.get("halfSiblingsSameFather", []) + f.get("halfSiblingsSameMother", []):
            link("sibling", pid, ids[p], half=1)
    return links


def _correct(links: dict[tuple[str, str, str], dict], corrections: Path, known: set[str]) -> None:
    """Apply data/genealogy.yaml to the links: remove, add, or change one's half, refs or note."""
    for e in load_corrections(corrections):
        for pid in (e["a"], e["b"]):
            if pid not in known:
                raise ValueError(f"{corrections.name}: no person {pid!r} (in {e['kind']}: [{e['a']}, {e['b']}])")
        k = _key(e["kind"], e["a"], e["b"])
        if e.get("remove"):
            links.pop(k, None)
            continue
        cur = links.setdefault(k, {"half": None, "refs": None, "note": None})
        if "half" in e:
            cur["half"] = None if e["half"] is None else int(bool(e["half"]))
        if e.get("refs"):
            cur["refs"] = _ref_texts(e["refs"])
        if e.get("note"):
            cur["note"] = " ".join(str(e["note"]).split())


def build(db: sqlite3.Connection, folder: Path, corrections: Path = CORRECTIONS) -> int:
    """(Re)build the people tables from texts/people/ and data/genealogy.yaml. Returns how many
    people; 0 if the data hasn't been fetched (st fetch). A correction naming someone who isn't
    there is an error, so a typo can't pass unnoticed."""
    db.executescript(schema.load("people"))
    for t in ("people", "person_verses", "person_links"):
        delete = f"DELETE FROM {t}"
        db.execute(delete)
    people_file, verses_file = folder / "Theographic_People.json", folder / "Theographic_Verses.json"
    if not people_file.exists() or not verses_file.exists():
        return 0
    refs = _verse_refs(verses_file)
    records = json.loads(people_file.read_text(encoding="utf-8"))
    drops = load_name_drops(corrections)
    unknown = set(drops) - {r["fields"]["personLookup"] for r in records}
    if unknown:
        raise ValueError(f"{corrections.name}: no person {', '.join(sorted(unknown))} (in names:)")
    verses: dict[str, list[tuple[int, int, int]]] = {}
    for r in records:
        f = r["fields"]
        pid = f["personLookup"]
        verses[pid] = sorted({refs[v] for v in f.get("verses", []) if v in refs})
        insert_people = "INSERT INTO people VALUES (?,?,?,?,?,?)"
        db.execute(insert_people, (
            pid, f.get("name", ""), f.get("displayTitle") or f.get("name", ""),
            _drop_names(pid, f.get("alsoCalled") or "", drops, corrections),
            f.get("gender") or "", len(verses[pid])))
        insert_person_verses = "INSERT INTO person_verses VALUES (?,?,?,?)"
        db.executemany(insert_person_verses, [(pid, *v) for v in verses[pid]])
    links = _data_links(records)
    _correct(links, corrections, set(verses))
    rows = []
    for (kind, a, b), v in links.items():
        given = v["refs"] is not None
        if not given:
            v["refs"] = _together(verses.get(a, []), verses.get(b, []))
        rows.append((kind, a, b, v["half"], json.dumps(v["refs"]), int(given), v["note"]))
    insert_person_links = "INSERT INTO person_links VALUES (?,?,?,?,?,?,?)"
    db.executemany(insert_person_links, rows)
    return len(records)


def _together(va: list[tuple[int, int, int]], vb: list[tuple[int, int, int]]) -> list[str]:
    """Where two people are named together: verses naming both, or two verses in a row naming
    one each ("Genesis 25:1–2": Abraham took Keturah; she bore him Zimran …), the first few."""
    sa, sb = set(va), set(vb)
    found = {}
    for x in sorted(sa | sb):
        nxt = (x[0], x[1], x[2] + 1)
        if x in sa and x in sb:
            found[x] = ref_text(*x)
        elif nxt in (sb if x in sa else sa) and not (nxt in sa and nxt in sb):
            found[x] = f"{ref_text(*x)}–{nxt[2]}"
    return [found[k] for k in sorted(found)][:BOTH_MAX]


def _person(r: sqlite3.Row) -> dict:
    return {"id": r["id"], "name": r["name"], "title": r["title"], "aka": r["aka"],
            "gender": r["gender"], "verses": r["verses"]}


def get(db: sqlite3.Connection, pid: str) -> dict | None:
    db.row_factory = sqlite3.Row
    sql = "SELECT * FROM people WHERE id=?"
    r = db.execute(sql, (pid,)).fetchone()
    return _person(r) if r else None


def search(db: sqlite3.Connection, name: str, limit: int = 12) -> list[dict]:
    """People whose name, title or other names match: exact names first, then the most named."""
    db.row_factory = sqlite3.Row
    like = f"%{name}%"
    sql = ("SELECT * FROM people WHERE name LIKE ? OR title LIKE ? OR aka LIKE ? "
           "ORDER BY (lower(name)=lower(?) OR lower(title)=lower(?) OR ','||lower(aka)||',' LIKE ?) DESC, "
           "verses DESC LIMIT ?")
    rows = db.execute(sql, (like, like, like, name, name, f"%,{name.lower()},%", limit)).fetchall()
    return [_person(r) for r in rows]


def resolve(db: sqlite3.Connection, want: str) -> dict | None:
    """An ID, or a name: of the people who go by it, the one the Bible names most often ('Jacob'
    is the patriarch, whom the data calls Israel, not Joseph's grandfather)."""
    p = get(db, want.strip())
    if p:
        return p
    name = want.strip().replace("_", " ").lower()
    named = [p for p in search(db, name, 100) if name in names_of(p)]
    return max(named, key=lambda p: p["verses"]) if named else None


def names_of(p: dict) -> set[str]:
    """Every name a person goes by, in lower case: 'Jacob (Israel)' → jacob (israel), jacob, israel."""
    out = {p["name"].lower(), p["title"].lower(), p["title"].split(" (")[0].lower()}
    return out | {a.strip().lower() for a in p["aka"].split(",") if a.strip()}


def _links(db: sqlite3.Connection, pid: str) -> list[sqlite3.Row]:
    db.row_factory = sqlite3.Row
    sql = "SELECT * FROM person_links WHERE a=? OR b=?"
    return db.execute(sql, (pid, pid)).fetchall()


def _evidence(r: sqlite3.Row | None) -> dict:
    if r is None:
        return {"refs": [], "given": False, "note": None}
    return {"refs": json.loads(r["refs"] or "[]"), "given": bool(r["given"]), "note": r["note"]}


def _half(explicit: sqlite3.Row | None, mine: set[str], theirs: set[str]) -> bool | None:
    """Whether a sibling is a half sibling: as the data says, or else from the parents known
    (both shared: full; one shared and the others known to differ: half), or None if unknown."""
    shared = mine & theirs
    if explicit is not None and explicit["half"] is not None:
        return bool(explicit["half"])
    if len(shared) >= 2:
        return False
    if shared and len(mine) >= 2 and len(theirs) >= 2:
        return True
    return None


def _parents(db: sqlite3.Connection, x: str) -> list[str]:
    sql = "SELECT a FROM person_links WHERE kind='parent' AND b=?"
    return [r[0] for r in db.execute(sql, (x,))]


def _who(db: sqlite3.Connection, x: str) -> dict:
    """The person, or a stand-in carrying the ID for one the people table lacks."""
    return get(db, x) or {"id": x, "name": x, "title": x, "aka": "", "gender": "", "verses": 0}


def _group(r: sqlite3.Row, pid: str) -> str:
    """Which of pid's relatives a parent or spouse link gives."""
    if r["kind"] == "spouse":
        return "spouses"
    return "parents" if r["b"] == pid else "children"


def _sibling_candidates(db: sqlite3.Connection, pid: str, mine: set[str], explicit: set[str]) -> set[str]:
    """Everyone who may be pid's sibling: those the data links, and the other children of pid's parents."""
    out = set(explicit)
    for p in mine:
        sql = "SELECT b FROM person_links WHERE kind='parent' AND a=?"
        out |= {r[0] for r in db.execute(sql, (p,))}
    out.discard(pid)
    return out


def _reach(step: dict[str, set[str]], pid: str) -> int:
    """How many people are reached from pid by taking `step` (to parents, or to children) over and
    over, each counted once however many lines lead to them."""
    seen: set[str] = set()
    todo = [pid]
    while todo:
        new = step.get(todo.pop(), set()) - seen
        seen |= new
        todo.extend(new)
    return len(seen - {pid})


def lineage(db: sqlite3.Connection, pids: set[str]) -> dict[str, dict[str, int]]:
    """How many ancestors and descendants of each person the data knows, in every generation and
    through fathers and mothers alike: {id: {"ancestors": 21, "descendants": 731}}."""
    up: dict[str, set[str]] = {}
    down: dict[str, set[str]] = {}
    sql = "SELECT a, b FROM person_links WHERE kind='parent'"
    for a, b in db.execute(sql):
        up.setdefault(b, set()).add(a)
        down.setdefault(a, set()).add(b)
    return {p: {"ancestors": _reach(up, p), "descendants": _reach(down, p)} for p in pids}


def family(db: sqlite3.Connection, pid: str) -> dict | None:
    """One person and their immediate family, each relative with the evidence for the link:
    parents; spouses; children, grouped by their other parent (Jacob's by Leah, Rachel, Bilhah
    and Zilpah); siblings, full, half or unknown, found through shared parents and the links the
    data gives. A derived sibling's evidence is the parents they share (`via`). Everyone has the
    number of their known ancestors and descendants (`lineage`)."""
    me = get(db, pid)
    if not me:
        return None
    rel: dict[str, list] = {"parents": [], "spouses": [], "children": [], "siblings": []}
    parents = functools.cache(functools.partial(_parents, db))
    who = functools.cache(functools.partial(_who, db))

    explicit_sibs = {}
    for r in _links(db, pid):
        other = r["b"] if r["a"] == pid else r["a"]
        if r["kind"] == "sibling":
            explicit_sibs[other] = r
        else:
            rel[_group(r, pid)].append({**who(other), "link": _evidence(r)})
    for c in rel["children"]:
        c["with"] = next((p for p in parents(c["id"]) if p != pid), None)
    mine = set(parents(pid))
    for s in _sibling_candidates(db, pid, mine, set(explicit_sibs)):
        theirs, sib = set(parents(s)), explicit_sibs.get(s)
        rel["siblings"].append({**who(s), "half": _half(sib, mine, theirs), "via": sorted(mine & theirs),
                                "link": _evidence(sib)})
    for k in rel:
        rel[k].sort(key=lambda x: (-x["verses"], x["title"]))      # the most-named first
    counts = lineage(db, {pid} | {r["id"] for group in rel.values() for r in group})
    for group in rel.values():
        for r in group:
            r.update(counts[r["id"]])
    return {**me, **counts[pid], **rel, "names": {x: who(x)["title"] for x in
                                   {c["with"] for c in rel["children"] if c["with"]}
                                   | {v for s in rel["siblings"] for v in s["via"]}}}


def in_passage(db: sqlite3.Connection, refs) -> list[dict]:
    """The people named in a list of st.bible.Ref, in the order they first appear, each with
    the verses there as (chapter, verse)."""
    order = {name: i + 1 for i, (name, _) in enumerate(BOOKS)}
    db.row_factory = sqlite3.Row
    seen: dict[str, dict] = {}
    for r in refs:
        for ch in range(r.ch1, r.ch2 + 1):
            lo = r.v1 if ch == r.ch1 and r.v1 else 0
            hi = r.v2 if ch == r.ch2 and r.v2 else 999
            if r.v1 and not r.v2 and r.ch1 == r.ch2:
                hi = r.v1
            sql = ("SELECT p.*, v.verse FROM person_verses v JOIN people p ON p.id = v.person_id "
                   "WHERE v.book_ord=? AND v.chapter=? AND v.verse BETWEEN ? AND ? ORDER BY v.verse")
            for row in db.execute(sql, (order[r.book], ch, lo, hi)):
                p = seen.setdefault(row["id"], {**_person(row), "here": []})
                p["here"].append((ch, row["verse"]))
    return list(seen.values())


def verses_of(db: sqlite3.Connection, pid: str) -> list[tuple[int, int, int]]:
    """Every verse naming the person, as (book number, chapter, verse), in order."""
    sql = "SELECT book_ord, chapter, verse FROM person_verses WHERE person_id=? ORDER BY book_ord, chapter, verse"
    return [(r[0], r[1], r[2]) for r in db.execute(sql, (pid,))]


def namesakes(db: sqlite3.Connection, p: dict) -> int:
    """How many others go by the person's name (ten Josephs: 9 for each)."""
    sql = "SELECT count(*) FROM people WHERE lower(name)=lower(?) AND id<>?"
    return db.execute(sql, (p["name"], p["id"])).fetchone()[0]


def _other_names(p: dict) -> list[str]:
    """The person's other names, each once whatever its case ('Master', 'master': Master)."""
    seen = {p["name"].lower()}
    out = []
    for a in (x.strip() for x in p["aka"].split(",")):
        if a and a.lower() not in seen:
            seen.add(a.lower())
            out.append(a)
    return out


def page(db: sqlite3.Connection, pid: str, version: str = "kjv") -> dict | None:
    """Everything a person's page shows: who they are and their other names; the dictionaries'
    entries under their name (every one: with `namesakes`, one may be about another person of the
    name), Hitchcock's meaning of the name apart; whether they have family to show; the located
    places named in the same verses (st.index.places.named_with_person); and their verses
    (st.index.verselist), only counted for God, Jesus and the Holy Spirit."""
    me = get(db, pid)
    if not me:
        return None
    divine = DIVINE.get(pid)
    titles = divine[1] if divine else [me["name"], me["title"].split(" (")[0]]
    entries = Q.dictionary_entries(db, titles)
    fam = family(db, pid) or {}
    return {
        **me,
        "title": divine[0] if divine else me["title"],
        "aka": _other_names(me),
        "divine": bool(divine),
        "namesakes": 0 if divine else namesakes(db, me),
        "dictionary": [{k: e[k] for k in ("id", "work_id", "name", "title")}
                       for e in entries if e["work_id"] != Q.NAME_MEANINGS],
        "meanings": [{k: e[k] for k in ("id", "title", "text")} for e in entries if e["work_id"] == Q.NAME_MEANINGS],
        "family": any(fam.get(k) for k in ("parents", "spouses", "children", "siblings")),
        "places": places.named_with_person(db, pid),
        "verse_list": verselist.listing(db, verses_of(db, pid), version, listed=not divine),
        "credit": CREDIT,
        "places_credit": places.CREDIT,
    }
