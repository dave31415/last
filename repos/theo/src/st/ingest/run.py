"""Build every work's tree from texts/<category>/ and write it to data/books/<category>/."""

from __future__ import annotations

import importlib
import subprocess
from functools import partial

import yaml
from pathlib import Path

from st import catalog
from st.books import write_work
from st.errors import NotFound
from st.ingest import spurgeon, thml, web_essay
from st.ingest.confessional import compendium as C
from st.ingest.confessional import creeds_json
from st.ingest.confessional import westminster as W
from st.paths import ROOT

BOOKS = ["hodge", "strong", "grudem", "berkhof", "bavinck"]


def _book(texts: Path, wid: str):
    return importlib.import_module(f"st.ingest.books.{wid}").build(texts)


def _ccel(texts: Path, wid, author, title, year, tradition, category, short="", **kw):
    """A CCEL ThML book; its file comes from catalog.yaml."""
    return lambda: thml.build(thml.Spec(catalog.path(texts, wid), wid, author, title, year, tradition, category,
                              short=short, **kw))


def _creeds_json(texts: Path, wid: str):
    e = catalog.work(wid)
    return creeds_json.build(catalog.path(texts, wid), wid, e.title, e.year, e.category, e.cite.get("abbr", ""))   # type: ignore[arg-type]  # a work has a title, year and shelf


def _web_essay(texts: Path, wid: str):
    e = catalog.work(wid)
    return web_essay.build(catalog.path(texts, wid), wid, e.author, e.title, e.year, e.tradition, e.category,   # type: ignore[arg-type]
                 e.cite.get("abbr", ""), top=e.ingest.get("top", []))


def _from_catalog(texts: Path) -> dict:
    """Works whose catalog entry says how to import them (ingest: {importer: ccel, ...}), so a
    CCEL book needs only its catalog entry."""
    out = {}
    for wid, e in catalog.entries().items():
        how = e.ingest or {}
        if how.get("importer") == "creeds_json":
            out[wid] = partial(_creeds_json, texts, wid)
            continue
        if how.get("importer") == "web_essay":
            out[wid] = partial(_web_essay, texts, wid)
            continue
        if how.get("importer") != "ccel":
            continue
        out[wid] = _ccel(texts, wid, e.author, e.title, e.year, e.tradition, e.category,
                         (e.cite or {}).get("abbr", ""), levels=how.get("levels", ["Book", "Chapter", "Section"]),
                         commentary=bool(how.get("commentary")), retitle=how.get("retitle", {}),
                         skip=how.get("skip", []), split_table=how.get("split_table", {}),
                         sections=how.get("sections", ""))
    return out


def registry(texts: Path) -> dict:
    """Work ID → zero-argument builder reading from the texts folder, in the order `st ingest`
    runs them. Works with their own importers are listed here; every CCEL book comes from its
    catalog entry (_from_catalog)."""
    conf = texts / "standards" / "confessions" / "compendium"
    cat = texts / "standards" / "catechisms" / "compendium"
    order = texts / "standards" / "church_order" / "compendium"
    reg = {wid: partial(_book, texts, wid) for wid in BOOKS}
    reg |= {
        # confessions
        "wcf": partial(W.build_wcf, texts),
        "creeds": partial(C.creeds, conf),
        "belgic": partial(C.articles, conf, "belgic-confession", "belgic", "BC", "The Belgic Confession",
                          1561, "Reformed (Dutch)"),
        "dort": partial(C.dort, conf),
        "scots": partial(C.articles, conf, "scots-confession", "scots", "Scots Conf.",
                         "The Scots Confession", 1560, "Reformed (Scottish)", level="Chapter"),
        "helvetic2": partial(C.articles, conf, "second-helvetic", "helvetic2", "2nd Helv.",
                             "The Second Helvetic Confession", 1566, "Reformed (Swiss)", level="Chapter",
                             file_level="Chapter"),
        "art39": partial(C.articles, conf, "39-articles", "art39", "39 Articles,", "The Thirty-Nine Articles",
                         1571, "Anglican (Reformed)", roman=True),
        "savoy": partial(C.chapters_articles, conf, "savoy", "savoy", "Savoy", "The Savoy Declaration",
                         1658, "Reformed (Congregational)"),
        "lbcf": partial(C.chapters_articles, conf, "1689-confession", "lbcf", "LBCF",
                        "The Second London Baptist Confession (1689)", 1689, "Reformed Baptist"),
        # catechisms
        "wsc": partial(W.build_catechism, texts, "wsc"),
        "wlc": partial(W.build_catechism, texts, "wlc"),
        "hc": partial(C.heidelberg, cat),
        "cyc": partial(C.young_children, cat),
        # sermons
        "spurgeon_mtp": partial(spurgeon.build, texts),
        # church order (historical Westminster documents)
        "fog": partial(C.sections, order, "government", "fog", "Form of Govt.",
                       "The Form of Presbyterial Church-Government", 1645, first_title="Prefatory Acts"),
        "dpw": partial(C.sections, order, "directory-for-publick-worship", "dpw", "Directory",
                       "The Directory for the Publick Worship of God", 1645),
    }
    reg |= {k: v for k, v in _from_catalog(texts).items() if k not in reg}
    return reg


CORRECTIONS = ROOT / "data" / "corrections.yaml"


def _apply_catalog(work) -> None:
    """catalog.yaml is the source of truth for a work's descriptive metadata; the importer
    supplies the tree, levels and file layout."""
    e = catalog.work(work.id)
    work.author = e.author if e.author is not None else work.author
    work.title = e.title or work.title
    work.year = e.year or work.year
    work.tradition = e.tradition or work.tradition
    work.category = e.category or work.category
    work.short = e.cite.get("abbr", work.short) if e.cite.get("style") != "classic" else work.short
    work.page_note = e.page_note if e.page_note is not None else work.page_note
    work.tags = list(e.tags)


def apply_corrections(work) -> list[str]:
    """Apply data/corrections.yaml to a freshly built work; returns warnings."""
    if not CORRECTIONS.exists():
        return []
    fixes = (yaml.safe_load(CORRECTIONS.read_text()) or {}).get(work.id) or []
    nodes = {n.id: n for n in work.root.walk()}
    warn = []
    for f in fixes:
        n = nodes.get(f["node"])
        if n is None or f["find"] not in n.text:
            warn.append(f"{work.id}: correction not applied (text not found): {f['node']} {f['find']!r}")
            continue
        n.text = n.text.replace(f["find"], f["replace"])
    return warn


def ingest(texts: Path, books_dir: Path, work_ids: list[str] | None = None) -> list[str]:
    """Import these works (default: all) from the texts folder into books_dir; a line each."""
    reg = registry(texts)
    done = []
    for wid in work_ids or list(reg):
        if wid not in reg:
            raise NotFound(f"Unknown work {wid!r}; known: {', '.join(reg)}")
        try:
            work = reg[wid]()
        except (FileNotFoundError, OSError, subprocess.CalledProcessError) as e:
            done.append(f"{wid}: skipped, source file missing ({e.__class__.__name__}); see catalog.yaml")
            continue
        _apply_catalog(work)
        done += apply_corrections(work)
        write_work(work, books_dir)
        done.append(f"{wid}: {len(list(work.root.walk())) - 1} nodes, {work.root.total_words:,} words")
    return done
