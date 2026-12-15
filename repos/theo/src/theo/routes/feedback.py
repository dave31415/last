"""Feedback from readers: general messages (the Feedback dialog) and notes on one answer (the row
under each answer: helpful or not, and comments). Each is stored in data/app.db (theo.feedback),
so readers can see what they sent, and appended to a Markdown file for triage in dev mode: improvements/feedback.md here, feedback.md in
the data folder on a server (`deploy/feedback.sh` fetches it)."""

from __future__ import annotations

import re
from pathlib import Path
from datetime import date

from fastapi import APIRouter, Depends, HTTPException
from pydantic import BaseModel, Field

from theo import feedback as store
from theo.paths import IMPROVEMENTS, REPO_DATA
from theo.accounts import User
from theo.routes.auth import app_data_dir, app_db, current_user
from theo.store import AppDb

router = APIRouter(dependencies=[Depends(current_user)])

FEEDBACK_KINDS = {"suggestion": "suggestion", "feature": "feature request", "problem": "something went wrong",
                  "content": "wrong or missing content", "other": "other"}
# How useful an answer was, 1-5 ("up"/"down" were the first, short-lived scale).
RATINGS = {"1": "1/5, not useful", "2": "2/5, a little useful", "3": "3/5, somewhat useful",
           "4": "4/5, useful", "5": "5/5, very useful", "up": "helpful", "down": "not helpful"}


def feedback_file(data_dir: Path) -> Path:
    """The Markdown copy of what readers send: in the repository's improvements/ when working here;
    in the data folder (the volume) on a server."""
    return IMPROVEMENTS / "feedback.md" if data_dir == REPO_DATA else data_dir / "feedback.md"


class FeedbackContext(BaseModel):
    question: str = Field(default="", max_length=2000)
    answer: str = Field(default="", max_length=4000)
    conversation: str | None = Field(default=None, max_length=100)


class Feedback(BaseModel):
    kind: str = "suggestion"
    text: str = Field(min_length=1, max_length=4000)
    context: FeedbackContext | None = None


class AnswerFeedback(BaseModel):
    question: str = Field(min_length=1, max_length=2000)
    answer: str = Field(default="", max_length=4000)
    conversation: str | None = Field(default=None, max_length=100)
    rating: str | None = None                      # "1" to "5"
    text: str = Field(default="", max_length=4000)


def _one(t: str) -> str:
    return " ".join(t.split())


def _conversation(given: str | None) -> str | None:
    """The conversation a note is about, if what was sent looks like one's ID (a Claude Code
    session). Anything else is dropped: it goes into the triage file, where a line break in it
    could pass for a new entry from someone else."""
    return given if given and re.fullmatch(r"[\w-]{1,100}", given) else None


def _snippet(t: str) -> str:
    s = _one(t)
    return f"{s[:600]}{'…' if len(s) > 600 else ''}"


def _append(data_dir: Path, heading: str, user: User, lines: list[str]) -> None:
    """Add an entry to the triage file, in the improvement log's entry style."""
    feedback_file(data_dir).parent.mkdir(parents=True, exist_ok=True)
    if not feedback_file(data_dir).exists():
        feedback_file(data_dir).write_text("# Feedback from Theo\n\nSent from the app's Feedback dialog and the row under each "
                                 "answer; triaged in dev mode alongside improvements/log.md.\n", encoding="utf-8")
    entry = [f"\n### {date.today().isoformat()} · {heading} · open", f"**From:** {user.name} ({user.username})", *lines]
    with feedback_file(data_dir).open("a", encoding="utf-8") as f:
        f.write("\n".join(entry) + "\n")


def _store(app: AppDb, user: User, kind: str, text: str, rating=None, question=None, answer=None,
           conversation=None) -> dict:
    return store.add(app, user.id, kind, text, rating, question, answer, conversation)


@router.post("/api/feedback")
def feedback(req: Feedback, user: User = Depends(current_user), app: AppDb = Depends(app_db),
             data_dir: Path = Depends(app_data_dir)):
    """A general message from the Feedback dialog."""
    kind = req.kind if req.kind in FEEDBACK_KINDS else "other"
    c = req.context
    lines = [f"**Feedback:** {_one(req.text)}"]
    if c and (c.question or c.answer):
        lines.append(f"**Question:** {_one(c.question)}")
        if c.answer:
            lines.append(f"**Answer (start):** {_snippet(c.answer)}")
        if _conversation(c.conversation):
            lines.append(f"**Conversation:** {_conversation(c.conversation)}")
    _append(data_dir, kind, user, lines)
    _store(app, user, kind, _one(req.text), question=(_one(c.question) or None) if c else None,
           answer=(c.answer or None) if c else None, conversation=_conversation(c.conversation) if c else None)
    return {"ok": True}


@router.post("/api/answer-feedback")
def answer_feedback(req: AnswerFeedback, user: User = Depends(current_user), app: AppDb = Depends(app_db),
                    data_dir: Path = Depends(app_data_dir)):
    """A note on one answer: how useful it was (1-5), a comment, or both."""
    rating = req.rating if req.rating in {"1", "2", "3", "4", "5"} else None
    text = _one(req.text)
    if not rating and not text:
        raise HTTPException(400, "Choose how useful it was, or write a comment.")
    lines = [f"**Question:** {_one(req.question)}"]
    if rating:
        lines.append(f"**Rating:** {RATINGS[rating]}")
    if text:
        lines.append(f"**Comment:** {text}")
    if req.answer:
        lines.append(f"**Answer (start):** {_snippet(req.answer)}")
    conversation = _conversation(req.conversation)
    if conversation:
        lines.append(f"**Conversation:** {conversation}")
    _append(data_dir, "answer", user, lines)
    return _store(app, user, "answer", text, rating, _one(req.question), req.answer or None, conversation)


@router.get("/api/answer-feedback")
def answer_feedback_list(question: str, conversation: str | None = None, user: User = Depends(current_user),
                         app: AppDb = Depends(app_db)):
    """What this reader has said about one answer (a question in a conversation), oldest first."""
    return store.on_answer(app, user.id, _one(question), _conversation(conversation))


everyone = store.everyone                 # for the admin page (theo.routes.admin)


def set_done(app: AppDb, feedback_id: int, done: bool) -> None:
    if not store.set_done(app, feedback_id, done):
        raise HTTPException(404, "No such feedback.")


@router.get("/api/my-feedback")
def my_feedback(user: User = Depends(current_user), app: AppDb = Depends(app_db)):
    """Everything this reader has sent, newest first."""
    return store.by_reader(app, user.id)
