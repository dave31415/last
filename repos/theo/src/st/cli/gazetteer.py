"""The places and people the Bible names, and the events of the Bible and church history:
places, place, people, person, events, event."""

from __future__ import annotations


import typer

from st.bible import parse, versions
from st.index import events as event_index
from st.index import people as people_index
from st.index import places as place_index
from st.cli.app import _db, app


def _where(p: dict) -> str:
    if p["lon"] is None:
        return "not located"
    c = place_index.certainty(p["score"])
    site = f" at {p['site']}" if p["site"] and p["site"] != p["name"] else ""
    return f"{c}{site} ({p['lat']:.3f}, {p['lon']:.3f})"


@app.command()
def places(ctx: typer.Context, ref: str = typer.Argument(..., help='e.g. "Isaiah 10", "Acts 16:6-12"')):
    """Places named in a passage, with where each is thought to be and how certain that is
    (OpenBible.info). Use the IDs with `st place`, or in a ```map block in an answer."""
    try:
        refs = parse(ref)
    except ValueError as e:
        raise SystemExit(str(e))
    rows = place_index.for_refs(_db(ctx), refs)
    if not rows:
        typer.echo(f"No places are named in {ref}.")
        return
    for p in rows:
        vs = ", ".join(f"{c}:{v}" for c, v in p["here"][:6]) + (" …" if len(p["here"]) > 6 else "")
        typer.echo(f"- `{p['id']}` {p['name']} ({p['kind']}) — {_where(p)} · v. {vs}")
    typer.echo(f"\n{place_index.CREDIT}")


PAGE_HELP = "Everything its page in Theo shows: the people or places named alongside, the verses in full"
VERSION_HELP = "The Bible the page's verses are quoted from"


def _version(v: str) -> str:
    if v not in {x for x, *_ in versions()}:
        raise SystemExit(f"Unknown version {v!r}; choose from {', '.join(x for x, *_ in versions())}")
    return v


def _verses(vl: dict) -> None:
    """A page's Verses: every verse by book, runs joined, and the first few in full."""
    if not vl["listed"]:
        return
    typer.echo("\nVerses:")
    for g in vl["groups"]:
        typer.echo(f"- {g['book']} {'; '.join(g['refs'])}")
    if vl["shown"]:
        more = vl["count"] - len(vl["shown"])
        typer.echo(f"\nThe first {len(vl['shown'])} in full:" if more else "\nIn full:")
        for v in vl["shown"]:
            typer.echo(f"- {v['ref']}: {v['text'] or '(not in this Bible)'}")


def _page_events(found: list[dict]) -> None:
    """A page's Events (st.index.events), each with its ID for a ```timeline block."""
    if found:
        typer.echo("\nEvents (`st event ID`):")
        for e in found:
            typer.echo(f"- `{e['id']}` {e['title']} — {e['date']}")


def _place_page(db, place_id: str, version: str) -> None:
    p = place_index.page(db, place_id, version)
    assert p is not None
    typer.echo(f"# {p['name']} (`{p['id']}`, {p['kind']})\n")
    typer.echo(f"Location: {_where(p)}" + (f", to about {p['precision_m']:,} m" if p["precision_m"] else ""))
    for a in p["alternatives"]:
        typer.echo(f"- also proposed: {a['site']} ({a['certainty']}; {a['lat']:.3f}, {a['lon']:.3f})")
    vl = p["verse_list"]
    typer.echo(f"Named in {vl['count']} verse{'s' if vl['count'] != 1 else ''}" + (f", {vl['span']}" if vl["span"] else ""))
    for m in p["meanings"]:
        typer.echo(f"Hitchcock's meaning of the name (1869): \u201c{m['text']}\u201d")
    if p["dictionary"]:
        typer.echo("\nDictionaries: " + "; ".join(f"{d['name']} `{d['id']}`" for d in p["dictionary"]))
    if p["people"]:
        typer.echo("\nPeople named here (in the same verses: not a claim that they were there):")
        for x in p["people"]:
            typer.echo(f"- `{x['id']}` {x['title']}, {x['together']} verse{'s' if x['together'] != 1 else ''}")
    there = event_index.of_place(db, place_id)
    _page_events(there)
    _verses(vl)
    typer.echo(f"\n{place_index.CREDIT}" + (f"\n{people_index.CREDIT}" if p["people"] else "")
               + (f"\n{event_index.CREDIT}" if there else ""))


@app.command()
def place(ctx: typer.Context, name: str = typer.Argument(..., help="A place ID from `st places`, or a name: 'Bethel'"),
          page: bool = typer.Option(False, "--page", help=PAGE_HELP),
          version: str = typer.Option("kjv", "--version", "-v", help=VERSION_HELP)):
    """One place: where it is thought to be, the other proposals, the verses that name it and
    its entries in the Bible dictionaries."""
    db = _db(ctx)
    p = place_index.get(db, name)
    if not p:
        found = place_index.search(db, name)
        if len(found) != 1 and not (found and found[0]["name"].lower() == name.lower()
                                    and (len(found) == 1 or found[1]["name"].lower() != name.lower())):
            if not found:
                raise SystemExit(f"No place called {name!r}.")
            typer.echo(f"Several places match {name!r}:")
            for f in found:
                typer.echo(f"- `{f['id']}` {f['name']} ({f['kind']}, {f['verses']} verses) — {_where(f)}")
            return
        p = place_index.get(db, found[0]["id"])
    assert p is not None
    if page:
        _place_page(db, p["id"], _version(version))
        return
    typer.echo(f"# {p['name']} (`{p['id']}`, {p['kind']})\n")
    typer.echo(f"Location: {_where(p)}" + (f", to about {p['precision_m']:,} m" if p["precision_m"] else ""))
    for a in p["alternatives"]:
        typer.echo(f"- also proposed: {a['site']} ({place_index.certainty(a['score'])}; {a['lat']:.3f}, {a['lon']:.3f})")
    refs = [place_index.ref_text(*r) for r in p["refs"]]
    typer.echo(f"\nNamed in {len(refs)} verse{'s' if len(refs) != 1 else ''}: " + "; ".join(refs[:40])
               + (f"; … ({len(refs) - 40} more)" if len(refs) > 40 else ""))
    if p["dictionary"]:
        typer.echo("\nDictionary entries: " + ", ".join(f"`{d['id']}`" for d in p["dictionary"]))
    typer.echo(f"\n{place_index.CREDIT}")


def _who(p: dict) -> str:
    aka = [a.strip() for a in p["aka"].split(",") if a.strip()][:4]
    return f"`{p['id']}` {p['title']}" + (f" (also {', '.join(aka)})" if aka else "") + f", {p['verses']} verses"


@app.command()
def people(ctx: typer.Context, ref: str = typer.Argument(..., help='e.g. "Genesis 25", "Matt 1:1-16"')):
    """People named in a passage (Theographic). Use the IDs with `st person`, or in a ```family
    block in an answer."""
    try:
        refs = parse(ref)
    except ValueError as e:
        raise SystemExit(str(e))
    rows = people_index.in_passage(_db(ctx), refs)
    if not rows:
        typer.echo(f"No people are named in {ref}.")
        return
    for p in rows:
        vs = ", ".join(f"{c}:{v}" for c, v in p["here"][:6]) + (" …" if len(p["here"]) > 6 else "")
        typer.echo(f"- {_who(p)} · v. {vs}")
    typer.echo(f"\n{people_index.CREDIT}")


def _person_page(db, pid: str, version: str) -> None:
    p = people_index.page(db, pid, version)
    assert p is not None
    typer.echo(f"# {p['title']} (`{p['id']}`)\n")
    if p["aka"]:
        typer.echo(f"Also called: {', '.join(p['aka'])}")
    vl = p["verse_list"]
    typer.echo(f"Named in {vl['count']:,} verse{'s' if vl['count'] != 1 else ''}" + (f", {vl['span']}" if vl["span"] else ""))
    for m in p["meanings"]:
        typer.echo(f"Hitchcock's meaning of the name (1869): {m['title']}, \u201c{m['text']}\u201d")
    if p["dictionary"]:
        typer.echo("\nDictionaries: " + "; ".join(f"{d['name']} `{d['id']}`" for d in p["dictionary"]))
        if p["namesakes"]:
            n = p["namesakes"]
            typer.echo(f"({n} other{'s' if n != 1 else ''} called {p['name']}: an entry may be about "
                       f"{'one of them' if n != 1 else 'the other'}.)")
    if p["family"]:
        typer.echo(f"\nFamily: `st person {p['id']}`")
    if p["places"]:
        him, he = {"Male": ("him", "he was"), "Female": ("her", "she was")}.get(p["gender"], ("them", "they were"))
        typer.echo(f"\nPlaces named alongside {him} (in the same verses: not a claim that {he} there):")
        for x in p["places"]:
            typer.echo(f"- `{x['id']}` {x['name']}, {x['together']} verse{'s' if x['together'] != 1 else ''}")
    _page_events(event_index.of_person(db, pid))
    _verses(vl)
    typer.echo(f"\n{people_index.CREDIT}" + (f"\n{place_index.CREDIT}" if p["places"] else ""))


def _find_person(db, name: str) -> dict | None:
    """The person with this ID, or the one person who goes by the name; else the choices are
    listed (most named first) and None returned."""
    p = people_index.get(db, name)
    if p:
        return p
    want = name.strip().lower()
    found = [x for x in people_index.search(db, name, 20) if want in people_index.names_of(x)] or people_index.search(db, name)
    found.sort(key=lambda x: -x["verses"])
    if not found:
        raise SystemExit(f"No person called {name!r}.")
    if len(found) > 1:
        typer.echo(f"Several people match {name!r} (most named first):")
        for f in found:
            typer.echo(f"- {_who(f)}")
        return None
    return found[0]


@app.command()
def person(ctx: typer.Context, name: str = typer.Argument(..., help="A person ID from `st people`, or a name: 'Abraham'"),
           page: bool = typer.Option(False, "--page", help=PAGE_HELP),
           version: str = typer.Option("kjv", "--version", "-v", help=VERSION_HELP)):
    """One person and their family: parents, spouses, children (by their mother or father),
    siblings full and half, each link with the verses for it and any note on a disputed reading."""
    db = _db(ctx)
    p = _find_person(db, name)
    if not p:
        return
    if page:
        _person_page(db, p["id"], _version(version))
        return
    fam = people_index.family(db, p["id"])
    assert fam is not None
    f = fam
    typer.echo(f"# {_who(f)}\n")

    def line(r: dict, extra: str = "") -> str:
        ev = r["link"]
        refs = "; ".join(ev["refs"][:4])
        src = (f" — {refs}" if ev["given"] else f" — both named in {refs}") if refs else ""
        return f"- `{r['id']}` {r['title']}{extra}{src}" + (f"\n  Note: {ev['note']}" if ev["note"] else "")

    for key, label in (("parents", "Parents"), ("spouses", "Spouses")):
        if f[key]:
            typer.echo(f"{label}:\n" + "\n".join(line(r) for r in f[key]))
    if f["children"]:
        typer.echo("Children:\n" + "\n".join(
            line(r, f" (by {f['names'][r['with']]})" if r["with"] else "") for r in f["children"]))
    if f["siblings"]:
        kind = {True: " (half)", False: " (full)", None: ""}
        typer.echo("Siblings:\n" + "\n".join(
            line(r, kind[r["half"]] + (f" (through {', '.join(f['names'][v] for v in r['via'])})"
                                       if r["via"] and not r["link"]["refs"] else ""))
            for r in f["siblings"]))
    typer.echo(f"\n{people_index.CREDIT}")


# ---- events, for timelines (st.index.events) -----------------------------------------------------

EVENTS_SHOWN = 60       # events `st events` lists; beyond it, the minor ones are left out


def _when(e: dict) -> str:
    """'c. 1491 BC (disputed: 1491 BC, Ussher and Jones; c. 1446 BC, early date; …)'."""
    if not e["proposals"]:
        return e["date"]
    props = "; ".join(f"{event_index.year_text(p['year'], p['about'], 0 < p['year'] < 1000)}, {p['label']}"
                      for p in e["proposals"])
    return f"{e['date']} (disputed: {props})"


def _kind(kind: str | None) -> str | None:
    if kind and kind not in event_index.KINDS:
        raise SystemExit(f"Unknown kind {kind!r}; choose from {', '.join(event_index.KINDS)}")
    return kind


def _credits(found: list[dict]) -> str:
    kinds = {e["kind"] if e["kind"] != "period" else e.get("period_of", "bible") for e in found}
    return "\n".join(c for k, c in (("bible", event_index.CREDIT), ("church", event_index.CHURCH_CREDIT)) if k in kinds)


@app.command()
def events(ctx: typer.Context,
           query: str = typer.Argument(..., help='A passage ("1 Kings 12"), a person or place (ID or name), a '
                                                 'title ("council"), or years: -1050..-580, 1500..1650, "1050 BC..580 BC"'),
           kind: str = typer.Option(None, "--kind", "-k", help="bible, church or period")):
    """The events a passage, person, place, title or range of years covers, in date order, with
    their IDs for a ```timeline block, and the periods they fall in. Biblical events are
    Theographic's, dated by Ussher and Jones's chronology; church history is Theo's own list."""
    db = _db(ctx)
    want = _kind(kind)
    if not event_index.has_events(db):
        raise SystemExit("This index has no events yet. Run: st index")
    what, found = event_index.lookup(db, query, want)
    if not found:
        typer.echo(f"No events found for {what}.")
        return
    left_out = 0
    if len(found) > EVENTS_SHOWN:
        keep = {e["id"] for e in sorted(found, key=lambda e: (-e["weight"], e["seq"]))[:EVENTS_SHOWN]}
        left_out = len(found) - len(keep)
        found = [e for e in found if e["id"] in keep]
    typer.echo(f"Events for {what}:\n")
    for e in found:
        typer.echo(f"- `{e['id']}` {e['title']} — {_when(e)}")
    if left_out:
        typer.echo(f"\n({left_out} minor events left out: births, deaths and parts of larger events. "
                   "Narrow the range, or give a passage or person, to see them.)")
    dated = [e for e in found if e["year"] is not None]
    if dated and want != "period":                  # the periods the events begin in
        spans = [p for p in event_index.periods(db, min(e["year"] for e in dated), max(e["year"] for e in dated))
                 if any(p["year"] <= e["year"] <= p["end_year"] for e in dated)]
        if spans:
            typer.echo("\nPeriods: " + "; ".join(f"`{p['id']}` {p['title']} ({p['date']})" for p in spans))
    if any(e["kind"] == "bible" for e in found):
        typer.echo(f"\n{event_index.CHRONOLOGY}")
    typer.echo(f"\n{_credits(found)}")


@app.command()
def event(ctx: typer.Context, eid: str = typer.Argument(..., help="An event ID from `st events`")):
    """One event in full: its date and how certain it is (each proposal, where scholars differ),
    its verses, people and places, and for church history its sources in the library."""
    db = _db(ctx)
    if not event_index.has_events(db):
        raise SystemExit("This index has no events yet. Run: st index")
    found, _ = event_index.by_ids(db, [eid])
    if not found:
        like = event_index.search(db, eid, limit=10)
        if not like:
            raise SystemExit(f"No event {eid!r}.")
        typer.echo(f"No event {eid!r}. Did you mean:")
        for x in like:
            typer.echo(f"- `{x['id']}` {x['title']} — {x['date']}")
        return
    e = event_index.detail(db, found[0]["id"])
    assert e is not None
    _event_date(e)
    _event_links(e)
    if e["kind"] == "bible":
        typer.echo(f"\n{event_index.CHRONOLOGY}")
    typer.echo(f"\n{_credits([e])}")


def _event_date(e: dict) -> None:
    """An event's heading, date and proposals, and its note."""
    what = {"bible": "", "church": " (church history)", "period": " (a period)"}[e["kind"]]
    typer.echo(f"# {e['title']} (`{e['id']}`){what}\n")
    by = ", by Ussher and Jones's chronology" if e["kind"] == "bible" else ""
    typer.echo(f"Date: {e['date']}{by}")
    if e["proposals"]:
        typer.echo("Disputed; the proposals:")
        for p in e["proposals"]:
            typer.echo(f"- {event_index.proposal_text(p)}")
    if e["note"]:
        typer.echo(f"\n{e['note']}")


def _event_links(e: dict) -> None:
    """An event's verses, people, places and sources."""
    if e["verses"]:
        typer.echo(f"\nVerses ({e['verse_count']}):")
        for g in e["verses"]:
            typer.echo(f"- {g['book']} {'; '.join(g['refs'][:12])}" + (" …" if len(g["refs"]) > 12 else ""))
    if e["people"]:
        typer.echo("\nPeople: " + "; ".join(f"`{p['id']}` {p['title']}" for p in e["people"]))
    if e["places"]:
        typer.echo("\nPlaces: " + "; ".join(f"`{p['id']}` {p['name']}" for p in e["places"]))
    if e["sources"] is None:
        return
    if not e["sources"]:
        typer.echo("\nNot in the library: none of its books covers this event.")
        return
    typer.echo("\nIn the library:")
    for s in e["sources"]:
        typer.echo(f"- `{s['id']}` {s['cite']}")
