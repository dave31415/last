"""Regenerate the fixture library in tests/fixtures/ from the real one.

    uv run python tests/fixtures/make.py

Each fixture work is a pruned copy of a real work: the subtrees listed in KEEP, their
ancestors, and each node's text cut to its first ~WORDS words (page markers kept). Only
public-domain or freely usable texts. The Bible is a few KJV chapters. The tests build an
index from these (tests/conftest.py), so they never need the real data/ or texts/.
"""

from __future__ import annotations

import json
import re
import shutil
from pathlib import Path

from st import catalog
from st.books import read_work, write_work
from st.model import PAGE_MARKER
from st.index.events import load_timeline, slug
from st.settings import load

HERE = Path(__file__).resolve().parent
WORDS = 120

KEEP = {
    "hodge": ["hodge.vol3.part3.ch17.s2"],                      # classic citation, printed pages
    "hc": ["hc.ld1", "hc.ld2"],                                 # confessional (Lord's Days)
    "creeds": ["creeds.apostles", "creeds.nicene"],             # confession shelf, unnumbered
    "wsc1647": ["wsc1647.q1", "wsc1647.q33"],                   # a public-domain alternative (to wsc)
    "calvin_romans": ["calvin_romans.x2", "calvin_romans.x4",   # a translator's preface; the Argument
                      "calvin_romans.ch8.x9"],                  # commentary sections on verses
    "henry_nt": ["henry_nt.x4.x1",                              # a book's introduction
                 "henry_nt.x4.ch8.v26-28", "henry_nt.x4.ch8.v29-30"],   # commentary by chapter
    "jfb": ["jfb.x11.x6.x1", "jfb.x11.x6.ch1.v2", "jfb.x11.x6.ch3.v22"],  # sections headed "Ro 1:1-17. …"
    "spurgeon_mtp": ["spurgeon_mtp.v3.s159"],                   # a sermon on Romans 8:28
    # Bible dictionaries: for person and place pages (Hitchcock: what a name means), a book's entry
    # (book introductions), and the glossary's (tests/fixtures/glossary.yaml), with a systematic
    "easton": ["easton.b.barnabas", "easton.p.philippi", "easton.e.ephod", "easton.t.thummim",
               "easton.r.romans_epistle_to_the"],
    "smith_dict": ["smith_dict.b.barnabas", "smith_dict.p.philippi"],
    "hitchcock": ["hitchcock.b.barnabas", "hitchcock.p.philippi"],
    "berkhof": ["berkhof.part1.d2.ch2.e", "berkhof.part1.d2.ch2.d"],
}
BIBLE = {"Genesis": [1], "Exodus": [12], "I Kings": [12], "Psalms": [23], "Malachi": [4], "Matthew": [1],
         "John": [3], "Romans": [7, 8, 9], "Revelation of John": [22], "Acts": [4, 13, 16], "Philippians": [1]}
# Events (texts/people/Theographic_Events.json): every one data/timeline.yaml names (st index
# checks them) and those with verses in these chapters; their places are added to texts/geo/.
EVENT_CHAPTERS = {"02012", "11012"}       # whose events' places are added (the Exodus, 1 Kings 12)
EVENT_FIELDS = ("title", "eventID", "startDate", "duration", "verses", "participants", "locations",
                "partOf", "notes", "sortKey")
# People (texts/people/): Abraham's family, and everyone data/genealogy.yaml names (st index checks
# them), with only the family links among them and their verses in these chapters (BBCCC).
PEOPLE = {"terah_2841", "abraham_58", "sarah_2473", "hagar_1348", "keturah_1782", "isaac_616",
          "ishmael_630", "haran_1407", "nahor_2143", "medan_1978", "midian_2075", "rebekah_2401",
          "israel_682", "esau_1216", "jacob_683", "joseph_1715", "mary_1938", "heli_1484",
          "jesus_905", "james_719", "joses_1721", "simon_2747", "jude_1756", "joseph_1710",
          "barnabas_1722", "paul_2479", "timotheus_2863",       # Barnabas's page; those named at Philippi
          "moses_2108", "aaron_1",                              # the Exodus (st event)
          "god_1324", "adam_78", "eve_1231", "holy_spirit_7400"}  # names dropped; God not a parent
PEOPLE_CHAPTERS = {"01011", "01016", "01020", "01021", "01025", "40001", "40013",
                   "44004", "44013", "44016", "50001", "02012", "11012"}
PEOPLE_FIELDS = ("personLookup", "displayTitle", "name", "alsoCalled", "gender", "verses", "father",
                 "mother", "partners", "siblings", "halfSiblingsSameFather", "halfSiblingsSameMother")


def trim(text: str) -> str:
    out, n = [], 0
    for p in re.split(r"\n\s*\n", text):
        if PAGE_MARKER.fullmatch(p.strip()):
            out.append(p.strip())
            continue
        if n >= WORDS:
            break
        words = p.split()
        out.append(" ".join(words[: WORDS - n]))
        n += len(words)
    return "\n\n".join(out)


def prune(node, roots: list[str]) -> bool:
    """Keep `node` if it is inside one of `roots` or above one; trim what is kept."""
    inside = any(node.id == r or node.id.startswith(r + ".") for r in roots)
    above = any(r.startswith(node.id + ".") for r in roots)
    if not (inside or above):
        return False
    node.children = [c for c in node.children if prune(c, roots)]
    node.text = trim(node.text)
    return True


def timeline_names() -> tuple[set[str], set[str], set[str], dict[str, list[str]]]:
    """What data/timeline.yaml names: Theographic's events, people, places, and source nodes by work."""
    tl = load_timeline()
    named = set(tl["weights"]) | set(tl["dates"]) | set(tl["disputed"]) | {p["event"] for p in tl["periods"] if p.get("event")}
    hand = tl["bible"] + tl["church"]
    sources: dict[str, list[str]] = {}
    for e in hand:
        for s in e.get("sources") or []:
            sources.setdefault(s.split(".")[0], []).append(s)
    return (named, {p for e in hand for p in e.get("people") or []},
            {p for e in hand for p in e.get("places") or []}, sources)


def main() -> None:
    settings = load()                      # the real library, which the fixtures are cut from
    books = HERE / "books"
    _, _, _, sources = timeline_names()
    for wid in KEEP:                       # the church-history sources in the kept works (st index checks them)
        KEEP[wid] = list(dict.fromkeys(KEEP[wid] + sources.get(wid, [])))
    shutil.rmtree(books, ignore_errors=True)
    for wid, roots in KEEP.items():
        work = read_work(wid, settings.books_dir)
        work.root.children = [c for c in work.root.children if prune(c, roots)]
        write_work(work, books)
    src = json.loads((settings.texts / catalog.bible_file("kjv")).read_text())
    bible = {"translation": src.get("translation", "KJV"), "books": []}
    for b in src["books"]:
        if b["name"] in BIBLE:
            bible["books"].append({"name": b["name"], "chapters": [
                c for c in b["chapters"] if c["chapter"] in BIBLE[b["name"]]]})
    out = HERE / "texts" / catalog.bible_file("kjv")
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(bible, ensure_ascii=False, indent=0))
    people(settings.texts)
    events(settings.texts)


def people(texts: Path) -> None:
    src = texts / "people"
    records = json.loads((src / "Theographic_People.json").read_text())
    wanted = PEOPLE | timeline_names()[1]
    keep = {r["id"] for r in records if r["fields"]["personLookup"] in wanted}
    verses = [v for v in json.loads((src / "Theographic_Verses.json").read_text())
              if str(v["fields"].get("verseID", ""))[:5] in PEOPLE_CHAPTERS]
    vids = {v["id"] for v in verses}
    out = []
    for r in records:
        if r["id"] in keep:
            f = {k: r["fields"][k] for k in PEOPLE_FIELDS if k in r["fields"]}
            for k in PEOPLE_FIELDS[5:]:
                if k in f:
                    f[k] = [x for x in f[k] if x in (vids if k == "verses" else keep)]
            out.append({"id": r["id"], "fields": f})
    dest = HERE / "texts" / "people"
    dest.mkdir(parents=True, exist_ok=True)
    (dest / "Theographic_People.json").write_text(json.dumps(out, ensure_ascii=False, indent=0))
    (dest / "Theographic_Verses.json").write_text(json.dumps(
        [{"id": v["id"], "fields": {"verseID": v["fields"]["verseID"]}} for v in verses], indent=0))


def events(texts: Path) -> None:
    """The events data/timeline.yaml names and those in PEOPLE_CHAPTERS, with only the verses,
    people and places the fixtures have; Theographic's places for them; and those places (and the
    ones data/timeline.yaml names) added to texts/geo/."""
    src, dest = texts / "people", HERE / "texts" / "people"
    named, _, places_named, _ = timeline_names()
    vids = {v["id"] for v in json.loads((dest / "Theographic_Verses.json").read_text())}
    persons = {r["id"] for r in json.loads((dest / "Theographic_People.json").read_text())}
    all_verses = {v["id"]: str(v["fields"].get("verseID", "")) for v in json.loads((src / "Theographic_Verses.json").read_text())}
    out, locations = [], set()
    for r in json.loads((src / "Theographic_Events.json").read_text()):
        f = r["fields"]
        if slug(f["title"]) not in named and not any(all_verses.get(v, "")[:5] in PEOPLE_CHAPTERS for v in f.get("verses", [])):
            continue
        g = {k: f[k] for k in EVENT_FIELDS if k in f}
        g["verses"] = [v for v in g.get("verses", []) if v in vids]
        g["participants"] = [p for p in g.get("participants", []) if p in persons]
        if slug(f["title"]) in named or any(all_verses.get(v, "")[:5] in EVENT_CHAPTERS for v in f.get("verses", [])):
            locations |= set(g.get("locations", []))     # mapped to OpenBible's places
        out.append({"id": r["id"], "fields": g})
    (dest / "Theographic_Events.json").write_text(json.dumps(out, ensure_ascii=False, indent=0))
    theirs = [p for p in json.loads((src / "Theographic_Places.json").read_text()) if p["id"] in locations]
    (dest / "Theographic_Places.json").write_text(json.dumps(
        [{"id": p["id"], "fields": {k: p["fields"][k] for k in ("displayTitle", "openBibleUri") if k in p["fields"]}}
         for p in theirs], ensure_ascii=False, indent=0))
    ob = {(p["fields"].get("openBibleUri") or "").rsplit("/", 1)[-1] for p in theirs}
    geo(texts, ob, places_named)


def geo(texts: Path, ids: set[str], slugs: set[str]) -> None:
    """Add these OpenBible places (by ID or slug) and their modern sites to texts/geo/, keeping
    those already there."""
    dest = HERE / "texts" / "geo"
    files = ("OpenBible_Ancient-Places.jsonl", "OpenBible_Modern-Locations.jsonl")
    have = [[json.loads(x) for x in (dest / f).read_text().splitlines() if x.strip()] for f in files]
    known = {a["id"] for a in have[0]}
    sites = {m["id"] for m in have[1]}
    add = [a for a in map(json.loads, (texts / "geo" / files[0]).open()) if (a["id"] in ids or a["url_slug"] in slugs)
           and a["id"] not in known]
    wanted = {s.get("modern_id") for a in add for s in (json.loads(a["extra"]) if isinstance(a.get("extra"), str)
                                                       else a.get("extra") or {}).get("associations", [])}
    new_sites = [{"id": m["id"], "friendly_id": m.get("friendly_id"), "lonlat": m.get("lonlat"),
                  "precision": {"meters": (m.get("precision") or {}).get("meters")}}
                 for m in map(json.loads, (texts / "geo" / files[1]).open()) if m["id"] in wanted and m["id"] not in sites]
    for a in add:                          # only what st.index.places reads: the site links and verses here
        extra = json.loads(a["extra"]) if isinstance(a.get("extra"), str) else a.get("extra") or {}
        a["extra"] = json.dumps({"associations": [{k: s[k] for k in ("modern_id", "name", "score") if k in s}
                                                  for s in extra.get("associations", [])]})
        a["verses"] = [v for v in a.get("verses", []) if str(v.get("sort", ""))[:5] in EVENT_CHAPTERS]
        for k in set(a) - {"id", "friendly_id", "url_slug", "types", "verses", "extra"}:
            del a[k]
    for f, rows, extra in zip(files, have, (add, new_sites)):
        (dest / f).write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows + extra))


if __name__ == "__main__":
    main()
