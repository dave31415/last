"""The chats open now (part of theo.state.AppState)."""

from __future__ import annotations

from typing import Any
import time


from st import licence
from st.index.database import IndexDb
from theo import config
from theo.llm.llmproxy import Proxy
from theo.reader.prefs import Prefs
from theo.chat.session import Session
from theo.store import AppDb, CacheDb, UsageDb


# An idle chat's Claude Code process is shut down after SUSPEND_SECONDS and started again, from its
# transcript, when the reader next asks; the chat itself is forgotten after IDLE_SECONDS.
SUSPEND_SECONDS = config.SUSPEND_MINUTES * 60
IDLE_SECONDS = 12 * 60 * 60


class Sessions:
    """Live chat sessions, closed after an hour idle (part of theo.state.AppState)."""

    def __init__(self, proxy: Proxy) -> None:
        """proxy: the API pass-through their agents call through."""
        self.proxy = proxy
        self.by_id: dict[str, Session] = {}

    def new(self, app_db: AppDb, usage_db: UsageDb, cache_db: CacheDb, index_db: IndexDb,
            resume: str | None = None, prefs: Prefs | None = None,
            user=None) -> Session:
        owner = user is None or user.is_owner
        s = Session(self.proxy, app_db, usage_db, cache_db, index_db, resume, prefs,
                    hidden=frozenset(licence.hidden(owner)), reader=not owner)
        s.user = user              # a theo.accounts.User; only they can use this chat
        self.proxy.keys[s.key]["user_id"] = user.id if user else None
        self.by_id[s.id] = s
        return s

    def get(self, sid: str) -> Session | None:
        return self.by_id.get(sid)

    async def drop(self, sid: str) -> None:
        s = self.by_id.pop(sid, None)
        if s:
            await s.close()

    async def reap(self) -> None:
        now = time.monotonic()
        for sid, s in list(self.by_id.items()):
            if s.lock.locked() or s.busy:
                continue
            if now - s.last_used > IDLE_SECONDS:
                del self.by_id[sid]
                await s.close()
            elif now - s.last_used > SUSPEND_SECONDS:
                await s.suspend()

    def sharing(self, conversation: str | None, but: "Session | None" = None) -> list["Session"]:
        """Other live chats on the same conversation (the same reader on another device)."""
        if not conversation:
            return []
        return [s for s in self.by_id.values() if s is not but and s.conversation == conversation]

    def snapshot(self) -> dict:
        """Right now: answers being written, and chats open (for the owner's Usage)."""
        now = time.monotonic()
        answering: list[dict[str, Any]] = []
        open_: list[dict[str, Any]] = []
        for s in self.by_id.values():
            who = s.user.name if s.user else "Local (no sign-in)"
            if s.busy or s.lock.locked():
                answering.append({"name": who, "question": s.questions[-1] if s.questions else "",
                                  "seconds": round(now - (s.turn_started or now))})
            else:
                open_.append({"name": who, "idle_seconds": round(now - s.last_used), "questions": len(s.questions),
                              "asleep": s.suspended or not s.connected})
        answering.sort(key=lambda a: -a["seconds"])
        open_.sort(key=lambda o: o["idle_seconds"])
        return {"answering": answering, "open": open_}

    def active(self) -> int:
        """How many chats are answering right now (each runs a Claude Code process and its tools)."""
        return sum(1 for s in self.by_id.values() if s.busy or s.lock.locked())

    async def close_all(self) -> None:
        for s in list(self.by_id.values()):
            await s.close()
        self.by_id.clear()
