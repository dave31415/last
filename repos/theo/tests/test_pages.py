"""Person and place pages (st.index.people.page, st.index.places.page): the verses grouped by
book with runs joined (st.index.verselist), what is named alongside, the dictionary entries, and
their API routes."""

from fastapi.testclient import TestClient

from st.index import people, places, verselist
from st.index.database import IndexDb
from st.settings import load


def test_runs_of_verses_are_joined_within_a_book():
    acts = [(44, 13, 1), (44, 13, 2), (44, 13, 3), (44, 14, 1)]
    assert verselist.by_book(acts) == [{"book": "Acts", "refs": ["13:1–3", "14:1"], "count": 4}]
    # the last verse of a chapter runs on into the next
    assert verselist.by_book([(44, 12, 25), (44, 13, 1)], {(44, 12): 25})[0]["refs"] == ["12:25–13:1"]
    assert verselist.by_book([(44, 12, 24), (44, 13, 1)], {(44, 12): 25})[0]["refs"] == ["12:24", "13:1"]
    assert [g["book"] for g in verselist.by_book([(19, 23, 1), (1, 1, 1)])] == ["Genesis", "Psalms"]
    assert verselist.span([(44, 4, 36), (51, 4, 10)]) == "Acts 4 – Colossians 4"
    assert verselist.span([(44, 16, 12)]) == "Acts 16"
    assert verselist.span([(44, 4, 36), (44, 13, 1)]) == "Acts 4–13"


def test_a_person_s_page():
    p = people.page(IndexDb(load().index_db).connect(), "barnabas_1722")
    assert p["meanings"][0]["text"].startswith("son of the prophet")       # Hitchcock, apart
    assert {d["name"] for d in p["dictionary"]} == {"Easton", "Smith"}
    assert [x["id"] for x in p["places"]][:2] == ["antioch-1", "cyprus"]  # named in the same verses
    vl = p["verse_list"]
    assert vl["listed"] and vl["shown"][0]["ref"] == "Acts 4:36" and "Barnabas" in vl["shown"][0]["text"]
    assert vl["groups"][0]["refs"][:2] == ["4:36", "13:1–2"]


def test_god_jesus_and_the_holy_spirit_have_counts_not_lists():
    p = people.page(IndexDb(load().index_db).connect(), "jesus_905")
    assert p["divine"] and p["verse_list"]["count"] > 0
    assert not p["verse_list"]["listed"] and p["verse_list"]["shown"] == []


def test_a_place_s_page():
    p = places.page(IndexDb(load().index_db).connect(), "philippi")
    assert {x["id"] for x in p["people"]} >= {"paul_2479", "timotheus_2863"}
    assert p["meanings"] and {d["name"] for d in p["dictionary"]} == {"Easton", "Smith"}
    assert p["verse_list"]["count"] == 4


def test_page_routes():
    from tests.theo_app import app
    c = TestClient(app)
    p = c.get("/api/person/barnabas_1722/page", params={"version": "kjv"}).json()
    assert p["title"] == "Barnabas" and p["family"] is False
    assert c.get("/api/person/Barnabas/page").json()["id"] == "barnabas_1722"   # a name works too
    assert c.get("/api/person/zaphod/page").status_code == 404
    assert c.get("/api/person/barnabas_1722/page", params={"version": "nope"}).status_code == 400
    assert c.get("/api/place/philippi/page").json()["name"] == "Philippi"
    assert c.get("/api/place/atlantis/page").status_code == 404
    n = c.get("/api/chapter-names", params={"ref": "Acts 13"}).json()
    assert "barnabas_1722" in [x["id"] for x in n["people"]] and "antioch-1" in [x["id"] for x in n["places"]]
    found = c.get("/api/names", params={"q": "Phil"}).json()["names"]
    assert {"kind": "place", "id": "philippi"}.items() <= found[-1].items()
