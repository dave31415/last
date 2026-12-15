"""The admin page's Needs attention: what is waiting for the owner, and marking it seen."""

from __future__ import annotations

import pytest
from fastapi.testclient import TestClient

from theo import accounts, attention, feedback
from theo.llm import costs
from tests.theo_app import app, app_db, configure, state


@pytest.fixture(autouse=True)
def sign_in_on(monkeypatch, tmp_path):
    configure(monkeypatch, auth=True)
    configure(monkeypatch, data=tmp_path)
    state.sign_in_failures.clear()


def owner():
    accounts.create_user(app_db(), "owner", "Owner", "correct horse battery", "owner")
    c = TestClient(app)
    assert c.post("/api/login", json={"username": "owner", "password": "correct horse battery"}).status_code == 200
    return c


def test_nothing_needs_the_owner_at_first():
    c = owner()
    assert c.get("/api/admin/attention").json() == {"waiting": 0, "feedback": 0, "answers": 0, "signins": 0,
                                                    "signups": 0, "total": 0,
                                                    "seen": {"answers": "", "signins": "", "signups": ""}}
    assert c.get("/api/me").json()["attention"]["total"] == 0


def test_what_needs_the_owner_until_handled_or_seen():
    c = owner()
    accounts.record_event(app_db(), "login_failed", "1.2.3.4", "nobody", "no such account")
    accounts.record_event(app_db(), "signup", "1.2.3.5", "ruth@example.com")
    note = feedback.add(app_db(), 1, "message", "The map is blank.")
    costs.record_answer(app_db(), {"user_id": 1, "kind": "answer"}, {"total": 3}, 0.01, "", outcome="error",
                        error="boom")
    needs = c.get("/api/admin/attention").json()
    seen = needs.pop("seen")
    assert needs == {"waiting": 0, "feedback": 1, "answers": 1, "signins": 1, "signups": 1, "total": 4}
    assert c.get("/api/me").json()["attention"] == needs
    assert c.post("/api/admin/seen", json={"what": "answers"}).json()["seen"]["answers"] > seen["answers"]

    for what in ("answers", "signins", "signups"):
        c.post("/api/admin/seen", json={"what": what})
    feedback.set_done(app_db(), note["id"], True)
    assert c.get("/api/admin/attention").json()["total"] == 0
    accounts.record_event(app_db(), "login_failed", "1.2.3.4", "nobody", "no such account")
    assert c.get("/api/admin/attention").json()["signins"] == 1            # a new one after looking


def test_only_known_things_are_marked_seen():
    c = owner()
    assert c.post("/api/admin/seen", json={"what": "people"}).status_code == 422
    with pytest.raises(ValueError):
        attention.seen(app_db(), "people")


def test_only_the_owner_sees_it():
    owner()
    accounts.create_user(app_db(), "anna", "Anna", "correct horse battery")
    anna = TestClient(app)
    anna.post("/api/login", json={"username": "anna", "password": "correct horse battery"})
    assert anna.get("/api/admin/attention").status_code == 403
    assert "attention" not in anna.get("/api/me").json()
