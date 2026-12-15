"""The API response cache: key rules, and the proxy against a fake upstream."""

from __future__ import annotations

import json

import httpx
import pytest
from fastapi.testclient import TestClient

from theo.llm import llmcache
from tests.theo_app import app, cache_db, configure, state

SSE = (b'event: message_start\ndata: {"type":"message_start"}\n\n'
       b'event: content_block_delta\ndata: {"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}\n\n'
       b'event: message_stop\ndata: {"type":"message_stop"}\n\n')


def body(question="What is justification?", date="2026-11-29", session="a", **extra):
    return json.dumps({
        "model": "claude-opus-5-5",
        "system": [{"type": "text", "text": f"You are… Today's date is {date}."}],
        "messages": [{"role": "user", "content": question}],
        "metadata": {"user_id": json.dumps({"session_id": session})},
        "stream": True, **extra}).encode()


H = {"anthropic-version": "2023-06-01"}


def test_key_ignores_metadata_and_date_but_nothing_else():
    k = llmcache.key("/v1/messages", body(), H)
    assert k == llmcache.key("v1/messages", body(session="b", date="2027-01-01"), H)
    assert k != llmcache.key("v1/messages", body("What is sanctification?"), H)
    assert k != llmcache.key("v1/messages", body(max_tokens=10), H)
    assert k != llmcache.key("v1/messages", body(), {**H, "anthropic-beta": "x"})
    assert llmcache.key("v1/messages/count_tokens", body(), H) is None
    assert llmcache.key("v1/messages", b"not json", H) is None


def test_complete():
    assert llmcache.complete("text/event-stream", SSE)
    assert not llmcache.complete("text/event-stream", SSE.split(b"event: message_stop")[0])
    assert llmcache.complete("application/json", b"{}")


@pytest.fixture
def proxy(tmp_path, monkeypatch):
    """The proxy with a temporary cache and a fake upstream that counts calls."""
    configure(monkeypatch, cache=True, data=tmp_path)
    calls = {"n": 0, "reply": SSE, "status": 200}

    def handler(request: httpx.Request) -> httpx.Response:
        calls["n"] += 1
        return httpx.Response(calls["status"], stream=httpx.ByteStream(calls["reply"]),
                              headers={"content-type": "text/event-stream"})

    monkeypatch.setattr(state.proxy, "keys", {"s1": {"user_id": 7, "chat": "c1", "kind": "answer"}, "s2": {}})
    monkeypatch.setattr(state.proxy, "http",
                        httpx.AsyncClient(transport=httpx.MockTransport(handler), base_url="https://up"))
    with TestClient(app) as c:
        yield c, calls


def post(c, sid="s1", **kw):
    return c.post(f"/llm/{sid}/v1/messages?beta=true", content=body(**kw), headers=H)


def test_unknown_paths_are_refused(proxy):
    c, calls = proxy
    assert post(c, sid="guess").status_code == 404 and calls["n"] == 0


def test_second_identical_request_is_replayed(proxy):
    c, calls = proxy
    state.proxy.stats.start_turn("s1")
    assert post(c).content == SSE and calls["n"] == 1
    r = post(c, session="other-run", date="2030-01-01")
    assert r.content == SSE and r.headers["x-theo-cache"] == "hit" and calls["n"] == 1
    assert state.proxy.stats.summary("s1") == "some"            # one miss, then one hit
    state.proxy.stats.start_turn("s1")
    post(c)
    assert state.proxy.stats.summary("s1") == "all"
    assert llmcache.info(cache_db())["entries"] == 1 and llmcache.info(cache_db())["hits"] == 2


def test_incomplete_or_failed_responses_are_not_stored(proxy):
    c, calls = proxy
    calls["reply"] = SSE.split(b"event: message_stop")[0]     # stream cut short
    post(c); post(c)
    assert calls["n"] == 2
    calls["reply"], calls["status"] = b'{"error":"overloaded"}', 529
    post(c, question="q2"); post(c, question="q2")
    assert calls["n"] == 4 and llmcache.info(cache_db())["entries"] == 0


def test_refresh_bypasses_and_replaces(proxy):
    c, calls = proxy
    post(c)
    state.proxy.stats.start_turn("s1", bypass=True)
    calls["reply"] = SSE.replace(b"Hi", b"Hello")
    assert post(c).content == calls["reply"] and calls["n"] == 2
    state.proxy.stats.start_turn("s1")
    assert b"Hello" in post(c).content and calls["n"] == 2     # the fresh answer replaced the old


def test_cache_off(proxy, monkeypatch):
    c, calls = proxy
    configure(monkeypatch, cache=False)
    post(c); post(c)
    assert calls["n"] == 2 and llmcache.info(cache_db())["entries"] == 0


def test_clear(proxy):
    c, _ = proxy
    post(c); post(c, question="q2")
    assert llmcache.clear(cache_db()) == 2 and llmcache.info(cache_db())["entries"] == 0
