"""The Bibles: verse, commentary (what is written on a passage), intros (on a whole book),
bible-search, bibles."""

from __future__ import annotations

from dataclasses import replace
from typing import Optional

import typer

from st.bible import DEFAULT, DISPLAY, LXX, book_name, lxx_psalm, parse, versions
from st.index import query as Q
from st.index.scripture import omitted
from st.cli.app import _db, _size, app


def _versions(v: Optional[str]) -> list[str]:
    ids = [x for x, *_ in versions()]
    if not v:
        return DEFAULT
    if v == "all":
        return ids
    out = [x.strip().lower() for x in v.split(",")]
    bad = [x for x in out if x not in ids]
    if bad:
        raise SystemExit(f"Unknown version(s) {bad}; choose from {', '.join(ids)}")
    return out


@app.command()
def verse(ctx: typer.Context,
          ref: str = typer.Argument(..., help='e.g. "Rom. 5:12-21", "John 3:16, 18", "Ps 23"'),
          version: Optional[str] = typer.Option(None, "--version", "-v",
                                                help="Comma-separated: kjv,asv,bsb,svv,tr,wlc or 'all' "
                                                     "(default kjv,asv,bsb)"),
          max_verses: int = typer.Option(40, "--max-verses", "-m")):
    """Look up a Bible passage in one or more public-domain versions."""
    labels = {v: lab for v, _, lab, _ in versions()}
    try:
        refs = parse(ref)
    except ValueError as e:
        raise SystemExit(str(e))
    db = _db(ctx)
    for r in refs:
        typer.echo(f"**{r}**")
        for v in _versions(version):
            note = ""
            rr = r
            if v in LXX and r.book == "Psalms":
                c1, c2 = lxx_psalm(r.ch1, r.v1), lxx_psalm(r.ch2, r.v2)
                rr = replace(r, ch1=c1, ch2=c2)
                if c1 != r.ch1:
                    note = f" *(LXX Ps {c1}; verse numbers may be offset by the title)*"
            rows = Q.verses(db, rr, v)
            gaps = omitted(db, rr, v)
            left_out = "".join(f"\n  - *The {labels[v]} leaves out {c}:{n} (the earliest manuscripts lack it). "
                               f"KJV: {t}*" for c, n, t in gaps)
            if not rows:
                typer.echo(f"- {labels[v]}: (not in this version)" if not gaps else f"- {labels[v]}:{left_out}")
                continue
            more = len(rows) > max_verses
            rows = rows[:max_verses]
            if len(rows) == 1:
                typer.echo(f"- {labels[v]}{note}: {rows[0]['text']}{left_out}")
            else:
                multi = rows[0]["chapter"] != rows[-1]["chapter"]
                body = " ".join((f"[{x['chapter']}:{x['verse']}] " if multi else f"[{x['verse']}] ") + x["text"]
                                for x in rows)
                typer.echo(f"- {labels[v]}{note}: {body}" + (" … [more verses; use -m]" if more else "") + left_out)
        typer.echo("")


@app.command()
def commentary(ctx: typer.Context,
               ref: str = typer.Argument(..., help='e.g. "Rom 8:28", "Romans 8", "1 Pet 5:7"'),
               sermons: bool = typer.Option(True, "--sermons/--no-sermons", help="Also list sermons on the text"),
               k: int = typer.Option(3, "--k", "-k", help="Most entries per work")):
    """Commentary on a passage: the commentary sections and chapters, and sermons preached on
    that text, whose passage overlaps REF. An exact lookup by reference, not a text search."""
    try:
        refs = parse(ref)
    except ValueError as e:
        raise SystemExit(str(e))
    db = _db(ctx)
    rows = Q.passage_listing(db, refs, ("commentary", "sermon") if sermons else ("commentary",))
    if not rows:
        typer.echo(f"No commentary or sermon in the library is on {ref}. "
                   f"Try `st search \"{ref}\" -c all` for passages that cite it.")
        return
    per: dict[str, int] = {}
    kind = None
    for r in rows:
        if per.get(r["work_id"], 0) >= k:
            continue
        per[r["work_id"]] = per.get(r["work_id"], 0) + 1
        if r["kind"] != kind:
            kind = r["kind"]
            typer.echo(f"\n## {'Commentaries' if kind == 'commentary' else 'Sermons on the text'}")
        typer.echo(f"- `{r['id']}` ({_size(r['words'])}) — {r['cite']} · on {r['span']}")
    hidden = len(rows) - sum(per.values())
    if hidden:
        typer.echo(f"\n[{hidden} more; use -k to show more per work]")


@app.command()
def intros(ctx: typer.Context,
           book: str = typer.Argument(..., help='A book of the Bible, e.g. "Romans", "1 Cor", "Psalms"')):
    """The library's introductions to a book of the Bible: the commentators' prefaces, Arguments
    and Introductions to it, the Bible dictionaries' entries on it, and JFB's sections of it."""
    name = book_name(book)
    if not name:
        raise SystemExit(f"Not a book of the Bible: {book!r}")
    found = Q.book_introductions(_db(ctx), name)
    typer.echo(f"# Introductions to {DISPLAY[name] if name != 'Psalms' else name}")
    for key, label in (("intros", "Commentaries"), ("dictionary", "Bible dictionaries")):
        typer.echo(f"\n## {label}")
        for r in found[key]:
            typer.echo(f"- `{r['id']}` ({_size(r['words'])}) — {r['cite']}")
        if not found[key]:
            typer.echo("(none in the library)")
    if found["sections"]:
        typer.echo(f"\n## JFB's sections ({len(found['sections'])})")
        for span, title in found["sections"]:
            typer.echo(f"- {span} · {title}")


@app.command("bible-search")
def bible_search(ctx: typer.Context,
                 query: str,
                 version: Optional[str] = typer.Option("kjv", "--version", "-v",
                                                       help="Comma-separated versions, or 'all'"),
                 k: int = typer.Option(10, "--k", "-k")):
    """Find verses by their words, e.g. to identify a quotation an author gives without a reference."""
    labels = {v: lab for v, _, lab, _ in versions()}
    rows = Q.bible_search(_db(ctx), query, _versions(version), k)
    if not rows:
        typer.echo("No matches.")
    for r in rows:
        typer.echo(f"- {DISPLAY[r['book']]} {r['chapter']}:{r['verse']} ({labels[r['version']]}): {r['text']}")


@app.command()
def bibles():
    """List the Bible versions available to `st verse`."""
    for v, _, lab, note in versions():
        typer.echo(f"- **{v}** — {lab}{' (default)' if v in DEFAULT else ''}: {note}")
