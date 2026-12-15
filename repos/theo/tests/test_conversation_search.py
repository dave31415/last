"""Searching past conversations (theo.chat.search, GET /api/conversations/search): the index kept up
to date with the conversations folder, each question found at its turn, only the reader's own."""

from __future__ import annotations

import json
import os

import pytest
from fastapi.testclient import TestClient

from st import conversation
from theo import accounts
from theo import settings as theo_settings
from theo.chat import forget, search
from theo.chat import summarize as summarizer
from tests.theo_app import app, app_db, configure, dbs, state

SID = "bbbbbbbb-2222-3333-4444-555555555555"
NAME = "2026-12-03-sabbath-and-the-lord-s-day.md"


def user(q, at="2026-12-03T10:00:00Z"):
    return {"type": "user", "message": {"content": q}, "timestamp": at}


def says(t):
    return {"type": "assistant", "message": {"content": [{"type": "text", "text": t}]}}


@pytest.fixture
def folder(monkeypatch, tmp_path):
    """A conversations folder: one conversation with its transcript (three questions, one of them
    Go deeper), and one older Markdown-only one."""
    configure(monkeypatch, data=tmp_path, claude_home=tmp_path / "claude")
    d = tmp_path / "conversations"
    d.mkdir()
    monkeypatch.setattr(conversation, "CONV_DIR", d)
    monkeypatch.setattr(conversation, "SESSIONS", d / ".sessions.json")
    lines = [user("What do our standards say about recreation?"),
             says("WLC Q. 119 forbids unnecessary thoughts about our worldly recreations.\n\n"
                  "**Sources**\n- *The Larger Catechism* — Q. 119"),
             user('Go deeper on my question: "What do our standards say about recreation?". Give it…'),
             says("The thorough version mentions sports and pastimes."),
             user("Which day is the Sabbath?"),
             says("WCF 21.7: the first day of the week, called the Lord's day.")]
    transcript = tmp_path / "claude" / "projects" / "study" / f"{SID}.jsonl"
    transcript.parent.mkdir(parents=True)
    transcript.write_text("\n".join(json.dumps(x) for x in lines) + "\n")
    (d / NAME).write_text("# Sabbath and the Lord's Day\n\n*2026-12-03*\n")
    (d / "2026-11-20-old.md").write_text(
        "# Old conversation\n\n*2026-11-20*\n\n---\n\n## What is God?\n\nA Spirit, infinite and eternal.\n\n"
        "<details><summary>Passages read</summary>\n\n- Hodge, ST I\n\n</details>\n\n---\n\n"
        "## Question\n\n> Who wrote the Institutes?\n> Briefly, please.\n\nCalvin wrote them.\n")
    (d / ".sessions.json").write_text(json.dumps({SID: NAME}))
    return d


def refresh(d):
    return search.refresh(app_db(), theo_settings.of(app).claude_home, d, conversation.saved_sessions(), {})


def find(q, **kw):
    return search.search(app_db(), q, 0, True, **kw)


def test_each_question_is_found_at_its_turn(folder):
    assert refresh(folder) == 2
    hit, = find("recreations")
    assert (hit["name"], hit["title"], hit["date"], hit["turn"]) == (NAME, "Sabbath and the Lord's Day", "2026-12-03", 0)
    assert hit["question"] == "What do our standards say about recreation?"
    assert "\x02recreations\x03" in hit["snippet"] and "recreation" in hit["marks"]
    assert find("pastimes")[0]["turn"] == 0            # Go deeper's answer goes with its question
    assert find("Lord's day")[0]["turn"] == 1
    assert find("Larger Catechism")[0]["turn"] == 0    # the Sources
    # the Markdown when the transcript is gone: its turns as the browser splits them
    assert [(h["name"], h["turn"]) for h in find("Institutes")] == [("2026-11-20-old.md", 1)]
    assert find("Institutes")[0]["question"] == "Who wrote the Institutes? Briefly, please."
    assert find("Hodge")[0]["turn"] == 0               # Passages read
    assert find("recr")[0]["turn"] == 0                # a word being typed
    assert find("recr ") == []                         # ... and finished
    assert refresh(folder) == 0                        # nothing changed


def test_new_changed_and_deleted_files(folder):
    refresh(folder)
    (folder / "2026-12-05-new.md").write_text("# New\n\n---\n\n## What is adoption?\n\nAn act of free grace.\n")
    assert refresh(folder) == 1 and find("adoption")[0]["name"] == "2026-12-05-new.md"
    path = folder / "2026-12-05-new.md"
    path.write_text("# New\n\n---\n\n## What is sanctification?\n\nA work of free grace.\n")
    os.utime(path, (path.stat().st_atime, path.stat().st_mtime + 5))
    assert refresh(folder) == 1 and find("adoption") == [] and find("sanctification")
    path.unlink()
    assert refresh(folder) == 1 and find("sanctification") == []
    # a Terse version kept later is found too
    summarizer.keep(app_db(), SID, "Which day is the Sabbath?", {"text": "Sunday, the Christian Sabbath.",
                                                                   "unverified": []})
    assert refresh(folder) == 1 and find("Sunday")[0]["turn"] == 1


def test_questions_only_and_dates(folder):
    refresh(folder)
    assert find("Lord's day", questions_only=True) == []
    assert find("sabbath", questions_only=True)[0]["turn"] == 1
    assert [h["name"] for h in find("God OR Sabbath", since="2026-12-01")] == []      # every word is needed
    assert {h["name"] for h in find("the", since="2026-12-01")} == {NAME}
    assert {h["name"] for h in find("the", until="2026-11-30")} == {"2026-11-20-old.md"}


def test_punctuation_is_only_words(folder):
    refresh(folder)
    for q in ['"', '-', 'recreation"', 'NEAR(', '* OR', '"sabbath -day', "{question}:", "a:b", ")(", "^", "''", ""]:
        find(q)
        find(q, questions_only=True)
    assert find('sabbath" "day')[0]["turn"] == 1
    assert find("sabbath OR nonsense") == []                       # OR is a word to find, not an operator


def test_a_reader_finds_only_their_own(folder, monkeypatch):
    configure(monkeypatch, auth=True)
    state.sign_in_failures.clear()
    clients = {}
    for name in ("anna", "ben"):
        accounts.create_user(app_db(), name, name.title(), "correct horse battery", "friend")
        clients[name] = TestClient(app)
        assert clients[name].post("/api/login", json={"username": name, "password": "correct horse battery"}).status_code == 200
    accounts.record_chat(app_db(), SID, accounts.authenticate(app_db(), "anna", "correct horse battery"))
    got = clients["anna"].get("/api/conversations/search", params={"q": "sabbath"}).json()
    assert [(h["name"], h["turn"]) for h in got] == [(NAME, 1)]
    assert clients["ben"].get("/api/conversations/search", params={"q": "sabbath"}).json() == []
    assert clients["ben"].get("/api/conversations/search", params={"q": "God"}).json() == []   # the owner's
    assert clients["anna"].get("/api/conversations/search", params={"q": "x", "from": "nonsense"}).status_code == 422


def test_deleting_a_conversation_removes_it_from_search(folder):
    refresh(folder)
    assert find("sabbath")
    removed = forget.delete(*dbs(), folder / NAME, SID, theo_settings.of(app).claude_home)
    assert removed["search"] == 2 and find("sabbath") == [] and find("recreation") == []
    assert refresh(folder) == 0                                    # already gone from the index


def test_the_api_refreshes_and_searches(folder):
    state.conversations_searched.clear()
    got = TestClient(app).get("/api/conversations/search", params={"q": "recreation", "questions_only": "true"}).json()
    assert [(h["name"], h["turn"], h["question"]) for h in got] == [
        (NAME, 0, "What do our standards say about recreation?")]
