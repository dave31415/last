"""The library: works by shelf, passages for the side panel, the Bible reader, and what the
library has on a Bible passage."""

from __future__ import annotations

import sqlite3

from fastapi import APIRouter, Depends, HTTPException, Query

from st import catalog
from st.index.database import IndexDb
from st.bible import BOOKS, DISPLAY, book_names, parse, resolve, versions
from st.errors import NotFound, NotReady
from st.index import events, glossary, people, places
from st.index import query as Q
from st.index.scripture import chapter, outline
from st.render import node_markdown
from theo import search as library_search
from theo.scripture import lookup
from theo.accounts import User
from theo.reader.prefs import shelf_prompts
from theo.routes.auth import app_db, app_index_db, app_state, current_user, hidden_for
from theo.state import AppState
from theo.store import AppDb

router = APIRouter(dependencies=[Depends(current_user)])


@router.get("/api/shelves")
def shelves():
    return [{"id": k, "name": v} for k, v in shelf_prompts().items()]


@router.get("/api/bible/books")
def bible_books():
    """Every name and abbreviation st.bible accepts, normalized ("1 cor", "romans"). The client
    links references written with any of them; the server parses on click."""
    return book_names()


@router.get("/api/bible/outline")
def bible_outline(version: str = "kjv", index_db: IndexDb = Depends(app_index_db)):
    """The books, chapters and verse counts of a Bible, for the reader's pickers (st.index.scripture.outline)."""
    try:
        return outline(index_db.connect(), version)
    except ValueError as e:
        raise HTTPException(400, str(e))
    except NotReady as e:
        raise HTTPException(503, str(e))


@router.get("/api/bible/find")
async def bible_find(q: str, version: str = "kjv", user: User = Depends(current_user),
                     state: AppState = Depends(app_state), app: AppDb = Depends(app_db),
                     index_db: IndexDb = Depends(app_index_db)):
    """What was typed into the reader's box, read forgivingly: as a reference, with its spacing
    or the book's spelling repaired (st.bible.resolve), or else as a description of a passage,
    asked of a small model (theo.scripture.lookup) and checked here. {"ref", "how": "exact" | "corrected" |
    "described"}; 404 when no passage is found."""
    text = " ".join(q.split())[:200]
    if not text:
        raise HTTPException(400, "Type a reference, such as John 3:16")
    found = resolve(text)
    if found:
        return {"ref": found[0], "how": "corrected" if found[1] else "exact"}
    if not lookup.allowed(app, state.lookups_used, user.id or 0):
        raise HTTPException(429, "That's as many passages as can be looked up by description today. "
                                 "References such as John 3:16 still work.")
    ref = await lookup.suggest(state.proxy, text, user_id=user.id or None)
    checked = resolve(ref) if ref else None
    if checked:
        try:
            chapter(index_db.connect(), checked[0], version)        # the passage exists in this Bible
            return {"ref": checked[0], "how": "described"}
        except (ValueError, NotFound, NotReady):
            pass
    raise HTTPException(404, f"Couldn't find a passage for \u201c{text}\u201d. Try a reference such as John 3:16.")


@router.get("/api/bible")
def bible(ref: str, version: str = "kjv", index_db: IndexDb = Depends(app_index_db)):
    """The chapter `ref` starts in, for the Bible reader (st.index.scripture.chapter)."""
    try:
        return chapter(index_db.connect(), ref, version)
    except ValueError as e:
        raise HTTPException(400, str(e))
    except NotFound as e:
        raise HTTPException(404, str(e))
    except NotReady as e:
        raise HTTPException(503, str(e))


@router.get("/api/commentary")
def commentary(ref: str, user: User = Depends(current_user), index_db: IndexDb = Depends(app_index_db)):
    """The commentary sections and chapters, and sermons, on a passage overlapping `ref`
    (st.index.passages), most specific first within each work."""
    try:
        refs = parse(ref)
    except ValueError as e:
        raise HTTPException(400, str(e))
    try:
        db = index_db.connect(hidden_for(user))
        return Q.passage_listing(db, refs)
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        return []                                  # an index built before the passages table


@router.get("/api/places")
def places_in(ref: str = "", ids: str = "", index_db: IndexDb = Depends(app_index_db)):
    """The places for a map in an answer (st.index.places): those with the given IDs
    (comma-separated, in that order), then those a passage names. `missing` lists the IDs that
    aren't places."""
    want = [i.strip() for i in ids.split(",") if i.strip()]
    if not want and not ref.strip():
        raise HTTPException(400, "Give ids or ref")
    try:
        refs = parse(ref) if ref.strip() else []
    except ValueError as e:
        raise HTTPException(400, str(e))
    try:
        db = index_db.connect()
        rows, missing = places.by_ids(db, want)
        have = {p["id"] for p in rows}
        rows += [p for p in (places.for_refs(db, refs) if refs else []) if p["id"] not in have]
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        rows, missing = [], want                   # an index built before the places table
    for p in rows:
        p["certainty"] = places.certainty(p["score"])
    return {"places": rows, "missing": missing, "credit": places.CREDIT}


@router.get("/api/people")
def people_search(q: str = "", index_db: IndexDb = Depends(app_index_db)):
    """People whose name, title or other names match (st.index.people), for the family
    explorer's search."""
    if not q.strip():
        raise HTTPException(400, "Give q")
    try:
        return {"people": people.search(index_db.connect(), q.strip(), 12), "credit": people.CREDIT}
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        return {"people": [], "credit": people.CREDIT}   # an index built before the people tables


@router.get("/api/person/{want}")
def person(want: str, index_db: IndexDb = Depends(app_index_db)):
    """One person (by ID, or by name: the most named of those who go by it) and their
    immediate family, each link with its evidence, for a family tree in an answer."""
    try:
        db = index_db.connect()
        p = people.resolve(db, want)
        f = people.family(db, p["id"]) if p else None
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        f = None
    if not f:
        raise HTTPException(404, f"No person {want!r}")
    f["credit"] = people.CREDIT
    return f


@router.get("/api/glossary")
def glossary_terms(user: User = Depends(current_user), state: AppState = Depends(app_state),
                   index_db: IndexDb = Depends(app_index_db)):
    """Every glossary term this reader can see a definition of, with its other names, whether
    answers underline it and its short definition: small enough for the client to load once
    (st.index.glossary.terms). Kept per index build and set of hidden works
    (theo.state.AppState.glossary_cache)."""
    try:
        db = index_db.connect(hidden_for(user))
        key = (Q.build_id(db), hidden_for(user))
        cache = state.glossary_cache
        if key not in cache:
            for old in [k for k in cache if k[0] != key[0]]:
                del cache[old]                          # lists from an earlier index are stale
            cache[key] = {"terms": glossary.terms(db), "groups": glossary.GROUPS}
        return cache[key]
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        return {"terms": [], "groups": glossary.GROUPS}     # an index built before the glossary


@router.get("/api/glossary/{term_id}")
def glossary_entry(term_id: str, user: User = Depends(current_user), index_db: IndexDb = Depends(app_index_db)):
    """One term: every definition this reader can see, each with its citation and node, and its
    related terms."""
    try:
        t = glossary.entry(index_db.connect(hidden_for(user)), term_id)
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        t = None
    if not t:
        raise HTTPException(404, f"No glossary term {term_id!r}")
    return t


@router.get("/api/place/{place_id}")
def place(place_id: str, user: User = Depends(current_user), index_db: IndexDb = Depends(app_index_db)):
    """One place: where it is thought to be, the other proposals, every verse naming it and its
    Bible dictionary entries."""
    try:
        p = places.get(index_db.connect(hidden_for(user)), place_id)
    except (NotReady, sqlite3.OperationalError):
        p = None
    if not p:
        raise HTTPException(404, f"No place {place_id!r}")
    p["certainty"] = places.certainty(p["score"])
    for a in p["alternatives"]:
        a["certainty"] = places.certainty(a["score"])
    p["refs"] = [places.ref_text(*r) for r in p["refs"]]
    p["credit"] = places.CREDIT
    return p


def _bible(version: str) -> str:
    if version not in {v for v, *_ in versions()}:
        raise HTTPException(400, f"Unknown Bible: {version}")
    return version


@router.get("/api/person/{person_id}/page")
def person_page(person_id: str, version: str = "kjv", user: User = Depends(current_user),
                index_db: IndexDb = Depends(app_index_db)):
    """A person's page (st.index.people.page): who they are, their dictionary entries, whether
    they have family, the places named alongside them and their verses, quoted from `version`."""
    version = _bible(version)
    try:
        db = index_db.connect(hidden_for(user))
        p = people.resolve(db, person_id)
        page = people.page(db, p["id"], version) if p else None
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        page = None                                # an index built before the people tables
    if not page:
        raise HTTPException(404, f"No person {person_id!r}")
    page["events"] = events.of_person(db, page["id"])
    page["events_credit"] = events.CREDIT
    return page


@router.get("/api/place/{place_id}/page")
def place_page(place_id: str, version: str = "kjv", user: User = Depends(current_user),
               index_db: IndexDb = Depends(app_index_db)):
    """A place's page (st.index.places.page): where it is thought to be, its dictionary entries,
    the people named in the same verses and its verses, quoted from `version`."""
    version = _bible(version)
    try:
        db = index_db.connect(hidden_for(user))
        found, _ = places.by_ids(db, [place_id])          # an ID, or a name
        page = places.page(db, found[0]["id"], version) if found else None
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        page = None
    if not page:
        raise HTTPException(404, f"No place {place_id!r}")
    page["people_credit"] = people.CREDIT
    page["events"] = events.of_place(db, page["id"])
    page["events_credit"] = events.CREDIT
    return page


@router.get("/api/events")
def events_for(ids: str = "", periods: str = "", ref: str = "", q: str = "", kind: str = "",
               from_: int | None = Query(None, alias="from"), to: int | None = None,
               index_db: IndexDb = Depends(app_index_db)):
    """The events for a timeline in an answer (st.index.events): those with the given IDs
    (comma-separated, in that order), those a passage covers, those between the years `from` and
    `to` (negative for BC), or those a search `q` finds (a title, a person or a place); and the
    periods named (or, without any, those the events begin in). `missing` lists the IDs not found."""
    want = [i.strip() for i in ids.split(",") if i.strip()]
    spans = [i.strip() for i in periods.split(",") if i.strip()]
    if not (want or spans or ref.strip() or q.strip() or (from_ is not None and to is not None)):
        raise HTTPException(400, "Give ids, periods, ref, q, or from and to")
    if kind and kind not in events.KINDS:
        raise HTTPException(400, f"Unknown kind: {kind}")
    try:
        refs = parse(ref) if ref.strip() else []
    except ValueError as e:
        raise HTTPException(400, str(e))
    try:
        db = index_db.connect()
        if not events.has_events(db):
            raise sqlite3.OperationalError("no events table")
        found, missing = events.by_ids(db, want)
        if refs:
            found += events.for_refs(db, refs, kind or None)
        if from_ is not None and to is not None:
            found += events.in_range(db, min(from_, to), max(from_, to), kind or None)
        if q.strip():
            found += events.lookup(db, q, kind or None)[1][:40]
        named, missing_spans = events.by_ids(db, spans)
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        return {"events": [], "periods": [], "missing": want + spans, "chronology": events.CHRONOLOGY,
                "credits": [events.CREDIT]}         # an index built before the events tables
    return events.timeline(db, found, named, missing + missing_spans)


@router.get("/api/event/{event_id}")
def event(event_id: str, user: User = Depends(current_user), index_db: IndexDb = Depends(app_index_db)):
    """One event in full (st.index.events.detail): its date and the proposals where scholars
    differ, its verses, people, places and, for church history, its sources in the library (those
    in works this reader doesn't see left out)."""
    try:
        db = index_db.connect(hidden_for(user))
        found, _ = events.by_ids(db, [event_id]) if events.has_events(db) else ([], [])
        e = events.detail(db, found[0]["id"]) if found else None
    except NotReady as err:
        raise HTTPException(503, str(err))
    if not e:
        raise HTTPException(404, f"No event {event_id!r}")
    e["credit"] = events.CHURCH_CREDIT if e["kind"] == "church" else events.CREDIT
    e["chronology"] = events.CHRONOLOGY if e["kind"] == "bible" else None
    return e


@router.get("/api/chapter-names")
def chapter_names(ref: str, index_db: IndexDb = Depends(app_index_db)):
    """Everyone and everywhere a passage names, in the order they first appear, for the Bible
    reader's People and places."""
    try:
        refs = parse(ref)
    except ValueError as e:
        raise HTTPException(400, str(e))
    try:
        db = index_db.connect()
        who = people.in_passage(db, refs)
        where = places.for_refs(db, refs)
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        who, where = [], []
    return {
        "people": [{"id": p["id"], "title": p["title"], "verses": p["verses"], "here": len(p["here"])} for p in who],
        "places": [{"id": p["id"], "name": p["name"], "kind": p["kind"], "located": p["lon"] is not None,
                    "here": len(p["here"])} for p in where],
        "credits": [people.CREDIT, places.CREDIT],
    }


@router.get("/api/names")
def names_search(q: str = "", index_db: IndexDb = Depends(app_index_db)):
    """People and places whose names match, for the side panel's search: each with its kind."""
    if not q.strip():
        raise HTTPException(400, "Give q")
    try:
        db = index_db.connect()
        who = people.search(db, q.strip(), 8)
        where = places.search(db, q.strip(), 6)
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        who, where = [], []
    return {"names": [{"kind": "person", "id": p["id"], "name": p["title"], "verses": p["verses"]} for p in who]
            + [{"kind": "place", "id": p["id"], "name": p["name"], "verses": p["verses"], "what": p["kind"]}
               for p in where]}


def _coverage(book_ords: list[int]) -> str:
    """[1,2,3,4,5,6,19] -> 'Genesis–Joshua, Psalm' (runs of consecutive books)."""
    names = [DISPLAY[n] for n, _ in BOOKS]
    runs: list[list[int]] = []
    out: list[str] = []
    for o in sorted(set(book_ords)):
        if runs and o == runs[-1][1] + 1:
            runs[-1][1] = o
        else:
            runs.append([o, o])
    for a, b in runs:
        out.append(names[a - 1] if a == b else f"{names[a - 1]}–{names[b - 1]}")
    return ", ".join(out).replace("Psalm", "Psalms")


@router.get("/api/library")
def library(user: User = Depends(current_user), state: AppState = Depends(app_state),
            index_db: IndexDb = Depends(app_index_db)):
    """Every work by shelf (in st's shelf order), with what a commentary covers and how many
    sermons a collection holds; and the Bibles."""
    try:
        return library_data(index_db, state.library_cache, hidden_for(user))
    except NotReady as e:
        raise HTTPException(503, str(e))


def library_data(index_db: IndexDb, cache: dict, hidden: frozenset[str]) -> dict:
    """The Sources page's data for readers who don't see `hidden`. Working it out reads through the
    node table (seconds while the index isn't in memory), and it changes only when the index is
    rebuilt, so it is kept in `cache` (theo.state.AppState.library_cache) per index build
    (meta.build_id) and per set of hidden works."""
    db = index_db.connect(hidden)
    key = (Q.build_id(db), hidden)
    if key not in cache:
        for old in [k for k in cache if k[0] != key[0]]:
            del cache[old]                              # figures from an earlier index are stale
        cache[key] = _compute_library(db)
    return cache[key]


def _compute_library(db: sqlite3.Connection) -> dict:
    stats = Q.work_stats(db)
    words, covers, sermons = stats.words, stats.covers, stats.sermons
    shelves: dict[str, dict] = {}
    for w in Q.works(db):
        cat = w["category"] or "other"
        shelf = shelves.setdefault(cat, {"id": cat, "name": catalog.category_name(cat), "works": []})
        shelf["works"].append({
            "id": w["id"], "author": w["author"], "title": w["title"], "year": w["year"],
            "tradition": w["tradition"], "words": words.get(w["id"], 0),
            "covers": _coverage(covers[w["id"]]) if w["id"] in covers else None,
            "books": sorted(set(covers.get(w["id"], []))),
            "sermons": sermons.get(w["id"]),
        })
    # an author with several works on a shelf (Calvin's 45 volumes) is one expandable entry
    for shelf in shelves.values():
        by_author: dict[str, list[dict]] = {}
        for w in shelf["works"]:
            by_author.setdefault(w["author"], []).append(w)
        shelf["groups"] = [
            {"author": a, "works": ws, "words": sum(w["words"] for w in ws),
             "covers": _coverage([b for w in ws for b in w["books"]]) if any(w["books"] for w in ws) else None}
            for a, ws in by_author.items() if a and len(ws) >= 3]       # not authorless works (creeds)
        grouped = {a for g in shelf["groups"] for a in [g["author"]]}
        shelf["works"] = [w for w in shelf["works"] if w["author"] not in grouped]
    bibles = [{"id": v, "label": label, "note": note} for v, _, label, note in versions()]
    return {"shelves": list(shelves.values()), "bibles": bibles}


@router.get("/api/search")
def search(q: str, shelf: str = "", author: str = "", work: str = "", within: str = "", k: int = 3,
           limit: int = library_search.MOST_WORKS, version: str = "kjv", text: bool = False,
           user: User = Depends(current_user), state: AppState = Depends(app_state),
           app: AppDb = Depends(app_db), index_db: IndexDb = Depends(app_index_db)):
    """The Sources page's search (theo.search): hits by meaning or, for "quoted phrases", by
    exact words; `shelf` (a top-level category, or "bible": the reader's Bible, `version`),
    `author`, `work` (more from one work) or `within` (one work or node) narrow it. A Bible
    reference alone is {"kind": "reference", "ref"} unless `text` asks to search for it. No model
    is called, and the reader's questions aren't used."""
    q = " ".join(q.split())[:300]
    if not q:
        raise HTTPException(400, "Type something to search for")
    if not library_search.allowed(state.searches_made, user.id or 0):
        raise HTTPException(429, "That's a lot of searches in a minute. Wait a moment, then try again.")
    library_search.record(app, user.id or 0)
    ref = None if text or within or work else library_search.reference(q)
    if ref:
        return {"kind": "reference", "query": q, "ref": ref}
    try:
        db = index_db.connect(hidden_for(user))
        if shelf == "bible":
            if version not in {v for v, *_ in versions()}:
                raise HTTPException(400, f"No Bible {version!r}")
            return {"kind": "bible", "query": q, "version": version} | library_search.scripture(db, q, version)
        found = library_search.library(db, q, shelf, author, work, within, k, max(1, min(limit, 60)))
    except NotReady as e:
        raise HTTPException(503, str(e))
    except sqlite3.OperationalError:
        raise HTTPException(400, "Couldn't search for that: check the quotation marks.")
    return {"kind": "library", "query": q} | found


@router.get("/api/node/{node_id}")
def node(node_id: str, chunk: int | None = None, user: User = Depends(current_user),
         index_db: IndexDb = Depends(app_index_db)):
    """A passage for the side panel; a whole work is its outline. `chunk` (a search hit's): show
    the passage there, when it is too long to show whole."""
    try:
        db = index_db.connect(hidden_for(user))
    except NotReady as e:
        raise HTTPException(503, str(e))
    try:
        n = Q.get(db, node_id)
    except NotFound:
        n = None
    if not n:
        w = Q.work(db, node_id)
        if w:                                   # a whole work: its outline, as st toc shows it
            kids = Q.children(db, node_id)
            lines = [f"- `{c['id']}` {c['heading']} ({c['total_words']:,}w)" for c in kids]
            return {"id": node_id, "heading": w["title"], "path": [{"id": node_id, "heading": w["title"]}],
                    "cite": f"{w['author']}, {w['title']} ({w['year']})", "source": w["title"],
                    "words": sum(c["total_words"] for c in kids),
                    "markdown": f"*{w['tradition']}*\n\n" + "\n".join(lines),
                    "children": [{"id": c["id"], "heading": c["heading"], "words": c["total_words"]} for c in kids]}
        raise HTTPException(404, f"No such passage: {node_id}")
    path = [{"id": r["id"], "heading": r["heading"]} for r in Q.ancestors(db, node_id)]
    w = Q.work(db, n["work_id"])
    if w and path and path[0]["id"] != w["id"]:   # the work itself, whose page lists its contents
        path.insert(0, {"id": w["id"], "heading": w["title"]})
    siblings = Q.children(db, n["parent_id"])
    i = next((k for k, s in enumerate(siblings) if s["id"] == node_id), None)
    nav = lambda s: {"id": s["id"], "heading": s["heading"]}  # noqa: E731
    children = [{"id": c["id"], "heading": c["heading"], "words": c["total_words"]}
                for c in Q.children(db, node_id)]
    return {
        "id": node_id,
        "heading": n["heading"],
        "path": path,
        "cite": Q.cite(db, node_id),
        "source": Q.source_line(db, node_id),
        "words": n["total_words"],
        "markdown": node_markdown(db, node_id, max_words=6000, header=False,
                                  at=library_search.chunk_start(db, node_id, chunk) if chunk else None),
        "children": children,
        "prev": nav(siblings[i - 1]) if i else None,
        "next": nav(siblings[i + 1]) if i is not None and i + 1 < len(siblings) else None,
    }
