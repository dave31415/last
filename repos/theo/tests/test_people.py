"""People in the Bible and their families (st.index.people): built into the index from
Theographic's data (Abraham's family and a few others, in tests/fixtures/texts/people/) with the
corrections in data/genealogy.yaml, looked up by name, by passage and as a family."""

import sqlite3

import pytest
from fastapi.testclient import TestClient

from st.bible import parse
from st.index.database import IndexDb
from st.index import people
from st.settings import load


def test_names_resolve_to_the_most_named_person_who_goes_by_them():
    db = IndexDb(load().index_db).connect()
    assert people.resolve(db, "abraham_58")["id"] == "abraham_58"
    assert people.resolve(db, "Abram")["id"] == "abraham_58"          # another name
    assert people.resolve(db, "Jacob")["id"] == "israel_682"          # the patriarch, not Joseph's grandfather
    assert people.resolve(db, "Nobody") is None
    assert {p["id"] for p in people.search(db, "Joseph")} == {"joseph_1710", "joseph_1715"}


def test_a_family_groups_children_by_their_other_parent():
    f = people.family(IndexDb(load().index_db).connect(), "abraham_58")
    assert [p["id"] for p in f["parents"]] == ["terah_2841"]
    assert {p["id"] for p in f["spouses"]} == {"sarah_2473", "hagar_1348", "keturah_1782"}
    by = {c["id"]: f["names"].get(c["with"]) for c in f["children"]}
    assert by["isaac_616"] == "Sarah" and by["ishmael_630"] == "Hagar" and by["medan_1978"] == "Keturah"


def test_ancestors_and_descendants_are_counted_once_each_through_every_generation():
    db = sqlite3.connect(":memory:")
    db.execute("CREATE TABLE person_links (kind TEXT, a TEXT, b TEXT)")
    # two brothers' children marry, so their son descends from the grandfather by both lines
    db.executemany("INSERT INTO person_links VALUES (?,?,?)", [
        ("parent", "grandfather", "x"), ("parent", "grandfather", "y"), ("parent", "x", "husband"),
        ("parent", "y", "wife"), ("parent", "husband", "son"), ("parent", "wife", "son"),
        ("spouse", "husband", "wife"), ("sibling", "x", "y")])
    assert people.lineage(db, {"grandfather", "wife", "son"}) == {
        "grandfather": {"ancestors": 0, "descendants": 5},
        "wife": {"ancestors": 2, "descendants": 1},
        "son": {"ancestors": 5, "descendants": 0}}


def test_a_family_gives_everyones_ancestors_and_descendants():
    f = people.family(IndexDb(load().index_db).connect(), "abraham_58")
    terah = f["parents"][0]
    assert f["ancestors"] == terah["ancestors"] + 1
    assert terah["descendants"] > f["descendants"] >= len(f["children"])


def test_link_evidence_is_where_both_are_named_or_the_passages_given():
    f = people.family(IndexDb(load().index_db).connect(), "abraham_58")
    isaac = next(c for c in f["children"] if c["id"] == "isaac_616")
    assert not isaac["link"]["given"] and "Genesis 21:3" in isaac["link"]["refs"]
    medan = next(c for c in f["children"] if c["id"] == "medan_1978")
    assert medan["link"]["refs"][0] == "Genesis 25:1–2"    # Abraham in v. 1, his sons by Keturah in v. 2
    assert people._together([(1, 25, 1)], [(1, 25, 2)]) == ["Genesis 25:1–2"]


def test_corrections_make_sarah_abrahams_half_sister():
    db = IndexDb(load().index_db).connect()
    f = people.family(db, "abraham_58")
    sarah = next(s for s in f["siblings"] if s["id"] == "sarah_2473")
    assert sarah["half"] is True and sarah["link"]["given"] and sarah["link"]["refs"] == ["Genesis 20:12"]
    nahor = next(s for s in f["siblings"] if s["id"] == "nahor_2143")
    assert nahor["half"] is False and nahor["via"] == ["terah_2841"]
    # her full-sibling links to Haran and Nahor are removed: she is their sister only through Terah
    s = {x["id"]: x for x in people.family(db, "sarah_2473")["siblings"]}
    assert s["haran_1407"]["half"] is None and s["haran_1407"]["link"]["refs"] == []


def test_disputed_readings_are_kept_with_a_note():
    f = people.family(IndexDb(load().index_db).connect(), "jesus_905")
    joseph = next(p for p in f["parents"] if p["id"] == "joseph_1715")
    assert "law" in joseph["link"]["note"] and "Luke 3:23" in joseph["link"]["refs"]
    james = next(s for s in f["siblings"] if s["id"] == "james_719")
    assert james["half"] is True and "cousins" in james["link"]["note"]


def test_a_correction_naming_no_one_is_an_error(tmp_path):
    bad = tmp_path / "genealogy.yaml"
    bad.write_text("links:\n  - parent: [terah_2841, nobody_1]\n    note: a typo\n")
    with pytest.raises(ValueError, match="nobody_1"):
        people.build(sqlite3.connect(":memory:"), load().texts / "people", corrections=bad)
    bad.write_text("links:\n  - cousin: [terah_2841, abraham_58]\n")
    with pytest.raises(ValueError, match="parent:"):
        people.build(sqlite3.connect(":memory:"), load().texts / "people", corrections=bad)


def test_names_that_arent_names_are_dropped(tmp_path):
    fix = tmp_path / "genealogy.yaml"
    fix.write_text("names:\n  abraham_58:\n    drop: [Abram]\n")
    db = sqlite3.connect(":memory:")
    db.row_factory = sqlite3.Row
    people.build(db, load().texts / "people", corrections=fix)
    assert "Abram" not in people.get(db, "abraham_58")["aka"]
    fix.write_text("names:\n  abraham_58:\n    drop: [Abe]\n")        # not one of his names
    with pytest.raises(ValueError, match="Abe"):
        people.build(sqlite3.connect(":memory:"), load().texts / "people", corrections=fix)
    fix.write_text("names:\n  nobody_1:\n    drop: [x]\n")
    with pytest.raises(ValueError, match="nobody_1"):
        people.build(sqlite3.connect(":memory:"), load().texts / "people", corrections=fix)


def test_people_named_in_a_passage():
    found = people.in_passage(IndexDb(load().index_db).connect(), parse("Gen 25:1-2"))
    assert [p["id"] for p in found][:2] == ["abraham_58", "keturah_1782"]
    assert found[0]["here"] == [(25, 1)]


def test_people_api():
    from tests.theo_app import app
    c = TestClient(app)
    f = c.get("/api/person/Abram").json()
    assert f["id"] == "abraham_58" and "Theographic" in f["credit"]
    assert f["names"]["sarah_2473"] == "Sarah"
    assert c.get("/api/person/nobody").status_code == 404
    assert [p["id"] for p in c.get("/api/people", params={"q": "Ishmael"}).json()["people"]] == ["ishmael_630"]
    assert c.get("/api/people").status_code == 400
