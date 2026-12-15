"""Building the library: fetch the texts, ingest them, index them, check the catalog."""

from __future__ import annotations


from pathlib import Path

import typer

from st.index.database import IndexDb
from st import catalog, licence
from st.fetch import _sha
from st.fetch import fetch as fetch_texts
from st.index import vectors as V
from st.index.build import build
from st.ingest.run import ingest as ingest_works
from st.ingest.run import registry
from st.cli.app import _settings, app


@app.command()
def fetch(force: bool = typer.Option(False, "--force", help="Download again even if present")):
    """Download the source texts listed in catalog.yaml into texts/ (checksums verified)."""
    for line in fetch_texts(force):
        typer.echo(line)


@app.command()
def ingest(ctx: typer.Context, works: list[str] = typer.Argument(None, help="Work IDs (default: all)")):
    """Extract works from texts/<category>/ into data/books/<category>/ (applies data/corrections.yaml)."""
    s = _settings(ctx)
    for line in ingest_works(s.texts, s.books_dir, works or None):
        typer.echo(line)


@app.command()
def index(ctx: typer.Context, vectors: bool = typer.Option(True, "--vectors/--no-vectors",
                                       help="Also update the local embedding vectors for hybrid search")):
    """Rebuild data/theology.db from data/books/, then the vectors (only changed chunks are re-embedded)."""
    settings = _settings(ctx)
    for wid, s in build(IndexDb(settings.index_db), settings.books_dir, settings.texts).items():
        if wid == "bibles":
            typer.echo(f"bibles: {s['verses']:,} verses")
        elif wid == "passages":
            typer.echo(f"passages: {s['rows']:,} commentary sections and sermons indexed by passage")
        elif wid == "places":
            typer.echo(f"places: {s['rows']:,} places in the Bible" if s["rows"] else
                       "places: none (st fetch downloads them)")
        elif wid == "glossary":
            typer.echo(f"glossary: {s['rows']:,} terms, every quotation found")
        elif wid == "people":
            typer.echo(f"people: {s['rows']:,} people in the Bible" if s["rows"] else
                       "people: none (st fetch downloads them)")
        elif wid == "events":
            typer.echo(f"events: {s['rows']:,} events and periods, for timelines")
        else:
            typer.echo(f"{wid}: {s['nodes']} nodes, {s['chunks']} chunks, {s['words']:,} words")
    if vectors:
        s = V.build(IndexDb(settings.index_db))
        typer.echo(f"vectors: {s['chunks']:,} chunks, {s['embedded']:,} embedded ({s['seconds']}s)")


def _entry_problems(texts: Path) -> list[str]:
    """Works the importers and catalog.yaml disagree on, or that lack a name, a shelf or a licence."""
    problems = []
    reg = registry(texts)
    for wid in reg:
        if wid not in catalog.entries():
            problems.append(f"{wid}: in the importer registry but not in catalog.yaml")
    for wid, e in catalog.entries().items():
        if wid not in reg:
            problems.append(f"{wid}: in catalog.yaml but no importer")
        if not e.display:
            problems.append(f"{wid}: missing display name")
        if e.category and e.category not in catalog.category_order():
            problems.append(f"{wid}: category {e.category!r} is on no shelf (catalog.yaml shelves:)")
    for e in [*catalog.entries().values(), *catalog.bibles()]:
        problems += [f"{e.id}: {p}" for p in licence.problems(e)]
    return problems


def _file_problems(texts: Path) -> list[str]:
    """Source files that are missing or whose checksum differs."""
    problems = []
    for f in catalog.all_files():
        if not f.under(texts).exists():
            problems.append(f"missing file: texts/{f.path}" + (" (user-supplied)" if f.user_supplied else ""))
        elif f.sha256 and _sha(f.under(texts).read_bytes()) != f.sha256:
            problems.append(f"checksum differs: texts/{f.path}")
    for e, c in catalog.collections():
        missing = sum(1 for n in c["files"] if not (texts / c["dir"] / n).exists())
        if missing:
            problems.append(f"{e.id}: {missing} of {len(c['files'])} collection files missing")
    return problems


def _catalog_problems(texts: Path) -> list[str]:
    return _entry_problems(texts) + _file_problems(texts)


@app.command("catalog")
def catalog_cmd(ctx: typer.Context, check: bool = typer.Option(False, "--check", help="Verify the catalog against the importers and files")):
    """The works and Bibles in catalog.yaml: display name, licence, files. --check finds problems."""
    if not check:
        for e in [*catalog.entries().values(), *catalog.bibles()]:
            lic = e.licence.get("status", "?") + ("" if "judges" in (e.licence.get("send_to") or []) else ", no judges")
            typer.echo(f"- **{e.id}** ({e.kind}) — {e.display} [{lic}]")
        return
    problems = _catalog_problems(_settings(ctx).texts)
    typer.echo("\n".join(problems) or f"catalog OK: {len(catalog.entries())} works, {len(catalog.bibles())} Bibles, "
                                       f"{len(catalog.all_files())} files")
    if problems:
        raise typer.Exit(1)
