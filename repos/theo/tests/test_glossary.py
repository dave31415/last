"""The glossary (st.index.glossary): terms defined in the library's own words, every quotation
checked against its node when the index is built. The tests' index is built with
tests/fixtures/glossary.yaml; data/glossary.yaml itself is checked here too."""

from __future__ import annotations

import sqlite3
from pathlib import Path

import pytest
import yaml
from fastapi.testclient import TestClient

from st import catalog, licence
from st.books import read_work
from st.index import glossary
from st.index.database import IndexDb
from st.settings import ROOT, load
from tests.theo_app import app


def _db(hidden=frozenset()):
    return IndexDb(load().index_db).connect(hidden)


def _write(tmp_path: Path, terms: list[dict]) -> Path:
    p = tmp_path / "glossary.yaml"
    p.write_text(yaml.safe_dump({"terms": terms}), encoding="utf-8")
    return p


GOOD = {"id": "ephod", "term": "Ephod", "group": "bible", "defs": [
    {"node": "easton.e.ephod", "quote": "Something girt, a sacred vestment worn originally by the high priest"}]}


def test_terms_resolve_by_id_name_or_other_form():
    db = _db()
    assert glossary.resolve(db, "infralapsarianism")["term"] == "Infralapsarianism"
    assert glossary.resolve(db, "Sublapsarianism")["id"] == "infralapsarianism"
    assert glossary.resolve(db, "urim and thummim")["id"] == "urim-and-thummim"
    assert glossary.resolve(db, "nothing like it") is None


def test_an_entry_has_its_definitions_cited_and_its_related_terms():
    t = glossary.entry(_db(), "ephod")
    assert [d["node"] for d in t["defs"]] == ["easton.e.ephod", "easton.e.ephod"]
    assert t["defs"][0]["cite"] == 'Easton, Bible Dict. "Ephod"'
    assert t["related"] == [{"id": "urim-and-thummim", "term": "Urim and Thummim"}]
    assert t["group_name"] == "Bible"


def test_the_list_gives_each_term_its_short_definition_and_underline():
    terms = {t["id"]: t for t in glossary.terms(_db())}
    assert terms["infralapsarianism"]["short"]["node"] == "berkhof.part1.d2.ch2.e"
    assert terms["infralapsarianism"]["underline"] and not terms["predestination"]["underline"]
    assert terms["justification"]["short"]["cite"].startswith("Hodge, ST III")


def test_definitions_in_hidden_works_are_left_out():
    db = _db(frozenset({"easton"}))
    assert glossary.entry(db, "ephod") is None                       # no definition left
    assert "ephod" not in {t["id"] for t in glossary.terms(db)}
    assert glossary.entry(db, "infralapsarianism")["related"][0]["id"] == "supralapsarianism"


def test_a_quotation_must_be_in_its_node(tmp_path):
    copy = tmp_path / "index.db"
    copy.write_bytes(load().index_db.read_bytes())       # the build rewrites the glossary tables
    db = sqlite3.connect(copy)
    bad = {**GOOD, "defs": [{"node": "easton.e.ephod", "quote": "Something girt, a holy vestment worn by the high priest"}]}
    with pytest.raises(ValueError, match="the quotation isn't in easton.e.ephod"):
        glossary.build(db, _write(tmp_path, [bad]))
    gone = {**GOOD, "defs": [{"node": "easton.e.nothing", "quote": GOOD["defs"][0]["quote"]}]}
    with pytest.raises(ValueError, match="no node easton.e.nothing"):
        glossary.build(db, _write(tmp_path, [gone]))


def test_quotations_compare_as_st_find_does_and_may_leave_words_out():
    text = "Something *girt*, a sacred[^1] vestment\n\n<!-- p.7 -->\n\nworn “originally” by the high priest."
    assert glossary._locate(text, "something girt, a SACRED vestment") == (True, None)
    assert glossary._locate(text, 'Something girt … worn "originally" by') == (True, None)
    assert glossary._locate(text, "worn “originally” by the high priest") == (True, "7")
    assert glossary._locate(text, "worn originally … Something girt") == (False, None)


def test_the_glossary_is_checked_before_the_books(tmp_path):
    with pytest.raises(ValueError) as e:
        glossary.load(_write(tmp_path, [
            {**GOOD, "related": ["nowhere"]},
            {**GOOD, "id": "Ephod 2", "aka": ["ephod"]},
            {**GOOD, "id": "short", "term": "Short", "defs": [{"node": "easton.e.ephod", "quote": "Too short."}]},
            {**GOOD, "id": "grouped", "term": "Grouped", "group": "other", "short": "berkhof"},
        ]))
    msg = str(e.value)
    assert "related term 'nowhere'" in msg
    assert "'Ephod' is also a name of 'ephod'" in msg and "lower case words joined by hyphens" in msg
    assert "a quotation of 8–100 words" in msg
    assert "group must be one of" in msg and "short names 'berkhof'" in msg


def test_the_real_glossary():
    """data/glossary.yaml: well formed, quoting only works every reader sees, and (where the
    library is built here) every quotation in its node, as `st index` checks."""
    terms = glossary.load(ROOT / "data" / "glossary.yaml")
    assert len(terms) >= 80
    for t in terms:
        for d in t["defs"]:
            wid = d["node"].split(".")[0]
            assert licence.may_serve(wid) and not catalog.entries()[wid].alternative_to, (t["id"], wid)
    books = ROOT / "data" / "books"
    if not books.exists():
        pytest.skip("the real library isn't built here")
    works: dict = {}
    for t in terms:
        for d in t["defs"]:
            wid = d["node"].split(".")[0]
            if wid not in works:
                works[wid] = {n.id: n.text for n in _nodes(read_work(wid, books).root)}
            assert glossary._locate(works[wid][d["node"]], " ".join(d["quote"].split()))[0], (t["id"], d["node"])


def _nodes(n):
    yield n
    for c in n.children:
        yield from _nodes(c)


def test_glossary_api():
    c = TestClient(app)
    r = c.get("/api/glossary")
    assert r.status_code == 200
    terms = {t["id"]: t for t in r.json()["terms"]}
    assert terms["ephod"]["short"]["quote"].startswith("Something girt")
    assert r.json()["groups"]["latin"] == "Latin and Greek terms"
    e = c.get("/api/glossary/infralapsarianism").json()
    assert e["defs"][0]["node"] == "berkhof.part1.d2.ch2.e" and e["related"][0]["term"] == "Supralapsarianism"
    assert c.get("/api/glossary/nothing").status_code == 404
