"""The hidden usage report: stream filtering, parsing, delivered chunks and the log."""

from __future__ import annotations

import json
import sqlite3

from theo.store import UsageDb
from theo.chat import usage

REPORT = '<theo-usage>{"used": [{"id": "wcf.7.2", "as": "quoted"}, {"id": "berkhof.part2.d1.ch4", "as": "informed"}], "wish": "federal vision"}</theo-usage>'


def test_stream_filter_hides_the_block_even_when_split():
    f = usage.StreamFilter()
    pieces = ["The answer.\n\n**Sources**\n- WCF 7.2\n\n<theo", "-usa", 'ge>{"used": []}', "</theo-usage>"]
    shown = "".join(f.feed(p) for p in pieces) + f.flush()
    assert shown.rstrip() == "The answer.\n\n**Sources**\n- WCF 7.2"   # trailing blank line may stream first
    f = usage.StreamFilter()
    assert f.feed("a < b and <t") == "a < b and "
    assert f.feed("able>") + f.flush() == "<table>"            # not the tag after all


def test_split_report():
    clean, rep = usage.split_report("Answer text.\n\n" + REPORT)
    assert clean == "Answer text." and rep["used"][0] == {"id": "wcf.7.2", "as": "quoted"}
    assert usage.split_report("No block.") == ("No block.", None)
    clean, rep = usage.split_report("x <theo-usage>{not json</theo-usage>")
    assert clean == "x" and "malformed" in rep


SEARCH_OUT = """- `grudem.ch25.a` (Section, 1,597w) — Grudem, ST ch. 25 A, pdf p. 448
  Chapter 25. The Covenants › A. The Covenant of Works
  > … freed from the «covenant» «of» «works» …
- `berkhof.part2.d1.ch4` (Chapter, 2,000w) — Berkhof, ST Pt Two ch. IV
  > … the covenant of works …
"""
READ_OUT = """# Chapter 7. Of God's Covenant with Man › 7.2
Cite as: WCF 7.2  ·  file: data/books/standards/confessions/wcf/07.md#wcf.7.2

The first covenant made with man was a covenant of works, wherein life was promised to Adam."""


def test_delivered_chunks():
    calls = [('uv run st search "covenant of works" -k 2', SEARCH_OUT),
             ("uv run st read wcf.7.2 && uv run st sources wcf.7.2", READ_OUT)]
    ch = usage.delivered(calls)
    assert [(c.node_id, c.kind, c.rank) for c in ch] == [
        ("grudem.ch25.a", "search", 1), ("berkhof.part2.d1.ch4", "search", 2), ("wcf.7.2", "read", 0)]
    assert sum(c.chars for c in ch[:2]) <= len(SEARCH_OUT) and ch[2].chars == len(READ_OUT)


def test_quoted_in():
    answer = 'WCF 7.2 says "The first covenant made with man was a covenant of works" [WCF 7.2].'
    assert usage.quoted_in(answer, READ_OUT) == 1
    assert usage.quoted_in('He wrote "something that is not in the passage at all, really"', READ_OUT) == 0


def test_record(tmp_path, monkeypatch):
    calls = [('uv run st search "covenant of works" -k 2', SEARCH_OUT), ("uv run st read wcf.7.2", READ_OUT)]
    answer = 'It "was a covenant of works, wherein life was promised to Adam" [WCF 7.2].'
    _, report = usage.split_report(answer + REPORT)
    usage.record(UsageDb(tmp_path), conversation="c1", question="What is the covenant of works?", prefs=None, cost=0.2,
                 answer=answer, report=report, calls=calls,
                 commands=[c for c, _ in calls] + ["uv run st sources wcf.7.2"])
    db = sqlite3.connect(tmp_path / "usage.db")
    rows = {r[0]: r[1:] for r in db.execute("SELECT node_id, kind, reported_as, cited, quotes FROM chunks")}
    assert rows["wcf.7.2"] == ("read", "quoted", 1, 1)
    assert rows["berkhof.part2.d1.ch4"] == ("search", "informed", 0, 0)
    assert rows["grudem.ch25.a"] == ("search", None, 0, 0)            # delivered, not used
    assert db.execute("SELECT wish, report_ok FROM answers").fetchone() == ("federal vision", 1)


def test_saved_conversation_strips_the_block(tmp_path):
    from st.conversation import parse
    t = tmp_path / "t.jsonl"
    lines = [{"type": "user", "message": {"content": "What is the covenant of works?"}, "timestamp": "2026-11-29T10:00:00Z"},
             {"type": "assistant", "message": {"content": [{"type": "text", "text": "It is a covenant.\n\n" + REPORT}]}}]
    t.write_text("\n".join(json.dumps(x) for x in lines))
    _, turns = parse(t)
    assert turns[0]["answer"] == ["It is a covenant."]
