"""Events for timelines (st.index.events): Theographic's events (a few, in
tests/fixtures/texts/people/) with data/timeline.yaml's disputed dates, periods and church
history, built into the index, checked as they are built, and looked up."""

import shutil
import sqlite3

import pytest
from fastapi.testclient import TestClient

from st.bible import parse
from st.index import events
from st.index.database import IndexDb
from st.settings import load


def _db():
    return IndexDb(load().index_db).connect()


def test_years_are_historical_with_no_year_zero():
    assert events.historical(-1490) == -1491          # Theographic's astronomical year: 1491 BC
    assert events.historical(0) == -1 and events.historical(30) == 30
    assert events.date_text({"year": -1055, "end_year": -1015, "about": False}) == "1055–1015 BC"
    assert events.date_text({"year": -4, "end_year": 30, "about": False}) == "4 BC – AD 30"
    assert events.date_text({"year": 1643, "end_year": 1653, "about": False}) == "1643–1653"
    assert events.date_text({"year": 70, "end_year": None, "about": True}) == "c. AD 70"
    assert events.slug("Construction of Solomon's Temple") == "construction-of-solomons-temple"


def test_ranges_of_years_are_read_in_either_era():
    assert events.parse_years("-1050..-580") == (-1050, -580)
    assert events.parse_years("1050..580 BC") == (-1050, -580)
    assert events.parse_years("4 BC..AD 70") == (-4, 70)
    assert events.parse_years("1500 to 1650") == (1500, 1650)
    assert events.parse_years("Exodus 12") is None


def test_a_disputed_date_keeps_the_chronologys_year_and_spans_the_proposals():
    e = events.get(_db(), "exodus-from-egypt")
    assert e["year"] == -1491 and e["about"]              # Ussher and Jones, before Saul: "c."
    assert (e["lo"], e["hi"]) == (-1491, -1260)
    assert [p["label"] for p in e["proposals"]] == ["Ussher and Jones", "early date", "late date"]


def test_events_are_found_by_passage_person_place_and_years():
    db = _db()
    assert "kingdom-divided" in [e["id"] for e in events.for_refs(db, parse("1 Kings 12"))]
    assert [e["id"] for e in events.for_person(db, "moses_2108")][0] == "exodus-from-egypt"
    church = events.in_range(db, 1640, 1650, "church")
    assert {"westminster-assembly", "westminster-confession"} <= {e["id"] for e in church}
    assert all(e["kind"] == "church" for e in church)
    assert [p["id"] for p in events.periods(db, -1000, -990)] == ["united-monarchy"]
    assert events.lookup(db, "Moses")[0] == "Moses"


def test_a_church_event_cites_its_sources_and_hides_those_in_hidden_works():
    d = events.detail(_db(), "heidelberg-catechism")
    assert d["sources"] == [{"id": "hc.ld1", "cite": "HC Lord’s Day 1"}]
    hidden = IndexDb(load().index_db).connect(frozenset({"hc"}))
    assert events.detail(hidden, "heidelberg-catechism")["sources"] == []
    assert events.detail(_db(), "pca-founded")["sources"] == []          # not in the library


def _rebuild(tmp_path, text: str):
    """Build the events again, from a timeline.yaml of `text`, in a copy of the fixture index."""
    copy = tmp_path / "t.db"
    shutil.copy(load().index_db, copy)
    bad = tmp_path / "timeline.yaml"
    bad.write_text(text)
    db = sqlite3.connect(copy)
    return events.build(db, load().texts / "people", load().texts / "geo", timeline=bad)


@pytest.mark.parametrize("text, error", [
    ("church:\n- {id: x, title: X, year: 0}\n", "not 0"),
    ("church:\n- {id: x, title: X, year: 1650, end: 1640}\n", "must come after"),
    ("disputed:\n  no-such-event:\n    proposals: [{year: -1, label: a}, {year: -2, label: b}]\n", "no event"),
    ("weights: {no-such-event: 3}\n", "no event"),
    ("dates:\n  no-such-event: {year: 50}\n", "no event"),
    ("dates:\n  second-missionary-journey: {year: 50, end: 47}\n", "must come after"),
    ("church:\n- {id: x, title: X, year: 1650, sources: [hc.ld99]}\n", "no node"),
    ("church:\n- {id: x, title: X, year: 1650, sources: [nowork.x1]}\n", "no work"),
    ("bible:\n- {id: x, title: X, year: -900, people: [nobody_1]}\n", "no person"),
    ("bible:\n- {id: x, title: X, year: -900, places: [atlantis]}\n", "no place"),
    ("periods:\n- {id: x, title: X, event: no-such-event}\n", "no event"),
])
def test_data_timeline_yaml_is_checked_as_the_index_is_built(tmp_path, text, error):
    with pytest.raises(ValueError, match=error):
        _rebuild(tmp_path, text)


def test_the_real_timeline_names_only_what_exists(tmp_path):
    assert _rebuild(tmp_path, events.TIMELINE.read_text()) > 0


def test_events_api():
    from tests.theo_app import app
    c = TestClient(app)
    r = c.get("/api/events", params={"ids": "kingdom-divided,nonesuch", "periods": "divided-kingdom"}).json()
    assert [e["id"] for e in r["events"]] == ["kingdom-divided"]
    assert [p["id"] for p in r["periods"]] == ["divided-kingdom"] and r["missing"] == ["nonesuch"]
    assert "Ussher" in r["chronology"] and any("Theographic" in x for x in r["credits"])
    r = c.get("/api/events", params={"from": 1640, "to": 1650, "kind": "church"}).json()
    assert "westminster-assembly" in [e["id"] for e in r["events"]] and r["credits"] == ["Church history: Theo"]
    assert c.get("/api/events", params={"ref": "1 Kings 12"}).json()["events"]
    assert c.get("/api/events").status_code == 400
    d = c.get("/api/event/exodus-from-egypt").json()
    assert d["people"][0]["id"] == "moses_2108" and d["places"][0]["id"] == "egypt" and d["passage"] == "Exodus 12:1–51"
    assert c.get("/api/event/nonesuch").status_code == 404


def test_person_and_place_pages_list_their_events():
    from tests.theo_app import app
    c = TestClient(app)
    assert "exodus-from-egypt" in [e["id"] for e in c.get("/api/person/moses_2108/page").json()["events"]]
    assert "kingdom-divided" in [e["id"] for e in c.get("/api/place/shechem/page").json()["events"]]


def test_dates_correct_theographics_within_its_chronology():
    # Theographic ends the second journey (AD 46–49) before its parts do (to AD 50)
    d = events.detail(_db(), "second-missionary-journey")
    assert (d["year"], d["end_year"]) == (47, 50)
