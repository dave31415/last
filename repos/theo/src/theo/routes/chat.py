"""Chats: sessions, questions and their streamed answers, Stop, Go deeper, Terse summaries,
refreshing a cached turn, and the saved conversations.

An answer runs on the server whatever happens to the connection that asked for it (a phone moving
from Wi-Fi to mobile data drops it): its events are kept (Turn), and the browser fetches the rest
from where it broke off (GET /api/sessions/{sid}/events?after=N). Only Stop ends an answer early."""

from __future__ import annotations

import asyncio
import json
import logging
import re
import time

from fastapi import APIRouter, Depends, HTTPException, Query
from fastapi.responses import StreamingResponse
from pydantic import BaseModel, Field

from theo import accounts
from st.index.database import IndexDb
from theo.chat import forget, saved, search
from theo.chat import summarize as summarizer
from theo.accounts import User
from theo.chat.conversations import conversations_dir, resumable, saved_sessions
from theo.chat.sessions import Sessions
from theo.chat.sources import open_index
from theo.reader.prefs import Prefs
from theo.routes.auth import app_db, cache_db, usage_db, app_index_db, app_settings, app_state, current_user, hidden_for
from theo.settings import Settings
from theo.state import AppState
from theo.store import AppDb, CacheDb, UsageDb

router = APIRouter(dependencies=[Depends(current_user)])
log = logging.getLogger("theo.chat")
CONV_NAME = re.compile(r"^[\w.-]+\.md$")


class Message(BaseModel):
    text: str


class NewSession(BaseModel):
    resume: str | None = None     # a saved conversation's session ID
    prefs: Prefs | None = None    # answer preferences, applied for the whole chat


class Deeper(BaseModel):
    question: str


class Summarize(BaseModel):
    text: str = Field(max_length=60_000)
    audience: str = ""        # Settings › About you; picks a fixed line for the summarizer, if any
    # The answer's conversation (Claude Code session) and question: the summary is kept with it.
    conversation: str | None = Field(None, max_length=100)
    question: str | None = Field(None, max_length=5000)


class Refresh(BaseModel):
    turn: int
    question: str        # must match that turn, so a stale page can't refresh the wrong one


def _session(sessions: Sessions, sid: str, user: User):
    s = sessions.get(sid)
    if not s or (s.user is not None and s.user.id != user.id):
        raise HTTPException(404, "No such chat session (it may have expired). Start a new chat.")
    return s


def _room(app: AppDb, sessions: Sessions) -> None:
    """Refuse a new answer while as many are running as the admin page allows (Answers at once),
    so the server's memory is never overcommitted."""
    if sessions.active() >= accounts.limit(app, "max_active"):
        raise HTTPException(503, "Theo is busy answering other questions. Please try again in a minute.")


async def _one_device(sessions: Sessions, conversation: str | None, but=None) -> None:
    """A conversation is answered on one device at a time: two Claude Code processes writing the
    same transcript would muddle it. A chat on it that is answering elsewhere refuses this one; an
    idle one is put to sleep, and its next question resumes from the transcript (with this
    device's turns in it)."""
    others = sessions.sharing(conversation, but)
    if any(s.busy or s.lock.locked() for s in others):
        raise HTTPException(409, "This conversation is being answered on another device. Continue it there, "
                                 "or start a new chat.")
    for s in others:
        await s.suspend()


def _spend(app: AppDb, user: User, kind: str) -> None:
    """Count a question against the user's quota, or refuse it: on the trial, its free questions
    in all; once approved, the daily limit."""
    a = accounts.allowance(app, user)
    if a["limit"] is not None and a["used"] >= a["limit"]:
        if a["kind"] == "trial":
            who = accounts.owner(app)
            raise HTTPException(429, f"You've used your {a['limit']} free questions. "
                                     f"{who.name if who else 'The owner'} has been asked to approve your account; "
                                     "you can carry on asking once that's done.")
        raise HTTPException(429, f"You've reached today's limit of {a['limit']} questions. "
                                 "It resets 24 hours after your earlier questions.")
    if user.id:                                   # not the local owner of `theo serve --no-auth`
        accounts.use_question(app, user, kind)


async def _owned(app: AppDb, events, user: User):
    """Pass the events through, recording which user a chat's conversation belongs to."""
    async for ev in events:
        if ev.get("type") == "done" and ev.get("conversation") and user.id:
            accounts.record_chat(app, ev["conversation"], user)
        yield ev


def _mine(session_id: str | None, user: User, owners: dict[str, int]) -> bool:
    """Is this saved conversation the user's? Conversations from before accounts (or from study
    mode in the terminal) belong to the owner."""
    who = owners.get(session_id or "")
    return who == user.id if who is not None else user.is_owner


@router.post("/api/sessions")
async def new_session(req: NewSession | None = None, user: User = Depends(current_user),
                      state: AppState = Depends(app_state), app: AppDb = Depends(app_db),
                      usage: UsageDb = Depends(usage_db), cache: CacheDb = Depends(cache_db),
                      index_db: IndexDb = Depends(app_index_db)):
    sessions = state.sessions
    resume = req.resume if req else None
    if resume and (not resumable(resume) or not _mine(resume, user, accounts.chat_users(app))):
        raise HTTPException(404, "That conversation can't be continued (its transcript is missing).")
    if resume:
        await _one_device(sessions, resume)
    return {"id": sessions.new(app, usage, cache, index_db, resume, req.prefs if req else None, user=user).id}


@router.post("/api/sessions/{sid}/messages")
async def send(sid: str, msg: Message, user: User = Depends(current_user), state: AppState = Depends(app_state),
               app: AppDb = Depends(app_db)):
    sessions = state.sessions
    s = _session(sessions, sid, user)
    if not msg.text.strip():
        raise HTTPException(400, "Empty message")
    if s.busy or s.lock.locked():
        raise HTTPException(409, "Still answering the last question")
    await _one_device(sessions, s.conversation, but=s)
    _room(app, sessions)
    _spend(app, user, "answer")
    s.busy = True                                # claimed now, so a double submit gets 409
    return _start(s, _owned(app, s.ask(msg.text), user))


def _done(error: str | None) -> dict:
    return {"type": "done", "answer": "", "read": [], "cost_usd": None, "cached": "none", "error": error}


class Turn:
    """One answer, running as a task of its own: not cancelled when the browser's connection drops,
    and keeping its events so a browser that reconnects can be sent the rest. It always ends with
    a 'done' event (an error becomes one)."""

    def __init__(self, events) -> None:
        self.events: list[dict] = []
        self.finished = False
        self._changed = asyncio.Condition()
        self.task = asyncio.create_task(self._run(events))

    async def _add(self, ev: dict) -> None:
        async with self._changed:
            self.events.append(ev)
            self._changed.notify_all()

    async def _run(self, events) -> None:
        try:
            async for ev in events:
                await self._add(ev)
        except Exception as e:                       # report it to the browser, keep the server up
            log.warning("answer ended with %s: %s", type(e).__name__, e)
            await self._add(_done(f"{type(e).__name__}: {e}"))
        finally:
            if not any(ev.get("type") == "done" for ev in self.events[-1:]):
                await self._add(_done(None))
            async with self._changed:
                self.finished = True
                self._changed.notify_all()

    async def follow(self, after: int = 0, heartbeat: float | None = None):
        """The events from number `after` on (0: all), then each new one, until the answer is done.
        heartbeat: yield None after that many seconds without an event."""
        i = after
        while True:
            async with self._changed:
                try:
                    await asyncio.wait_for(
                        self._changed.wait_for(lambda: len(self.events) > i or self.finished), heartbeat)
                except TimeoutError:
                    new: list[dict | None] = [None]
                    done = False
                else:
                    new, done = list(self.events[i:]), self.finished
            if new == [None]:
                yield None
                continue
            for ev in new:
                yield ev
            i += len(new)
            if done and i >= len(self.events):
                return


def _start(s, events) -> StreamingResponse:
    """Run an answer as a Turn on chat s, and stream its events as NDJSON."""
    s.turn = Turn(events)
    return _stream(s.turn, 0)


HEARTBEAT = 15.0   # seconds; the browser counts a stream silent for 45 as a dead connection


def _stream(turn: Turn, after: int) -> StreamingResponse:
    async def lines():
        async for ev in turn.follow(after, heartbeat=HEARTBEAT):
            yield "\n" if ev is None else json.dumps(ev) + "\n"     # a blank line: still here
    return StreamingResponse(lines(), media_type="application/x-ndjson")


@router.get("/api/sessions/{sid}/events")
async def more_events(sid: str, after: int = Query(0, ge=0), user: User = Depends(current_user),
                      state: AppState = Depends(app_state)):
    """The rest of the chat's latest answer, from event number `after` on: for a browser whose
    connection dropped while it was streaming."""
    s = _session(state.sessions, sid, user)
    if s.turn is None:
        raise HTTPException(404, "This chat has no answer to continue.")
    return _stream(s.turn, min(after, len(s.turn.events)))


DEEPER = ("Go deeper on my question: \"{q}\". Give it a thorough look across the library (use the "
          "research-question skill), building on what you have already read, and write the full answer.")


@router.post("/api/sessions/{sid}/deeper")
async def deeper(sid: str, req: Deeper, user: User = Depends(current_user), state: AppState = Depends(app_state),
                 app: AppDb = Depends(app_db)):
    """The thorough answer to a question already answered, asked as a follow-up in the same chat
    so it builds on what was read. Slower and dearer, so only on request."""
    s = _session(state.sessions, sid, user)
    if s.busy or s.lock.locked():
        raise HTTPException(409, "Still answering the last question")
    await _one_device(state.sessions, s.conversation, but=s)
    _room(app, state.sessions)
    _spend(app, user, "deeper")
    s.busy = True
    return _start(s, _owned(app, s.ask(DEEPER.format(q=req.question.strip()[:500]), kind="deeper"), user))


@router.post("/api/summarize")
async def summarize(req: Summarize, user: User = Depends(current_user), state: AppState = Depends(app_state),
                    app: AppDb = Depends(app_db)):
    if not req.text.strip():
        raise HTTPException(400, "Nothing to summarize")
    out = await summarizer.summarize(state.proxy, req.text, user_id=user.id, audience=req.audience)
    if req.conversation and req.question and out["text"] and _mine(req.conversation, user, accounts.chat_users(app)):
        summarizer.keep(app, req.conversation, req.question, out)
    return out


@router.post("/api/sessions/{sid}/refresh")
async def refresh(sid: str, req: Refresh, user: User = Depends(current_user), state: AppState = Depends(app_state),
                  app: AppDb = Depends(app_db), usage: UsageDb = Depends(usage_db), cache: CacheDb = Depends(cache_db),
                  index_db: IndexDb = Depends(app_index_db)):
    """Answer turn `turn` again, fresh. A new chat replays the earlier questions (from the cache,
    so quickly and at no cost) and then asks that one without the cache. Later turns are dropped."""
    sessions = state.sessions
    old = _session(sessions, sid, user)
    if old.resumed:
        raise HTTPException(409, "Answers in a continued conversation can't be refreshed yet.")
    if old.busy or old.lock.locked():
        raise HTTPException(409, "Still answering the last question")
    if not 0 <= req.turn < len(old.questions) or old.questions[req.turn] != req.question:
        raise HTTPException(409, "This chat has changed on the server, so that answer can't be refreshed. "
                                 "Ask the question again in a new chat.")
    _room(app, sessions)
    _spend(app, user, "refresh")
    questions = old.questions[:req.turn + 1]
    new = sessions.new(app, usage, cache, index_db, prefs=old.prefs, user=user)   # the same preferences as the chat it replaces
    new.busy = True
    await sessions.drop(sid)

    async def events():
        yield {"type": "session", "id": new.id}
        for i, q in enumerate(questions[:-1]):
            yield {"type": "activity", "tool": "", "detail": q,
                   "label": f"Restoring the conversation ({i + 1} of {len(questions) - 1})"}
            async for ev in new.ask(q, kind="restore"):
                if ev["type"] == "done" and ev.get("error"):
                    raise RuntimeError(f"while restoring the conversation: {ev['error']}")
            if new.interrupted:                  # Stop pressed: don't go on to a fresh, paid answer
                yield _done("Stopped before the answer was refreshed.")
                return
            new.busy = True                      # ask() releases it after each turn
        async for ev in new.ask(questions[-1], refresh=True, kind="refresh"):
            yield ev

    return _start(new, _owned(app, events(), user))


@router.post("/api/sessions/{sid}/interrupt")
async def interrupt(sid: str, user: User = Depends(current_user), state: AppState = Depends(app_state)):
    await _session(state.sessions, sid, user).interrupt()
    return {"ok": True}


def _title(path) -> str:
    with path.open(encoding="utf-8") as f:
        first = f.readline().strip()
    return first[2:] if first.startswith("# ") else path.stem


@router.get("/api/conversations")
def conversations(user: User = Depends(current_user), app: AppDb = Depends(app_db)):
    d = conversations_dir()
    if not d.exists():
        return []
    owners = accounts.chat_users(app)
    by_name = {name: sid for sid, name in saved_sessions().items()}
    files = [p for p in sorted(d.glob("*.md"), key=lambda p: p.stat().st_mtime, reverse=True)
             if _mine(by_name.get(p.name), user, owners)]
    return [{"name": p.name, "title": _title(p), "date": p.name[:10],
             "session": by_name.get(p.name) if by_name.get(p.name) and resumable(by_name[p.name]) else None}
            for p in files]


@router.get("/api/conversations/search")
def search_conversations(q: str = Query("", max_length=500), questions_only: bool = False,
                         since: str = Query("", alias="from", pattern=r"^(\d{4}-\d{2}-\d{2})?$"),
                         until: str = Query("", alias="to", pattern=r"^(\d{4}-\d{2}-\d{2})?$"),
                         user: User = Depends(current_user), settings: Settings = Depends(app_settings),
                         state: AppState = Depends(app_state), app: AppDb = Depends(app_db)):
    """The questions in the reader's own saved conversations that match q (theo.chat.search), with
    a snippet each. questions_only: search only what was asked; from/to: the dates (YYYY-MM-DD) the
    conversation was started between. The index is brought up to date first, at most every 30 s."""
    owners = accounts.chat_users(app)
    now = time.monotonic()
    if now - state.conversations_searched.get(settings.data, -search.REFRESH_SECONDS - 1) > search.REFRESH_SECONDS:
        search.refresh(app, settings.claude_home, conversations_dir(), saved_sessions(), owners)
        state.conversations_searched[settings.data] = now
    found = search.search(app, q, user.id, user.is_owner, questions_only, since, until)
    by_name = {name: sid for sid, name in saved_sessions().items()}
    return [r for r in found if _mine(by_name.get(r["name"]), user, owners)]


@router.get("/api/conversations/{name}")
def conversation(name: str, user: User = Depends(current_user), settings: Settings = Depends(app_settings),
                 app: AppDb = Depends(app_db), index_db: IndexDb = Depends(app_index_db)):
    path = conversations_dir() / name
    by_name = {n: sid for sid, n in saved_sessions().items()}
    if not CONV_NAME.match(name) or not path.is_file() or not _mine(by_name.get(name), user, accounts.chat_users(app)):
        raise HTTPException(404, "No such conversation")
    sid = by_name.get(name)
    # Each question as the chat showed it (theo.chat.saved), when its transcript is still here.
    turns = saved.turns(app, settings.claude_home, sid, open_index(index_db, hidden_for(user))) if sid else None
    return {"name": name, "markdown": path.read_text(encoding="utf-8"), "session": sid, "turns": turns}


@router.delete("/api/conversations/{name}")
async def delete_conversation(name: str, user: User = Depends(current_user),
                              settings: Settings = Depends(app_settings), state: AppState = Depends(app_state),
                              app: AppDb = Depends(app_db), usage: UsageDb = Depends(usage_db), cache: CacheDb = Depends(cache_db)):
    """Delete one of the reader's saved conversations, everywhere it is kept (theo.chat.forget). Any
    live chat on it is closed first, so it can't be saved again; refused while one is answering."""
    path = conversations_dir() / name
    sid = {n: s for s, n in saved_sessions().items()}.get(name)
    if not CONV_NAME.match(name) or not path.is_file() or not _mine(sid, user, accounts.chat_users(app)):
        raise HTTPException(404, "No such conversation")
    sessions = state.sessions
    live = sessions.sharing(sid) if sid else []
    if any(s.busy or s.lock.locked() for s in live):
        raise HTTPException(409, "Theo is answering in this conversation right now. Let it finish, or press Stop, "
                                 "then delete it.")
    for s in live:
        await sessions.drop(s.id)
    removed = forget.delete(app, usage, cache, path, sid, settings.claude_home)
    log.info("deleted conversation %s for user %s: %s", name, user.id, removed)
    return {"ok": True}
