"""Theo's log: one format, on stderr, which is `docker compose logs` on the server (deploy/logs.sh).

    2026-12-08 03:15:56 INFO    theo.agent [chat 3f2a91c0 · session 114f9b49] answer ok in 54.0s …

Each line names the chat (Theo's chat ID) and the Claude Code session (the transcript's name, and
the saved conversation's key in conversations/.sessions.json) when it is about one, so a problem
can be followed from the log to the transcript. Within an answer they are set once (begin());
elsewhere pass them per line: log.info(..., extra={"chat": c, "session": s}).

THEO_LOG_LEVEL (default INFO) sets how much is written; DEBUG adds every API call."""

from __future__ import annotations

import contextvars
import logging

_chat: contextvars.ContextVar[str | None] = contextvars.ContextVar("theo_chat", default=None)
_session: contextvars.ContextVar[str | None] = contextvars.ContextVar("theo_session", default=None)


class _Formatter(logging.Formatter):
    def format(self, record: logging.LogRecord) -> str:
        chat = getattr(record, "chat", None) or _chat.get()
        session = getattr(record, "session", None) or _session.get()
        about = " · ".join(f"{k} {v[:8]}" for k, v in (("chat", chat), ("session", session)) if v)
        record.about = f"[{about}] " if about else ""
        return super().format(record)


FORMAT = "%(asctime)s %(levelname)-7s %(name)s %(about)s%(message)s"


def setup(level: str = "INFO") -> None:
    """Send the theo and st loggers to stderr in Theo's format, at this level (theo.settings; once;
    safe to call again)."""
    handler = logging.StreamHandler()
    handler.setFormatter(_Formatter(FORMAT, datefmt="%Y-%m-%d %H:%M:%S"))
    for name in ("theo", "st"):
        logger = logging.getLogger(name)
        if not any(isinstance(h.formatter, _Formatter) for h in logger.handlers):
            logger.addHandler(handler)
        logger.setLevel(level)
        logger.propagate = False


def begin(chat: str | None, session: str | None = None) -> None:
    """Name the chat and session on every line logged from here in this task. An answer runs as
    a task of its own (theo.routes.chat.Turn), so they stay with that answer."""
    _chat.set(chat)
    _session.set(session)


def set_session(session: str | None) -> None:
    """The session becomes known partway through an answer (Claude Code reports it at the end)."""
    _session.set(session)
