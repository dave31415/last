"""One Agent SDK session per browser chat, run exactly as study mode runs in the terminal.

The session starts in study/ and loads that folder's project settings. So study/CLAUDE.md, the
research-question skill, the permissions (only `uv run st …`) and the Stop hook that saves the
conversation to conversations/ all apply unchanged.

ask() yields plain dict events for the browser:
  {"type": "text", "text": ...}          a piece of the reply as it streams
  {"type": "reset"}                      the text so far was a progress note before a lookup
  {"type": "activity", "label", "tool", "detail"}   a tool call (label is for regular users)
  {"type": "result", "detail"}           the start of a tool's output (for the details view)
  {"type": "done", "answer", "read", "cost_usd", "error", "cached", "conversation", "settings"}
      the final answer, Sources linked; cached is "all" if every API call came from the response
      cache, "some" or "none"; conversation is the Claude Code session ID, which can be resumed
      later; settings is the reader's settings for this chat, in words ([[name, value], ...]);
      saved is False if the conversation should have been saved and wasn't (None: no save was due)

Every answer's outcome is recorded (theo.llm.costs.record_answer: the owner's admin page) and logged
(theo.log), with its chat and Claude Code session, including answers that fail with an exception.
"""

from __future__ import annotations

import asyncio
import contextlib
import logging
import time
import uuid

from claude_agent_sdk import (
    ClaudeSDKClient,
    ResultMessage,
)

from st import conversation
from st.index.database import IndexDb
from theo.llm import costs, llmcache
from theo.chat import usage
from theo.llm.llmproxy import Proxy
from theo import log as theo_log
from theo.chat.reply import Reply, covered, outcome_of
from theo.reader.prefs import Prefs, describe, prompt_addition
from theo.chat.options import READER, agent_options, alternatives_note
from theo.chat.conversations import conversations_dir, saved_sessions
from theo.chat.sources import finish, open_index
from theo.store import AppDb, CacheDb, UsageDb


# After an answer, how long to wait for the Stop hook to have saved the conversation.
SAVE_WAIT = 3.0


log = logging.getLogger("theo.agent")


class Session:
    def __init__(self, proxy: Proxy, app_db: AppDb, usage_db: UsageDb, cache_db: CacheDb, index_db: IndexDb,
                 resume: str | None = None, prefs: Prefs | None = None,
                 hidden: frozenset[str] = frozenset(), reader: bool = False) -> None:
        """proxy: this server's API pass-through (theo.llm.llmproxy). app_db, usage_db,
        cache_db: Theo's databases (theo.store).
        index_db: the library's index (theo.settings). resume: a Claude Code session
        ID to continue (its earlier turns are the context). hidden, reader: see agent_options; a reader
        also gets answers in plain language (READER)."""
        self.id = uuid.uuid4().hex
        self.proxy = proxy
        self.app_db, self.usage_db, self.cache_db, self.index_db = app_db, usage_db, cache_db, index_db
        # The API pass-through path; never leaves the server. Its entry says whose calls they are.
        self.key = proxy.register(chat=self.id, user_id=None, kind="answer")
        self.resumed = resume
        self.conversation: str | None = resume
        self.prefs = prefs
        self.hidden = frozenset(hidden)
        # Appended to the study prompt: who the reader is, their preferences, the hidden usage report.
        append = "\n\n".join(x for x in (READER if reader else "", alternatives_note(self.hidden),
                                          prompt_addition(prefs),
                                          usage.INSTRUCTION if usage.report_enabled() else "") if x)
        self._append, self._reader = append, reader
        self.settings = describe(prefs)       # shown under each answer, and saved with it
        self.client = ClaudeSDKClient(options=agent_options(proxy.url(self.key), resume, append, self.hidden, reader,
                                                       self.settings))
        self.lock = asyncio.Lock()
        self.connected = False
        self.suspended = False     # its process was shut down while idle; restart it from the transcript
        self.last_used = time.monotonic()
        self.questions: list[str] = []
        self.busy = False          # claimed by the API before a reply starts streaming
        self.interrupted = False   # Stop was pressed during the current turn
        self.dirty = False         # a turn was abandoned midway; its leftovers must be drained
        self.cost_total = 0.0      # Claude Code reports the chat's running cost; we report per turn
        self.user = None           # set by Sessions.new
        self.turn_started: float | None = None
        self.turn = None           # the latest answer (theo.routes.chat.Turn), kept for reconnecting

    async def close(self) -> None:
        self.proxy.release(self.key)
        if self.connected:
            try:
                await self.client.disconnect()
            finally:
                self.connected = False

    async def suspend(self) -> None:
        """Shut down the idle Claude Code process to free its memory. The chat goes on: the next
        question starts a new process that resumes the conversation from its transcript."""
        if not self.connected or self.lock.locked():
            return
        try:
            await self.client.disconnect()
        finally:
            self.connected = False
            self.suspended = True
            self.dirty = False

    async def interrupt(self) -> None:
        self.interrupted = True
        if self.connected:
            await self.client.interrupt()

    async def _drain(self) -> None:
        """Finish off a turn that was abandoned (the browser left mid-reply), so its remaining
        messages aren't read as the next turn's."""
        with contextlib.suppress(Exception):
            await self.client.interrupt()
            async for _ in self.client.receive_response():
                pass
        self.dirty = False

    async def ask(self, text: str, refresh: bool = False, kind: str = "answer"):
        """refresh: skip the response cache for this turn (fresh answers replace the cached ones).
        kind: what the turn is for, in the cost log (answer, deeper, refresh, restore)."""
        self.proxy.keys.get(self.key, {})["kind"] = kind
        async with self.lock:
            theo_log.begin(self.id, self.conversation)
            t0 = time.monotonic()
            try:
                async for ev in self._ask(text, refresh):
                    yield ev
            except Exception as e:
                log.exception("answer failed")
                self._record({"total": round(time.monotonic() - t0, 1)}, None, "none", "error",
                             f"{type(e).__name__}: {e}", None)
                raise
            finally:
                self.busy = False

    def _record(self, timing: dict, cost: float | None, cached: str, outcome: str,
                error: str | None, saved: bool | None) -> None:
        try:
            costs.record_answer(self.app_db, self.proxy.keys.get(self.key) or {}, timing, cost, cached, outcome=outcome,
                                error=error, session=self.conversation, saved=saved)
        except Exception:                            # the record must never break an answer
            log.exception("answer record failed")

    async def _start(self) -> None:
        """Connect to the Claude Code process, starting a new one that resumes the conversation if
        the last was shut down while idle."""
        if self.connected:
            return
        if self.suspended:
            self.client = ClaudeSDKClient(options=agent_options(self.proxy.url(self.key), self.conversation,
                                                                self._append, self.hidden, self._reader,
                                                                self.settings))
            self.suspended = False
            self.cost_total = 0.0       # the new process counts its cost from zero
        await self.client.connect()
        self.connected = True

    def _finished(self, msg: ResultMessage) -> tuple[float | None, str | None]:
        """Take in the agent's closing message: the conversation's ID and the chat's running cost.
        Returns (this turn's cost, its error)."""
        self.conversation = msg.session_id or self.conversation
        theo_log.set_session(self.conversation)
        if self.conversation:                 # its cached responses, deleted with it
            with contextlib.suppress(Exception):
                llmcache.tag(self.cache_db, self.id, self.conversation)
        cost = None
        if msg.total_cost_usd is not None:   # a running total for the whole chat
            cost = max(0.0, msg.total_cost_usd - self.cost_total)
            self.cost_total = msg.total_cost_usd
        return cost, (msg.result or msg.subtype) if msg.is_error else None

    def _log_usage(self, text: str, reply: Reply, cost: float | None, answer: str, report) -> None:
        try:
            usage.record(self.usage_db, conversation=self.conversation, question=text,
                         prefs=self.prefs.model_dump() if self.prefs else None,
                         cost=None if cost is None else max(0.0, cost), answer=answer,
                         report=report, calls=reply.outputs, commands=reply.commands)
        except Exception:                       # logging must never break an answer
            log.exception("usage log failed")

    async def _ask(self, text: str, refresh: bool):
        t0 = time.monotonic()
        wall0 = time.time()                   # to tell a conversation saved by this turn's Stop hook
        self.last_used = t0
        self.turn_started = t0                # for Right now in the owner's Usage
        self.interrupted = False
        if self.dirty:
            await self._drain()
        self.questions.append(text)
        self.proxy.stats.start_turn(self.key, bypass=refresh)
        await self._start()
        started = time.monotonic() - t0       # starting (or resuming) the Claude Code process
        reply = Reply(open_index(self.index_db, self.hidden))
        api_seconds, turns, cost, error = None, None, None, None
        await self.client.query(text)
        self.dirty = True          # until the whole response has been read
        async for msg in self.client.receive_response():
            if isinstance(msg, ResultMessage):
                api_seconds = msg.duration_api_ms / 1000 if msg.duration_api_ms is not None else None
                turns = msg.num_turns
                cost, error = self._finished(msg)
            for ev in reply.read(msg):
                yield ev
        self.dirty = False
        self.last_used = time.monotonic()
        cached = self.proxy.stats.summary(self.key)
        tail = reply.hide.flush()
        if tail:
            yield {"type": "text", "text": tail}
        shown_answer, report = usage.split_report("\n\n".join(reply.answer))
        if reply.outputs and cached != "all":      # a replay from the cache was logged the first time
            self._log_usage(text, reply, cost, shown_answer, report)
        if cached == "all":
            cost = 0.0          # Claude Code prices replayed responses as if they were new
        # Where the time went: starting the process, the model (Claude Code's time waiting on the API),
        # the tools (st commands), and the rest (Claude Code's own work, hooks, the network).
        total = time.monotonic() - t0
        timing = {"total": round(total, 1), "start": round(started, 1), "model": round(api_seconds, 1)
                  if api_seconds is not None else None, "tools": round(covered(reply.tool_spans), 1), "turns": turns,
                  "tool_calls": reply.tool_calls}
        outcome = outcome_of(error, self.interrupted, shown_answer)
        # The Stop hook saves the conversation once the answer is written; nothing reports its
        # failures, so check the file was written by this turn.
        saved = await saved_since(self.conversation, wall0) if outcome == "ok" and self.conversation else None
        if saved is False:
            error = conversation.hook_error(wall0) or "the Stop hook wrote nothing"
            log.error("conversation not saved: %s", error)
        self._record(timing, cost, cached, outcome, error, saved)
        level = logging.INFO if outcome in ("ok", "stopped") else logging.WARNING
        log.log(level, "%s %s in %.1fs (model %ss, tools %.1fs, %d tool calls), $%s, cache %s%s",
                self.proxy.keys.get(self.key, {}).get("kind", "answer"), outcome, total, timing["model"],
                timing["tools"], reply.tool_calls, "?" if cost is None else f"{cost:.3f}", cached,
                f": {error}" if outcome == "error" else "")
        yield {"type": "done", "cost_usd": cost, "error": error if outcome == "error" else None,
               "cached": cached, "timing": timing, "conversation": self.conversation,
               "settings": self.settings, "saved": saved,
               **finish(shown_answer, reply.commands, reply.db, reply.outputs)}


async def saved_since(session_id: str, since: float) -> bool:
    """Was the session's conversation file written at or after `since` (time.time())? Waits up to
    SAVE_WAIT seconds for the Stop hook to finish."""
    deadline = time.monotonic() + SAVE_WAIT
    while True:
        name = saved_sessions().get(session_id)
        if name:
            with contextlib.suppress(OSError):
                if (conversations_dir() / name).stat().st_mtime >= since - 1:
                    return True
        if time.monotonic() >= deadline:
            return False
        await asyncio.sleep(0.2)
