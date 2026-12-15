"""Introductions to the books of the Bible (theo.scripture.intros), with a stand-in for the model."""

from dataclasses import replace

import pytest
from claude_agent_sdk import AssistantMessage, ResultMessage, TextBlock
from fastapi.testclient import TestClient
from typer.testing import CliRunner

from st import licence
from theo import settings as theo_settings
from theo.cli import app as theo_cli
from theo.llm import costs
from theo.scripture import intros
from tests.theo_app import app, app_db, configure, data_dir, index_db

# Romans's verses in each chapter (the fixture Bible has only chapters 7 to 9)
ROMANS = [32, 29, 31, 25, 21, 23, 25, 39, 33, 21, 36, 21, 14, 23, 33, 27]

GOOD = """**Author and date.** Paul, from Corinth (Calvin; JFB).

**First readers and setting.** The church at Rome (Henry).

**Structure.** (after JFB)
- 8:1–17 · Life in the Spirit (JFB)
- 8:18–30 · Hope in suffering
- 8:31–39 · Nothing can separate us

**Themes.** Grace (Calvin).

**Key passages.** 8:1–4 (no condemnation) · 8:28–30 (all things for good) · 9 (election)

**Christ in Romans.** Christ our righteousness (Calvin).
"""
BAD = GOOD.replace("8:31–39", "17:1")


@pytest.fixture(autouse=True)
def fake_model(monkeypatch, tmp_path):
    """Each test: a fresh app.db, and a 'model' that writes the texts in replies[], in turn."""
    configure(monkeypatch, data=tmp_path)
    seen: dict = {"prompts": [], "replies": [GOOD]}

    async def query(prompt, options):
        seen["prompts"].append(prompt)
        seen["system"] = options.system_prompt
        text = seen["replies"].pop(0) if len(seen["replies"]) > 1 else seen["replies"][0]
        yield AssistantMessage(content=[TextBlock(text)], model=options.model)
        yield ResultMessage(subtype="success", duration_ms=1, duration_api_ms=1, is_error=False, num_turns=1,
                            session_id="s", usage={"input_tokens": 1000, "output_tokens": 100})
    monkeypatch.setattr(intros, "query", query)
    return seen


def test_the_range_check():
    assert intros.in_book("1:18–3:20", "Romans", ROMANS)
    assert intros.in_book("9–11", "Romans", ROMANS) and intros.in_book("16:27", "Romans", ROMANS)
    assert not intros.in_book("17:1", "Romans", ROMANS)
    assert not intros.in_book("1:33", "Romans", ROMANS)              # chapter 1 has 32 verses
    assert not intros.in_book("3:20–1:18", "Romans", ROMANS)
    assert intros.in_book("5–16", "Jude", [25]) and not intros.in_book("20–30", "Jude", [25])


def test_an_introduction_s_ranges_are_checked_and_linked():
    assert intros.ranges(GOOD) == ["8:1–17", "8:18–30", "8:31–39", "8:1–4", "8:28–30", "9"]
    assert intros.check(GOOD, "Romans", ROMANS) == []
    assert intros.check(BAD, "Romans", ROMANS) == ["Romans 17:1 isn't in the book."]
    assert intros.check("**Author and date.** Paul.", "Romans", ROMANS) == ["No structure part.", "No key passages part."]
    text = intros.linked(GOOD, "Romans")
    assert "- [8:1–17](#read:Romans%208%3A1%E2%80%9317) · Life" in text
    assert "[9](#read:Romans%209) (election)" in text and "Paul, from Corinth" in text


def test_gathered_from_the_introductions_the_licences_allow():
    db = index_db().connect(intros.withheld())
    sources, text = intros.gather(db, "Romans")
    assert [(s["name"], s["kind"]) for s in sources] == [
        ("Calvin", "intro"), ("Henry", "intro"), ("JFB", "intro"), ("Easton", "dictionary"), ("JFB", "outline")]
    assert text.startswith("## JFB's sections of the book\n- Romans 1:1–17 · Introduction.")
    assert "## Calvin: John Calvin, Commentary on Romans (introduction)" in text
    assert "Translator" not in text                                       # not the translator's preface
    assert intros.withheld() >= licence.hidden(owner=False)
    without = index_db().connect({"calvin_romans"})
    assert "Calvin" not in {s["name"] for s in intros.gather(without, "Romans")[0]}


def test_written_checked_and_kept(fake_model):
    c = TestClient(app)
    assert c.get("/api/intro", params={"book": "Rom"}).status_code == 404
    db = index_db().connect(intros.withheld())
    fake_model["replies"] = [BAD, GOOD]                       # wrong the first time: written again once
    r = run(intros.write(app_db(), db, "Romans"))
    assert len(fake_model["prompts"]) == 2 and r["problems"] == []
    assert "The introduction to Romans, from these sources" in fake_model["prompts"][0]
    assert "**Christ in Romans.**" in fake_model["system"] and "(after JFB)" in fake_model["system"]
    got = c.get("/api/intro", params={"book": "Romans"}).json()
    assert got["title"] == "Romans" and "(#read:Romans%208%3A1%E2%80%9317)" in got["text"]
    assert {s["name"] for s in got["sources"]} == {"Calvin", "Henry", "JFB", "Easton"}
    assert costs.report(app_db(), 1)["kinds"][0]["kind"] == "intro"
    fake_model["replies"] = [BAD]                             # wrong twice: kept, flagged for the owner
    assert run(intros.write(app_db(), db, "Romans"))["problems"] == ["Romans 17:1 isn't in the book."]
    with pytest.raises(ValueError):
        run(intros.write(app_db(), db, "Genesis"))           # no introduction to it in the library


def test_a_hidden_introduction_isnt_shown(fake_model):
    c = TestClient(app)
    intros.keep(app_db(), "Romans", GOOD, [], [])
    assert c.get("/api/intro", params={"book": "Romans"}).status_code == 200
    assert intros.set_hidden(app_db(), "Romans", True)
    assert c.get("/api/intro", params={"book": "Romans"}).status_code == 404
    assert not intros.set_hidden(app_db(), "Genesis", True)


def test_theo_intros_write(fake_model):
    settings = replace(theo_settings.load(), data=data_dir())
    r = CliRunner().invoke(theo_cli, ["intros", "write", "Romans", "Genesis"], obj=settings)
    assert "Romans: written" in r.output and "Genesis: failed" in r.output and r.exit_code == 1
    n = len(fake_model["prompts"])
    r = CliRunner().invoke(theo_cli, ["intros", "write", "Romans"], obj=settings)
    assert "All written already" in r.output and len(fake_model["prompts"]) == n
    assert "Romans" in CliRunner().invoke(theo_cli, ["intros", "list"], obj=settings).output


def test_copied_to_another_theo_by_export_and_import(fake_model, tmp_path, monkeypatch):
    settings = replace(theo_settings.load(), data=data_dir())
    intros.keep(app_db(), "Romans", GOOD, [{"name": "Calvin"}], ["a problem"])
    intros.set_hidden(app_db(), "Romans", True)
    file = tmp_path / "intros.json"
    assert "1 introductions" in CliRunner().invoke(theo_cli, ["intros", "export", str(file)], obj=settings).output
    configure(monkeypatch, data=tmp_path / "server")                 # another Theo, with none written
    server = replace(theo_settings.load(), data=data_dir())
    r = CliRunner().invoke(theo_cli, ["intros", "import", str(file)], obj=server)
    assert "Added: 1 (Romans)" in r.output and r.exit_code == 0
    got = intros.saved(app_db(), "Romans", hidden_too=True)
    assert got["hidden"] and got["problems"] == ["a problem"] and got["sources"] == [{"name": "Calvin"}]
    assert intros.export(app_db())["intros"][0]["text"] == GOOD          # stored as written, not linked
    intros.keep(app_db(), "Romans", "Written on the server.", [], [])
    r = CliRunner().invoke(theo_cli, ["intros", "import", str(file)], obj=server)
    assert "Skipped: 1" in r.output and intros.export(app_db())["intros"][0]["text"] == "Written on the server."
    r = CliRunner().invoke(theo_cli, ["intros", "import", str(file), "--replace"], obj=server)
    assert "Replaced: 1" in r.output and intros.export(app_db())["intros"][0]["text"] == GOOD
    file.write_text('{"version": -1, "intros": []}')
    r = CliRunner().invoke(theo_cli, ["intros", "import", str(file)], obj=server)
    assert r.exit_code == 1 and "version" in r.output


def run(coro):
    import asyncio
    return asyncio.run(coro)
