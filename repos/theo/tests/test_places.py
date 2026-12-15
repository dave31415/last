"""Places in the Bible, for maps (st.index.places): built into the index from OpenBible.info's
data (a five-place sample, cut by hand, in tests/fixtures/texts/geo/), looked up by passage and by ID."""

from fastapi.testclient import TestClient

from st.bible import parse
from st.index.database import IndexDb
from st.index import places
from st.settings import load


def test_places_are_indexed_with_their_best_location_and_alternatives():
    db = IndexDb(load().index_db).connect()
    p = places.get(db, "emmaus")
    assert p["name"] == "Emmaus" and p["site"] == "Qalunya"
    assert places.certainty(p["score"]) == "possible"           # disputed: shown as such
    assert [a["site"] for a in p["alternatives"]][:1] == ["Emmaus Nicopolis"]
    assert (42, 24, 13) in p["refs"]                             # Luke 24:13
    assert places.certainty(places.get(db, "jerusalem")["score"]) == "certain"


def test_places_named_in_a_passage():
    db = IndexDb(load().index_db).connect()
    found = places.for_refs(db, parse("Acts 16"))
    assert [p["id"] for p in found] == ["philippi"]
    assert found[0]["here"] == [(16, 12)]
    assert places.for_refs(db, parse("Acts 16:1-11")) == []
    assert places.ref_text(44, 16, 12) == "Acts 16:12"


def test_places_api():
    from tests.theo_app import app
    c = TestClient(app)
    r = c.get("/api/places", params={"ref": "Luke 24"}).json()
    assert [p["id"] for p in r["places"]] == ["emmaus"]          # (the sample keeps few verses)
    assert r["places"][0]["certainty"] == "possible" and "OpenBible.info" in r["credit"]
    d = c.get("/api/place/philippi").json()
    assert d["refs"][0] == "Acts 16:12" and d["certainty"] == "certain"
    assert c.get("/api/place/nowhere").status_code == 404
    assert c.get("/api/places", params={"ref": "Hezekiah 2"}).status_code == 400


def test_places_api_by_ids_keeps_their_order_and_reports_the_missing():
    from tests.theo_app import app
    c = TestClient(app)
    r = c.get("/api/places", params={"ids": "philippi, jerusalem,atlantis"}).json()
    assert [p["id"] for p in r["places"]] == ["philippi", "jerusalem"]
    assert r["missing"] == ["atlantis"]
    r = c.get("/api/places", params={"ids": "Emmaus", "ref": "Luke 24"}).json()
    assert [p["id"] for p in r["places"]] == ["emmaus"]          # by name; not repeated from the passage
    assert c.get("/api/places").status_code == 400
