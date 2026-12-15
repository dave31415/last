"""A saved conversation as the chat showed it: each question with its answer, Passages read,
lookups, time and cost, the settings it was answered with, and its Terse and Extended versions.

The conversation's Markdown file (st.conversation) keeps only the words. Everything else comes
from where it is already kept: the transcript (the answer, its lookups and the passages read, by
the same rules as the live answer), the answer log (theo.llm.costs: time and cost, for answers since
it recorded their session), the settings saved with each question (.settings.json) and the Terse
versions kept (theo.chat.summarize). Go deeper's answer is folded into the question it went deeper on,
as Extended. A conversation whose transcript is gone has none of this: the Markdown is shown
instead.
"""

from __future__ import annotations

import sqlite3
from datetime import datetime
from pathlib import Path

from st import conversation
from theo.llm import costs
from theo import public
from theo.chat import summarize as summarizer
from theo.chat.sources import citer, link_answer, tool_detail
from theo.chat.links import activity
from theo.store import AppDb


def _when(ts: str | None) -> datetime | None:
    try:
        return datetime.fromisoformat(ts.replace("Z", "+00:00")) if ts else None
    except ValueError:
        return None


def _answer_rows(app: AppDb, session: str, times: list[datetime | None]) -> list[dict | None]:
    """For each question (asked at times[i]), the answer log's row for it: recorded after it was
    asked and before the next question. Of several (an answer stopped, then asked again), the last."""
    rows = [(r, _when(r["at"])) for r in costs.answers_of(app, session)]
    out: list[dict | None] = []
    for i, start in enumerate(times):
        end = next((t for t in times[i + 1:] if t), None)
        mine = [r for r, at in rows if at and start and at >= start and (end is None or at < end)]
        out.append(mine[-1] if mine else None)
    return out


def _timing(row: dict | None) -> dict | None:
    if not row or row["total"] is None:
        return None
    return {k: row[k] for k in ("total", "start", "model", "tools", "turns", "tool_calls")}


def turns(app: AppDb, claude_home: Path, session: str, db: sqlite3.Connection | None) -> list[dict] | None:
    """The saved conversation's questions, as the chat showed them; None if its transcript is gone.
    db: the index as this reader sees it (source lines, lookups' citations), or None."""
    path = public.transcript(claude_home, session)
    if not path:
        return None
    raw = conversation.parse(path)[1]
    settings = conversation.settings_used(session)
    rows = _answer_rows(app, session, [_when(t["time"]) for t in raw])
    terse = summarizer.kept(app, session)
    cite = citer(db)
    out: list[dict] = []
    for i, t in enumerate(raw):
        answer = "\n\n".join(t["answer"]).strip()
        linked = link_answer(answer, t["commands"], t["read"], db) if db else {"answer": answer, "read": []}
        steps = [{"label": activity(name, args, cite), "detail": tool_detail(args)} for name, args in t["tools"]]
        row = rows[i]
        cost = row["cost"] if row else None
        if t["q"].startswith(public.DEEPER) and out:
            if not answer:
                continue                          # Go deeper that wrote nothing: the answer stays
            prev = out[-1]
            prev["extended"] = linked["answer"]
            prev["read"] += [r for r in linked["read"] if r not in prev["read"]]
            prev["steps"] += steps
            if cost is not None:
                prev["cost"] = (prev["cost"] or 0) + cost
            continue
        q = t["q"].strip()
        out.append({
            "question": q,
            "answer": linked["answer"],
            "extended": None,
            "terse": terse.get(q),
            "read": linked["read"],
            "steps": steps,
            "settings": settings[i] if i < len(settings) else None,
            "timing": _timing(row),
            "cost": cost,
            "cached": row["cached"] if row else None,
            "error": None if answer else ("The answer was stopped." if row and row["outcome"] == "stopped"
                                          else "No answer was written to this question."),
        })
    return out
