"""Cost tracking: reading usage from responses, pricing it, logging it per user and purpose, and
the reports."""

from __future__ import annotations

import json

import pytest
from fastapi.testclient import TestClient

from theo import accounts
from theo.llm import costs
from tests.theo_app import app, app_db, configure, state

SSE = ('event: message_start\ndata: ' + json.dumps({"type": "message_start", "message": {
           "model": "claude-opus-5-5", "usage": {"input_tokens": 1000, "cache_creation_input_tokens": 20000,
                                                 "cache_read_input_tokens": 100000, "output_tokens": 1}}}) + '\n\n'
       'event: content_block_delta\ndata: {"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}\n\n'
       'event: message_delta\ndata: ' + json.dumps({"type": "message_delta", "usage": {"output_tokens": 2000}}) + '\n\n'
       'event: message_stop\ndata: {"type":"message_stop"}\n\n').encode()


@pytest.fixture(autouse=True)
def fresh_db(monkeypatch, tmp_path):
    configure(monkeypatch, data=tmp_path)


def test_usage_from_a_stream_and_from_json():
    model, usage = costs.usage_from("text/event-stream", SSE)
    assert model == "claude-opus-5-5"
    assert (usage["input_tokens"], usage["cache_read_input_tokens"], usage["output_tokens"]) == (1000, 100000, 2000)
    body = json.dumps({"model": "claude-haiku-5-5", "usage": {"input_tokens": 10, "output_tokens": 5}}).encode()
    assert costs.usage_from("application/json", body) == ("claude-haiku-5-5", {"input_tokens": 10, "output_tokens": 5})
    assert costs.usage_from("application/json", b"not json") is None


def test_cost():
    _, usage = costs.usage_from("text/event-stream", SSE)
    # 1k input $4/M + 20k cache writes at 1.25x + 100k cache reads $0.20/M + 2k output $20/M
    assert costs.cost("claude-opus-5-5", usage) == pytest.approx((1000 * 4 + 20000 * 5 + 100000 * 0.2 + 2000 * 20) / 1e6)
    one_hour = {"cache_creation_input_tokens": 1000, "cache_creation": {"ephemeral_1h_input_tokens": 1000}}
    assert costs.cost("claude-opus-5-5", one_hour) == pytest.approx(1000 * 8 / 1e6)
    assert costs.price("claude-opus-5-5-20261101") == costs.PRICES["claude-opus-5-5"]
    assert costs.price("claude-opus-5") == costs.PRICES["claude-opus-5"]          # not opus-5-5's
    assert costs.cost("some-new-model", usage) is None


def test_the_pass_through_logs_each_call_against_its_user(monkeypatch):
    import httpx
    configure(monkeypatch, cache=True)
    monkeypatch.setattr(state.proxy, "keys", {"k1": {"user_id": 7, "chat": "c1", "kind": "deeper"}})
    monkeypatch.setattr(state.proxy, "http", httpx.AsyncClient(
        transport=httpx.MockTransport(lambda r: httpx.Response(200, stream=httpx.ByteStream(SSE),
                                                               headers={"content-type": "text/event-stream"})),
        base_url="https://up"))
    req = json.dumps({"model": "claude-opus-5-5", "messages": [{"role": "user", "content": "Q"}], "stream": True})
    with TestClient(app) as c:
        for _ in range(2):                                          # the second is replayed from the cache
            assert c.post("/llm/k1/v1/messages", content=req, headers={"anthropic-version": "2023-06-01"}).status_code == 200
        c.post("/llm/k1/v1/messages/count_tokens", content=req)     # free: not logged
    rows = [dict(r) for r in app_db().connect().execute("SELECT * FROM api_calls ORDER BY at")]
    assert [(r["user_id"], r["chat"], r["kind"], r["cached"]) for r in rows] == [(7, "c1", "deeper", 0), (7, "c1", "deeper", 1)]
    assert rows[0]["cost"] > 0.1 and rows[1]["cost"] == 0


def test_report_by_user_purpose_and_day():
    anna = accounts.create_user(app_db(), "anna", "Anna", "a long password")
    ben = accounts.create_user(app_db(), "ben", "Ben", "a long password")
    usage = {"input_tokens": 1_000_000, "output_tokens": 0}                 # $4 on Opus 5.5
    for u, kind in ((anna, "answer"), (anna, "answer"), (ben, "summary")):
        costs.record(app_db(), {"user_id": u.id, "kind": kind}, "claude-opus-5-5", usage)
    accounts.use_question(app_db(), anna, "answer")
    accounts.use_question(app_db(), anna, "answer")
    costs.record(app_db(), {"user_id": ben.id, "kind": "answer"}, "mystery-model", usage)
    r = costs.report(app_db(), 7)
    assert r["total"]["cost"] == pytest.approx(12) and r["total"]["unpriced"] == 1
    assert [(u["name"], round(u["cost"]), u["questions"]) for u in r["users"]] == [("Anna", 8, 2), ("Ben", 4, 0)]
    assert r["users"][0]["per_question"] == pytest.approx(4)
    assert {k["kind"]: round(k["cost"]) for k in r["kinds"]} == {"answer": 8, "summary": 4}
    assert len(r["daily"]) == 1
    text = costs.report_text(app_db(), 7)
    assert "Anna" in text and "$4.00 a question" in text and "no price" in text


def test_only_the_owner_sees_costs(monkeypatch):
    configure(monkeypatch, auth=True)
    accounts.create_user(app_db(), "boss", "Boss", "a long password", "owner")
    accounts.create_user(app_db(), "anna", "Anna", "a long password")
    for name, status in (("anna", 403), ("boss", 200)):
        c = TestClient(app)
        c.post("/api/login", json={"username": name, "password": "a long password"})
        assert c.get("/api/admin/costs?days=30").status_code == status


def test_a_reader_sees_only_their_own_usage(monkeypatch):
    configure(monkeypatch, auth=True)
    anna = accounts.create_user(app_db(), "anna", "Anna", "a long password")
    ben = accounts.create_user(app_db(), "ben", "Ben", "a long password")
    costs.record(app_db(), {"user_id": anna.id, "kind": "answer"}, "claude-opus-5-5", {"input_tokens": 100_000})   # $0.40
    costs.record(app_db(), {"user_id": ben.id, "kind": "answer"}, "claude-opus-5-5", {"input_tokens": 1_000_000})  # $4
    accounts.use_question(app_db(), anna, "answer")
    c = TestClient(app)
    c.post("/api/login", json={"username": "anna", "password": "a long password"})
    mine = c.get("/api/costs?days=7").json()
    assert mine["cost"] == pytest.approx(0.40) and mine["questions"] == 1
    assert mine["quota"] == {"kind": "daily", "used": 1, "limit": 10}
    assert [k["label"] for k in mine["kinds"]] == ["Answers"] and len(mine["daily"]) == 1
    assert "users" not in mine                                    # nobody else's figures


def test_speed_report():
    for total, cached in ((40, "none"), (60, "none"), (3, "all")):
        costs.record_answer(app_db(), {"user_id": 1, "kind": "answer"},
                            {"total": total, "start": 2, "model": total - 12, "tools": 8, "turns": 5, "tool_calls": 4},
                            0.3, cached)
    (s,) = costs.speed(app_db(), 7)
    assert s["answers"] == 2 and s["total"] == pytest.approx(50)          # the cached replay is left out
    assert (s["model"], s["tools"], s["start"], s["other"]) == pytest.approx((38, 8, 2, 2))
    assert s["slowest"] == 60 and "Speed" in costs.report_text(app_db(), 7)


def test_typical_times():
    assert costs.typical_times(app_db())["answer"] == {"usual": 75, "long": 180, "answers": 0}       # defaults
    for t in (30, 40, 50, 60, 70, 80, 90, 100, 110, 200):
        costs.record_answer(app_db(), {"kind": "answer"}, {"total": t}, 0.2, "none")
    costs.record_answer(app_db(), {"kind": "answer"}, {"total": 2}, 0.0, "all")                          # a replay: ignored
    a = costs.typical_times(app_db())["answer"]
    assert (a["usual"], a["long"], a["answers"]) == (80, 200, 10)
    assert costs.typical_times(app_db())["deeper"]["usual"] == 150                                    # still defaults


def test_an_answer_times_table_from_before_outcomes_gets_the_new_columns(tmp_path):
    import sqlite3
    db = sqlite3.connect(tmp_path / "app.db")
    db.execute("CREATE TABLE answer_times (at TEXT NOT NULL, user_id INTEGER, chat TEXT, kind TEXT NOT NULL, "
               "total REAL, start REAL, model REAL, tools REAL, turns INTEGER, tool_calls INTEGER, cost REAL, cached TEXT)")
    db.execute("INSERT INTO answer_times (at, kind, total) VALUES ('2026-12-01T00:00:00+00:00', 'answer', 50)")
    db.commit()
    db.close()
    costs.record_answer(app_db(), {"kind": "answer"}, {"total": 9}, 0.1, "none", outcome="error", error="boom", session="s1")
    report = costs.problems(app_db(), days=3650)
    assert report["counts"] == {"error": 1}                         # the old row has no outcome: not counted
    assert [(p["what"], p["error"], p["session"]) for p in report["problems"]] == [("Error", "boom", "s1")]
