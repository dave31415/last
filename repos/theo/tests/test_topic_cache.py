"""`st topic` keeps its results (st.topic_cache): the agent pages through a topic by running it
again, and a repeat is served from the saved copy — the same text, for the same reader."""

from __future__ import annotations

from dataclasses import replace
from types import SimpleNamespace

import pytest
from typer.testing import CliRunner

from st import topic_cache
from st import topics as T
from st.cli import app
from st.index import vectors as V
from st.settings import load


@pytest.fixture
def worked_out(monkeypatch, tmp_path):
    """T.find made deterministic and counted (the real one asks Jev)."""
    monkeypatch.setattr(topic_cache, "folder", lambda data: tmp_path / "topics")
    monkeypatch.setattr(V, "available", lambda index_db: True)
    calls = SimpleNamespace(n=0, failed=0)

    def find(db, judge, t, works, cats, tags, k, threshold):
        calls.n += 1
        hit = SimpleNamespace(node_id="hc.ld1.q1", work_id="hc", level="Question", words=120,
                              cite="Heidelberg Q. 1", path="Lord's Day 1 › Q. 1")
        return [(hit, 0.9)], calls.failed
    monkeypatch.setattr(T, "find", find)
    return calls


def run(*args, hide=""):
    settings = replace(load(), hidden=frozenset(hide.split(",")) if hide else frozenset())
    return CliRunner().invoke(app, ["topic", *args], obj=settings)


def test_a_repeat_is_served_from_the_saved_copy(worked_out):
    first = run("justification")
    assert first.exit_code == 0 and "hc.ld1.q1" in first.output
    again = run("justification")
    assert again.output == first.output and worked_out.n == 1
    run("justification", "-k", "5")                      # other options: worked out afresh
    assert worked_out.n == 2


def test_each_reader_has_their_own_copy(worked_out):
    run("justification")
    run("justification", hide="owen_perseverance")
    assert worked_out.n == 2


def test_an_incomplete_result_is_kept_only_briefly(worked_out, monkeypatch):
    worked_out.failed = 1
    first = run("justification")
    assert "Jev judgments failed" in first.output
    assert run("justification").output == first.output and worked_out.n == 1
    monkeypatch.setattr(topic_cache, "PARTIAL_SECONDS", -1)   # its time is up: tried again
    run("justification")
    assert worked_out.n == 2


def test_a_rebuilt_library_is_a_new_key(worked_out, monkeypatch):
    run("justification")
    monkeypatch.setattr(topic_cache, "_stamp", lambda p: 1.0)   # the index has changed
    run("justification")
    assert worked_out.n == 2
