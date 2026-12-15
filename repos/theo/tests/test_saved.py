"""A saved conversation shown as the chat showed it (theo.chat.saved): each question's answer, Passages
read, lookups, time, cost, settings, and its Terse and Extended versions."""

import json

import pytest
from fastapi.testclient import TestClient

from st import conversation
from theo.chat import forget, saved
from theo.chat import summarize as summarizer
from theo.chat.sources import open_index
from tests.theo_app import app, app_db, configure, dbs, index_db
from theo import settings as theo_settings

SID = "aaaaaaaa-2222-3333-4444-555555555555"
SOURCES = ("*The Heidelberg Catechism* — Lord’s Day 1 › Q. 1. What is thy only comfort in life "
           "and death? (HC Q. 1 (LD 1))")


def user(q, at):
    return {"type": "user", "message": {"content": q}, "timestamp": at}


def assistant(*blocks):
    return {"type": "assistant", "message": {"content": list(blocks)}}


def bash(tid, cmd):
    return {"type": "tool_use", "id": tid, "name": "Bash", "input": {"command": cmd}}


def result(tid, text):
    return {"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": tid, "content": text}]}}


def text(t):
    return {"type": "text", "text": t}


def claude_home():
    """Claude Code's folder, as this test's app has it (setup points it at a temporary one)."""
    return theo_settings.of(app).claude_home


@pytest.fixture(autouse=True)
def setup(monkeypatch, tmp_path):
    configure(monkeypatch, data=tmp_path)
    configure(monkeypatch, claude_home=tmp_path / "claude")
    monkeypatch.setattr(conversation, "CONV_DIR", tmp_path / "conversations")
    monkeypatch.setattr(conversation, "SESSIONS", tmp_path / "conversations" / ".sessions.json")
    monkeypatch.setattr(conversation, "SETTINGS", tmp_path / "conversations" / ".settings.json")
    find = 'uv run st find "comfort" -i hc'
    lines = [
        user("What is our only comfort?", "2026-12-08T10:00:00Z"),
        assistant(text("Let me look."), bash("t1", find)),
        result("t1", "- `hc.ld1.q1` — Q. 1 …\n- `hc.ld1.q2` — Q. 2 …"),
        assistant(bash("t2", "uv run st sources hc.ld1.q1")),
        result("t2", SOURCES),
        assistant(text(f"That we belong to Christ.\n\n**Sources**\n- {SOURCES}")),
        user("Go deeper on my question: \"What is our only comfort?\". Give it a thorough look…",
             "2026-12-08T10:05:00Z"),
        assistant(bash("t3", "uv run st read hc.ld1.q2")),
        result("t3", "Q. 2 …"),
        assistant(text("The thorough version.")),
        user("And then?", "2026-12-08T10:10:00Z"),
    ]
    path = tmp_path / "claude" / "projects" / "study" / f"{SID}.jsonl"
    path.parent.mkdir(parents=True)
    path.write_text("\n".join(json.dumps(x) for x in lines) + "\n")
    d = conversation.CONV_DIR
    d.mkdir()
    (d / "2026-12-08-what-is-our-only-comfort.md").write_text("# What is our only comfort?\n")
    conversation.SESSIONS.write_text(json.dumps({SID: "2026-12-08-what-is-our-only-comfort.md"}))
    conversation.SETTINGS.write_text(json.dumps({SID: [[["Bible", "KJV"]], None, None]}))
    with app_db().connect() as db:
        for at, total, cost, outcome in (("2026-12-08T10:01:00+00:00", 41.0, 0.20, "ok"),
                                         ("2026-12-08T10:07:00+00:00", 95.0, 0.50, "ok"),
                                         ("2026-12-08T10:10:30+00:00", 3.0, 0.01, "stopped")):
            db.execute("INSERT INTO answer_times (at, kind, total, start, model, tools, turns, tool_calls, cost, "
                       "cached, outcome, session) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
                       (at, "answer", total, 2.0, 30.0, 5.0, 3, 2, cost, "none", outcome, SID))


def test_each_question_as_the_chat_showed_it():
    first, second = saved.turns(app_db(), claude_home(), SID, open_index(index_db()))
    assert first["question"] == "What is our only comfort?"
    assert first["answer"].startswith("That we belong to Christ.") and "(#node:hc.ld1.q1)" in first["answer"]
    assert first["extended"] == "The thorough version."                 # Go deeper, folded in
    # found and cited, then read while going deeper; the hit never cited isn't listed
    assert [r["id"] for r in first["read"]] == ["hc.ld1.q1", "hc.ld1.q2"]
    assert [s["detail"] for s in first["steps"]][0] == 'uv run st find "comfort" -i hc'
    assert len(first["steps"]) == 3
    assert first["timing"]["total"] == 41.0 and first["cost"] == pytest.approx(0.70)
    assert first["settings"] == [["Bible", "KJV"]] and first["terse"] is None
    assert second["question"] == "And then?" and second["error"] == "The answer was stopped."
    assert saved.turns(app_db(), claude_home(), "no-such-session", None) is None                # transcript gone: the Markdown


def test_a_terse_version_is_kept_with_the_conversation(monkeypatch):
    c = TestClient(app)

    async def fake(llm_base, text, user_id=None, audience=""):
        return {"text": "Belonging to Christ [HC Q. 1].", "unverified": []}
    monkeypatch.setattr(summarizer, "summarize", fake)
    r = c.post("/api/summarize", json={"text": "That we belong…", "conversation": SID,
                                       "question": "What is our only comfort?"})
    assert r.status_code == 200
    got = c.get("/api/conversations/2026-12-08-what-is-our-only-comfort.md").json()
    assert got["session"] == SID and got["markdown"].startswith("# What is our only comfort?")
    assert got["turns"][0]["terse"] == {"text": "Belonging to Christ [HC Q. 1].", "unverified": []}
    removed = forget.delete(*dbs(), conversation.CONV_DIR / "2026-12-08-what-is-our-only-comfort.md", SID, claude_home())
    assert removed["terse"] == 1 and summarizer.kept(app_db(), SID) == {}
