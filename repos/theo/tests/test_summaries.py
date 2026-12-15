"""AI summaries of a chapter's commentaries (theo.scripture.summaries), with a stand-in for the model."""

import json

import pytest
from fastapi.testclient import TestClient

from theo import accounts
from theo.scripture import summaries
from tests.theo_app import app, app_db, configure, index_db


class FakeEvent:
    def __init__(self, text):
        self.event = {"type": "content_block_delta", "delta": {"type": "text_delta", "text": text}}


@pytest.fixture(autouse=True)
def fake_model(monkeypatch, tmp_path):
    """Each test: a fresh app.db, and a 'model' that writes two pieces of text."""
    configure(monkeypatch, data=tmp_path)
    seen = {}

    async def query(prompt, options):
        seen["prompt"], seen["model"] = prompt, options.model
        for t in ["Paul's great chapter on life in the Spirit. ", "- **28** All things work together (Calvin)."]:
            yield FakeEvent(t)
    monkeypatch.setattr(summaries, "query", query)
    monkeypatch.setattr(summaries, "StreamEvent", FakeEvent)
    return seen


def events(r):
    return [json.loads(line) for line in r.text.splitlines() if line]


def test_gather_reads_each_commentator_within_its_share():
    items, text = summaries.gather(index_db().connect(), "Romans", 8)
    assert {i["work_id"] for i in items} == {"calvin_romans", "henry_nt"}
    assert "## Calvin: John Calvin" in text and "## Henry: Matthew Henry" in text
    assert summaries.short_name("Robert Jamieson, A. R. Fausset and David Brown") == "JFB"
    assert summaries.short_name("George Adam Smith") == "G. A. Smith"


def test_written_once_then_read_by_everyone(fake_model):
    c = TestClient(app)
    assert c.get("/api/summary", params={"ref": "Romans 8:28"}).json()["status"] == "none"
    evs = events(c.post("/api/summary", json={"ref": "Romans 8:28"}))
    text = "".join(e["text"] for e in evs if e["type"] == "text")
    assert "life in the Spirit" in text and evs[-1]["type"] == "done" and evs[-1]["error"] is None
    assert {s["name"] for s in evs[-1]["sources"]} == {"Calvin", "Henry"}
    assert "Study notes on Romans 8" in fake_model["prompt"] and fake_model["model"] == "claude-sonnet-5-5"
    got = c.get("/api/summary", params={"ref": "Rom 8"}).json()
    assert got["status"] == "saved" and got["text"].startswith("Paul's great chapter")
    fake_model.clear()
    again = events(c.post("/api/summary", json={"ref": "Romans 8"}))         # the saved one: no model call
    assert again[0]["text"].startswith("Paul's") and "prompt" not in fake_model


def test_a_chapter_without_commentary():
    evs = events(TestClient(app).post("/api/summary", json={"ref": "Obadiah 1"}))
    assert evs[-1]["error"].startswith("No commentary")
    assert summaries.saved(app_db(), "Obadiah", 1) is None


def test_a_summary_hidden_or_forgotten():
    c = TestClient(app)                                                  # the local owner (no sign-in)
    c.post("/api/summary", json={"ref": "Romans 8"})
    assert summaries.set_hidden(app_db(), "Romans", 8, True)
    assert c.get("/api/summary", params={"ref": "Romans 8"}).json()["status"] == "hidden"
    assert c.post("/api/summary", json={"ref": "Romans 8"}).status_code == 403
    assert summaries.forget(app_db(), "Romans", 8)                       # the next reader gets a new one
    assert c.get("/api/summary", params={"ref": "Romans 8"}).json()["status"] == "none"
    assert not summaries.forget(app_db(), "Romans", 9)


def test_new_summaries_a_day(monkeypatch):
    configure(monkeypatch, auth=True)
    accounts.create_user(app_db(), "anna", "Anna", "a long password")
    accounts.set_limits(app_db(), {"summaries_per_day": 1})
    c = TestClient(app)
    c.post("/api/login", json={"username": "anna", "password": "a long password"})
    assert events(c.post("/api/summary", json={"ref": "Romans 8"}))[-1]["error"] is None
    r = c.post("/api/summary", json={"ref": "Romans 9"})
    assert r.status_code == 429 and "1 new summaries today" in r.json()["detail"]
    assert events(c.post("/api/summary", json={"ref": "Romans 8"}))[0]["type"] == "text"   # reading is free


# Quick explanations of verses chosen in the reader (theo.scripture.explain), through the same job runner.

def test_explaining_verses_is_kept_for_the_same_settings(fake_model):
    c = TestClient(app)
    evs = events(c.post("/api/explain", json={"ref": "Romans 8:28", "prefs": {"bible": "kjv"}}))
    assert evs[-1]["type"] == "done" and evs[-1]["error"] is None
    assert {s["name"] for s in evs[-1]["sources"]} == {"Calvin", "Henry"}
    assert "8:28 And we know" in fake_model["prompt"] and "what these verses mean" in fake_model["prompt"]
    fake_model.clear()
    again = events(c.post("/api/explain", json={"ref": "Romans 8:28", "prefs": {"bible": "kjv"}}))
    assert again[0]["text"].startswith("Paul's") and "prompt" not in fake_model           # kept: no call
    events(c.post("/api/explain", json={"ref": "Romans 8:28", "prefs": {"bible": "kjv", "audience": "child"}}))
    assert "prompt" in fake_model                                                      # other settings: new


def test_a_question_is_answered_fresh(fake_model):
    c = TestClient(app)
    for _ in range(2):
        fake_model.clear()
        events(c.post("/api/explain", json={"ref": "Romans 8:28", "question": "Does this mean bad things are good?"}))
        assert "The reader's question: Does this mean" in fake_model["prompt"]
    assert c.post("/api/explain", json={"ref": "Nowhere 3"}).status_code == 400


def test_quick_explanations_have_their_own_allowance(monkeypatch):
    configure(monkeypatch, auth=True)
    anna = accounts.create_user(app_db(), "anna", "Anna", "a long password")
    accounts.set_limits(app_db(), {"explains_per_day": 1})
    c = TestClient(app)
    c.post("/api/login", json={"username": "anna", "password": "a long password"})
    assert events(c.post("/api/explain", json={"ref": "Romans 8:28"}))[-1]["error"] is None
    r = c.post("/api/explain", json={"ref": "Romans 8:29"})
    assert r.status_code == 429 and "quick explanations" in r.json()["detail"]
    assert accounts.allowance(app_db(), anna)["used"] == 0                     # not a question
    assert events(c.post("/api/explain", json={"ref": "Romans 8:28"}))[0]["type"] == "text"   # kept: free
