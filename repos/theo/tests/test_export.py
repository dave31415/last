"""Export (theo.chat.export): an answer or a whole conversation as Markdown, built from the chat's
transcript; the print page's document; only for the chat's own reader."""

import json
from datetime import date
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

from st.index.database import IndexDb
from theo import accounts, public
from theo.chat import export
from tests.theo_app import app, app_db, configure, index_db

SID = "99999999-2222-3333-4444-555555555555"
GOLDEN = Path(__file__).resolve().parent / "golden"
ANSWER = """Justification is a judicial act of God [Hodge, ST III, Ch. XVII § 2] by which the sinner is
declared righteous, as [Hodge argues](#node:hodge.vol3.part3.ch17.s2) at length. Paul says so in
[Rom. 8:30](#bible:Rom.%208:30); read it in the [Bible reader](read:Rom.8). See also
[the Westminster Standards](https://www.pcaac.org/resources/wcf/).

### The ground of it

Christ's righteousness alone, imputed.

```map
title: Paul's second journey
route: antioch-1, derbe, lystra
```

```family
root: abraham_58
```

**Sources**
- Charles Hodge, *Systematic Theology* — Justification › The Nature of Justification (p. 118)
- Matthew Henry on Romans 8:26–28

**Beyond your library** (from memory): Luther called it the article on which the church stands or falls.
"""
DEEPER = "The thorough version, read more widely.\n\n**Sources**\n- Calvin on Romans 8:28–30\n"


def tool_use(n, command):
    return {"type": "tool_use", "id": f"t{n}", "name": "Bash", "input": {"command": command}}


def tool_result(n, output):
    return {"type": "tool_result", "tool_use_id": f"t{n}", "content": output}


def entry(kind, content, at="2026-12-02T20:00:00Z"):
    return json.dumps({"type": kind, "message": {"content": content}, "timestamp": at})


def write_transcript(path: Path) -> None:
    lines = [
        entry("user", "What is justification?"),
        entry("assistant", [tool_use(1, "uv run st read hodge.vol3.part3.ch17.s2"),
                            tool_use(2, "uv run st read henry_nt.x4.ch8.v26-28")]),
        entry("user", [tool_result(1, "…"), tool_result(2, "…")]),
        entry("assistant", [tool_use(3, "uv run st sources hodge.vol3.part3.ch17.s2")]),
        entry("user", [tool_result(3, "- …")]),
        entry("assistant", [{"type": "text", "text": ANSWER}]),
        entry("user", "And is it ever finished?", "2026-12-03T09:00:00Z"),
        entry("assistant", [tool_use(4, "uv run st read calvin_romans.ch8.x9.v28")]),
        entry("user", [tool_result(4, "…")]),
        entry("assistant", [{"type": "text", "text": "Once for all (WCF 11.5).\n\n**Sources**\n"
                                                     "- Matthew Henry on Romans 8:26–28\n"}]),
        entry("user", 'Go deeper on my question: "And is it ever finished?". Give it a thorough look…',
              "2026-12-03T09:05:00Z"),
        entry("assistant", [tool_use(5, "uv run st read calvin_romans.ch8.x9.v29")]),
        entry("user", [tool_result(5, "…")]),
        entry("assistant", [{"type": "text", "text": DEEPER}]),
    ]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n")


@pytest.fixture(autouse=True)
def setup(monkeypatch, tmp_path):
    configure(monkeypatch, data=tmp_path, claude_home=tmp_path / "claude")
    write_transcript(tmp_path / "claude" / "projects" / "study" / f"{SID}.jsonl")
    return tmp_path


SETTINGS = [[["About you", "A pastor"], ["Church background", "Presbyterian"],
             ["Answers centre on", "Reformed theology"], ["Bible", "King James Version"]]] * 3


def made(tmp_path, question, whole=False, extended=False, pictures=False, db: IndexDb | None = None):
    turns = public.thread(tmp_path / "claude", SID)
    conn = (db or index_db()).connect()
    try:
        return export.export(turns, question, conversation_title="Justification", extended=extended,
                             whole=whole, pictures=pictures, settings=SETTINGS, db=conn,
                             site="https://theo.example", today=date(2026, 12, 10))
    finally:
        conn.close()


def golden(name: str, text: str, request) -> None:
    file = GOLDEN / name
    if request.config.getoption("--update-golden"):
        file.write_text(text, encoding="utf-8")
    assert text == file.read_text(encoding="utf-8")


def test_an_answer_exports_to_markdown(setup, request):
    name, text = made(setup, "What is justification?")
    assert name == "Theo - What is justification? - 2026-12-10.md".replace("?", "")
    golden("export-answer.md", text, request)
    assert "#node:" not in text and "bible:" not in text and "read:" not in text
    assert "A pastor" not in text and "Presbyterian" not in text          # nothing personal


def test_a_whole_conversation_lists_its_sources_once(setup, request):
    name, text = made(setup, "And is it ever finished?", whole=True, extended=True)
    assert name == "Theo - Justification - 2026-12-10.md"
    golden("export-conversation.md", text, request)
    assert text.count("Matthew Henry on Romans 8:26–28") == 1
    assert "Once for all" not in text and "The thorough version" in text   # the version shown
    assert "Go deeper on my question" not in text


def test_the_print_version_keeps_the_pictures(setup):
    text = made(setup, "What is justification?", pictures=True)[1]
    assert "```map\ntitle: Paul's second journey" in text and "```family\nroot: abraham_58" in text
    assert "Shown as a map" not in text


def test_file_names_are_cleaned():
    assert export.filename('What is "faith"? <A/B>: a\\b|c*', date(2026, 12, 10)) == \
        "Theo - What is faith AB abc - 2026-12-10.md"
    long = export.filename("word " * 30, date(2026, 12, 10))
    assert len(long) <= len("Theo -  - 2026-12-10.md") + 60 and "word word" in long
    assert export.filename("...", date(2026, 12, 10)) == "Theo - Conversation - 2026-12-10.md"


def test_the_route_downloads_and_prints():
    c = TestClient(app)
    r = c.get(f"/api/export/{SID}", params={"question": "What is justification?"})
    assert r.status_code == 200 and r.headers["content-type"].startswith("text/markdown")
    assert r.headers["content-disposition"].startswith('attachment; filename="Theo - What is justification - ')
    assert r.text.startswith("# What is justification?\n")
    p = c.get(f"/api/export/{SID}", params={"whole": True, "format": "print"}).json()
    assert p["filename"].startswith("Theo - ") and "```map" in p["markdown"]
    assert c.get(f"/api/export/{SID}", params={"question": "Never asked"}).status_code == 404


def test_only_its_reader_exports(monkeypatch):
    configure(monkeypatch, auth=True)
    accounts.create_user(app_db(), "owner", "Owner", "correct horse battery", role="owner")
    anna = accounts.create_user(app_db(), "anna", "Anna", "a long password")
    accounts.create_user(app_db(), "ruth", "Ruth", "a threshing floor")
    accounts.record_chat(app_db(), SID, anna)
    clients = {}
    for user, pw in (("anna", "a long password"), ("ruth", "a threshing floor")):
        clients[user] = TestClient(app)
        clients[user].post("/api/login", json={"username": user, "password": pw})
    assert clients["anna"].get(f"/api/export/{SID}").status_code == 200
    assert clients["ruth"].get(f"/api/export/{SID}").status_code == 404                # as for viewing
    assert clients["ruth"].get(f"/api/export/{SID}", params={"format": "print"}).status_code == 404
    assert TestClient(app).get(f"/api/export/{SID}").status_code == 401
