"""theo.chat.session.Session against a fake Agent SDK client: streaming, progress notes, the final
answer with Sources linked, per-turn cost, errors, and draining a turn the browser abandoned."""

from __future__ import annotations

import asyncio

import pytest
from claude_agent_sdk import (AssistantMessage, ResultMessage, StreamEvent, TextBlock, ToolResultBlock,
                              ToolUseBlock, UserMessage)

from st.index.database import IndexDb
from theo.store import AppDb, CacheDb, UsageDb
import theo.chat.session as agent
import theo.chat.sessions as chats
from theo.chat.reply import covered
from theo.chat.links import NODE_LINK
from theo.llm.llmproxy import Proxy
from st.settings import load

PROXY = Proxy("http://127.0.0.1:8000/llm", "https://api.example")     # the API pass-through, never called
INDEX = IndexDb(load().index_db)                      # the fixture library's index


class FakeClient:
    """Plays scripted turns. Each query() queues the next turn's messages; receive_response()
    yields from the queue up to and including a ResultMessage, as the SDK does."""

    turns: list[list] = []

    def __init__(self, options=None):
        self.options = options
        self.queue: list = []
        self.queries: list[str] = []
        self.interrupts = 0

    async def connect(self):
        pass

    async def disconnect(self):
        pass

    async def query(self, text):
        self.queries.append(text)
        self.queue += FakeClient.turns.pop(0)

    async def interrupt(self):
        self.interrupts += 1

    async def receive_response(self):
        while self.queue:
            msg = self.queue.pop(0)
            yield msg
            if isinstance(msg, ResultMessage):
                return


@pytest.fixture(autouse=True)
def fake_sdk(monkeypatch):
    monkeypatch.setattr(agent, "ClaudeSDKClient", FakeClient)
    FakeClient.turns = []


def delta(text):
    return StreamEvent(uuid="u", session_id="s", event={"type": "content_block_delta",
                                                         "delta": {"type": "text_delta", "text": text}})


def result(total, error=False):
    return ResultMessage(subtype="error" if error else "success", duration_ms=1, duration_api_ms=1,
                         is_error=error, num_turns=1, session_id="conv-1", total_cost_usd=total,
                         result="it broke" if error else None)


def turn(answer, total, cmd="uv run st read hc.ld1.q1", note="Let me look that up."):
    return [
        delta(note),
        AssistantMessage([TextBlock(note), ToolUseBlock("t1", "Bash", {"command": cmd})], model="m"),
        UserMessage([ToolResultBlock("t1", "# Q. 1 …\nCite as: HC Q. 1 (LD 1)\n\nThat I …")]),
        delta(answer),
        AssistantMessage([TextBlock(answer)], model="m"),
        result(total),
    ]


def collect(session, text):
    async def go():
        return [ev async for ev in session.ask(text)]
    return asyncio.run(go())


SOURCES_LINE = ("*The Heidelberg Catechism* — Lord’s Day 1 › Q. 1. What is thy only comfort in life "
                "and death? (HC Q. 1 (LD 1))")


def test_a_turn_streams_then_finishes_with_linked_sources(tmp_path):
    answer = f"Our only comfort is that we belong to Christ.\n\n**Sources**\n- {SOURCES_LINE}"
    FakeClient.turns = [turn(answer, 0.12)]
    s = agent.Session(PROXY, AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX)
    events = collect(s, "What is our only comfort?")
    kinds = [e["type"] for e in events]
    assert kinds == ["text", "reset", "activity", "result", "text", "done"]
    assert events[2]["label"] == "Reading HC Q. 1 (LD 1)"
    done = events[-1]
    assert "Let me look that up" not in done["answer"]                 # the progress note is dropped
    assert f"({NODE_LINK}hc.ld1.q1)" in done["answer"]
    assert done["read"] == [{"id": "hc.ld1.q1", "line": SOURCES_LINE}]
    assert done["cost_usd"] == pytest.approx(0.12) and done["conversation"] == "conv-1"
    assert done["error"] is None and not s.busy and not s.dirty


def test_cost_is_per_turn_not_the_running_total(tmp_path):
    FakeClient.turns = [turn("One.", 0.12), turn("Two.", 0.30)]
    s = agent.Session(PROXY, AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX)
    collect(s, "First?")
    assert collect(s, "Second?")[-1]["cost_usd"] == pytest.approx(0.18)
    assert s.questions == ["First?", "Second?"]


def test_an_error_result_is_reported(tmp_path):
    FakeClient.turns = [[delta("Hm"), result(0.01, error=True)]]
    assert collect(agent.Session(PROXY, AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX), "Q?")[-1]["error"] == "it broke"


def test_an_abandoned_turn_is_drained_before_the_next(tmp_path):
    FakeClient.turns = [turn("Old answer.", 0.10), turn("New answer.", 0.25)]
    s = agent.Session(PROXY, AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX)

    async def go():
        gen = s.ask("First?")
        await gen.__anext__()                 # the browser reads one event, then leaves
        await gen.aclose()
        assert s.dirty
        return [ev async for ev in s.ask("Second?")]

    events = asyncio.run(go())
    assert s.client.interrupts == 1           # the old turn was interrupted and read to its end
    assert events[-1]["answer"] == "New answer."
    assert not s.dirty and not s.lock.locked()


def test_stop_marks_the_turn_interrupted(tmp_path):
    FakeClient.turns = [turn("A.", 0.1)]
    s = agent.Session(PROXY, AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX)
    asyncio.run(s.interrupt())                # before connecting: nothing to send yet
    assert s.interrupted and s.client.interrupts == 0
    collect(s, "Q?")
    assert not s.interrupted                  # a new turn clears it


def test_a_readers_chat_hides_works_and_has_no_read_tool(tmp_path):
    from theo.accounts import User
    s = chats.Sessions(PROXY).new(AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX, user=User(7, "ben", "Ben", "friend"))
    opts = s.client.options
    assert "wcf" in opts.env["ST_HIDE"].split(",") and "grudem" in opts.env["ST_HIDE"].split(",")
    assert "Read" not in opts.tools
    prompt = opts.system_prompt["append"]
    assert "not a developer" in prompt and "`wcf` → `wcf1647`" in prompt
    assert opts.env["ANTHROPIC_BASE_URL"].endswith(s.key) and s.key != s.id
    owner = chats.Sessions(PROXY).new(AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX, user=User(1, "me", "Me", "owner"))
    assert "Read" in owner.client.options.tools and "not a developer" not in owner.client.options.system_prompt.get("append", "")
    assert set(owner.client.options.env["ST_HIDE"].split(",")) == {"wcf1647", "wsc1647", "wlc1647"}


def test_an_idle_chat_is_suspended_and_resumes_its_conversation(monkeypatch, tmp_path):
    FakeClient.turns = [turn("One.", 0.12), turn("Two.", 0.05)]
    sessions = chats.Sessions(PROXY)
    s = sessions.new(AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX)
    collect(s, "First?")
    first = s.client
    s.last_used -= chats.SUSPEND_SECONDS + 1
    asyncio.run(sessions.reap())
    assert s.suspended and not s.connected and s.id in sessions.by_id      # process gone, chat kept
    done = collect(s, "Second?")[-1]
    assert s.client is not first and s.client.options.resume == "conv-1"  # same conversation
    assert done["answer"] == "Two." and done["cost_usd"] == pytest.approx(0.05)
    s.last_used -= chats.IDLE_SECONDS + 1
    asyncio.run(sessions.reap())
    assert s.id not in sessions.by_id


def test_each_answer_records_where_its_time_went(monkeypatch, tmp_path):
    FakeClient.turns = [turn("Done.", 0.1)]
    s = chats.Sessions(PROXY).new(AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX)
    done = collect(s, "Q?")[-1]
    t = done["timing"]
    assert set(t) == {"total", "start", "model", "tools", "turns", "tool_calls"}
    assert t["tool_calls"] == 1 and t["turns"] == 1 and t["model"] == 0.0 and t["total"] >= t["tools"] >= 0
    row = AppDb(tmp_path).connect().execute("SELECT kind, tool_calls, cached FROM answer_times").fetchone()
    assert tuple(row) == ("answer", 1, "none")


def test_an_answer_outlives_the_connection_and_can_be_picked_up_again():
    """A phone that moves from Wi-Fi to mobile data drops the stream mid-answer: the answer runs
    on, and a reconnecting browser is sent the events it missed (theo.routes.chat.Turn)."""
    from theo.routes.chat import Turn

    async def answer():
        for i in range(4):
            await asyncio.sleep(0.01)
            yield {"type": "text", "text": f"part {i} "}
        yield {"type": "done", "answer": "all of it", "error": None}

    async def go():
        t = Turn(answer())
        first = []
        async for ev in t.follow(0):          # the browser reads two events, then loses its connection
            first.append(ev)
            if len(first) == 2:
                break
        assert not t.task.done()              # the answer was not stopped
        rest = [ev async for ev in t.follow(len(first))]
        assert [e.get("text") for e in first + rest[:-1]] == [f"part {i} " for i in range(4)]
        assert rest[-1]["answer"] == "all of it"
        assert [ev async for ev in t.follow(4)] == [rest[-1]]   # asked again after it finished
        assert [ev async for ev in t.follow(5)] == []

        async def broken():
            yield {"type": "text", "text": "Hm"}
            raise RuntimeError("the process died")
        t = Turn(broken())
        evs = [ev async for ev in t.follow(0)]
        assert evs[-1]["type"] == "done" and "the process died" in evs[-1]["error"]

        async def silent():                   # no 'done' of its own: one is added, so the browser knows
            yield {"type": "text", "text": "Hm"}
        t = Turn(silent())
        assert [ev async for ev in t.follow(0)][-1] == {
            "type": "done", "answer": "", "read": [], "cost_usd": None, "cached": "none", "error": None}
    asyncio.run(go())


def test_a_quiet_answer_sends_heartbeats():
    """Long tool calls can leave a stream silent; blank lines keep a phone's browser from taking
    that for a dead connection."""
    from theo.routes.chat import Turn

    async def slow():
        await asyncio.sleep(0.12)
        yield {"type": "done", "answer": "", "error": None}

    async def go():
        evs = [ev async for ev in Turn(slow()).follow(0, heartbeat=0.05)]
        assert evs[:2] == [None, None] and evs[-1]["type"] == "done"
    asyncio.run(go())


def test_tool_time_counts_overlapping_calls_once():
    assert covered([]) == 0
    assert covered([(0, 4), (1, 3), (2, 6), (10, 11)]) == 7      # 0–6 and 10–11
    assert covered([(5, 6), (0, 1)]) == 2


@pytest.fixture
def records(monkeypatch, tmp_path):
    """A fresh app.db and conversations folder; returns a function listing the answer records."""
    import st.conversation as C
    monkeypatch.setattr(C, "CONV_DIR", tmp_path / "conversations")
    monkeypatch.setattr(C, "SESSIONS", tmp_path / "conversations" / ".sessions.json")
    monkeypatch.setattr(C, "HOOK_ERRORS", tmp_path / "hook-errors.log")

    def rows():
        with AppDb(tmp_path).connect() as db:
            return [dict(r) for r in db.execute("SELECT outcome, error, session, saved FROM answer_times ORDER BY at")]
    return rows


def test_a_saved_conversation_is_recorded_as_saved(records, tmp_path):
    conv = tmp_path / "conversations"
    conv.mkdir()
    (conv / ".sessions.json").write_text('{"conv-1": "2026-12-08-q.md"}')
    (conv / "2026-12-08-q.md").write_text("# Q")                 # as the Stop hook writes it
    FakeClient.turns = [turn("An answer.", 0.1)]
    assert collect(agent.Session(PROXY, AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX), "Q?")[-1]["saved"] is True
    assert records() == [{"outcome": "ok", "error": None, "session": "conv-1", "saved": 1}]


def test_an_unsaved_conversation_is_reported_with_the_hooks_error(records, tmp_path):
    (tmp_path / "hook-errors.log").write_text("2026-12-08 03:15:56 session ? save-conversation: JSONDecodeError(…)\n")
    FakeClient.turns = [turn("An answer.", 0.1)]
    done = collect(agent.Session(PROXY, AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX), "Q?")[-1]
    assert done["saved"] is False and done["error"] is None      # the answer itself is fine
    (r,) = records()
    assert r["outcome"] == "ok" and r["saved"] == 0 and "JSONDecodeError" in r["error"]
    from theo.llm import costs
    report = costs.problems(AppDb(tmp_path))
    assert report["unsaved"] == 1 and report["problems"][0]["what"] == "Not saved"


def test_errors_and_stops_are_recorded(records, tmp_path):
    FakeClient.turns = [[delta("Hm"), result(0.01, error=True)], turn("Half an answer", 0.2)]
    s = agent.Session(PROXY, AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX)
    collect(s, "Q?")
    s.interrupted = True                                          # as if Stop was pressed during it

    async def stopped():
        s.lock = asyncio.Lock()
        out = []
        async for ev in s.ask("Q2?"):
            s.interrupted = True
            out.append(ev)
        return out
    asyncio.run(stopped())
    assert [(r["outcome"], r["error"], r["saved"]) for r in records()] == [("error", "it broke", None),
                                                                          ("stopped", None, None)]


def test_an_answer_that_crashes_is_still_recorded(records, tmp_path):
    s = agent.Session(PROXY, AppDb(tmp_path), UsageDb(tmp_path), CacheDb(tmp_path), INDEX)

    async def broken(text):
        raise RuntimeError("the agent's process died")
    s.client.query = broken
    with pytest.raises(RuntimeError):
        collect(s, "Q?")
    (r,) = records()
    assert r["outcome"] == "error" and r["error"] == "RuntimeError: the agent's process died"
    assert not s.busy


def test_log_lines_name_the_chat_and_session():
    import logging
    from theo import log as theo_log

    async def go():                                               # an answer's own task
        theo_log.begin("3f2a91c0aaaa", None)
        theo_log.set_session("114f9b49-4a74")
        rec = logging.LogRecord("theo.agent", logging.INFO, __file__, 1, "answer ok", None, None)
        return theo_log._Formatter(theo_log.FORMAT).format(rec)
    assert "theo.agent [chat 3f2a91c0 · session 114f9b49] answer ok" in asyncio.run(go())
    rec = logging.LogRecord("theo.api", logging.INFO, __file__, 1, "started", None, None)
    assert "theo.api started" in theo_log._Formatter(theo_log.FORMAT).format(rec)   # outside an answer
