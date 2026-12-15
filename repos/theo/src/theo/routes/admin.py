"""The owner's admin page: the people who use Theo (approving those who signed up, daily limits,
disabling, password resets) and the sign-up question. Every endpoint is the owner's only."""

from __future__ import annotations

import logging
from pathlib import Path

from fastapi import APIRouter, Depends, HTTPException
from pydantic import BaseModel, Field

from theo import accounts, attention, countries, public
from theo import search as library_search
from theo.llm import costs
from theo.accounts import AccountError, User
from theo.chat.conversations import conversations_dir, saved_sessions
from theo.routes import feedback as fb
from theo.routes.auth import app_data_dir, app_db, app_state, owner_only
from theo.routes.chat import _title
from theo.state import AppState
from theo.store import AppDb

router = APIRouter(prefix="/api/admin", dependencies=[Depends(owner_only)])
log = logging.getLogger("theo.admin")


def _titles(app: AppDb, user_id: int, most: int = 5) -> list[str]:
    """The titles of a person's latest conversations, so the owner can see what they ask."""
    d = conversations_dir()
    if not d.exists():
        return []
    owners = accounts.chat_users(app)
    mine = {name for sid, name in saved_sessions().items() if owners.get(sid) == user_id}
    files = sorted((p for p in d.glob("*.md") if p.name in mine), key=lambda p: p.stat().st_mtime, reverse=True)
    return [_title(p) for p in files[:most]]


@router.get("/now")
def right_now(state: AppState = Depends(app_state), app: AppDb = Depends(app_db)):
    """Who is using Theo: answers being written, chats open, and accounts active in the last day."""
    return state.sessions.snapshot() | {"recent": accounts.recently_active(app, 24)}


@router.get("/people")
def people(app: AppDb = Depends(app_db)):
    """Every account: status, questions today and in all, cost and library searches over 30
    days, last seen. Those waiting for approval come with what they have been asking."""
    spent = {u["user_id"]: u["cost"] for u in costs.report(app, 30)["users"]}
    searched = library_search.counts(app, 30)
    out = []
    for p in accounts.people(app):
        p = p | {"cost_30d": spent.get(p["id"], 0.0), "searches_30d": searched.get(p["id"], 0),
                 "disabled": bool(p["disabled"]), "abroad": bool(p["abroad"]),
                 "default_limit": accounts.daily_limit(app, accounts.User(p["id"], "", "", p["role"]))}
        if p["status"] == "trial":
            p["asked"] = _titles(app, p["id"])
        out.append(p)
    return {"people": out, "trial_questions": accounts.trial_questions(app)}


class Change(BaseModel):
    approved: bool | None = None          # approve, or put back on the trial
    disabled: bool | None = None
    abroad: bool | None = None            # may sign in from outside the US
    limit: int | None = Field(default=None, ge=0, le=1000)
    default_limit: bool = False           # back to the default daily limit


@router.post("/people/{user_id}")
def change(user_id: int, req: Change, me: User = Depends(owner_only), app: AppDb = Depends(app_db)):
    if user_id == me.id and (req.disabled or req.approved is False):
        raise HTTPException(400, "You can't disable or demote your own account.")
    try:
        if req.approved is not None:
            accounts.set_status(app, user_id, "approved" if req.approved else "trial")
        if req.disabled is not None:
            accounts.set_disabled(app, accounts.username_of(app, user_id), req.disabled)
        if req.abroad is not None:
            accounts.set_abroad(app, user_id, req.abroad)
        if req.default_limit:
            accounts.set_limit(app, user_id, None)
        elif req.limit is not None:
            accounts.set_limit(app, user_id, req.limit)
    except AccountError as e:
        raise HTTPException(400, str(e))
    return {"ok": True}


@router.post("/people/{user_id}/password")
def reset_password(user_id: int, app: AppDb = Depends(app_db)):
    """A new password for someone who forgot theirs (shown once, to pass on); signs them out."""
    password = accounts.new_password()
    try:
        accounts.set_password(app, accounts.username_of(app, user_id), password)
    except AccountError as e:
        raise HTTPException(400, str(e))
    return {"password": password}


@router.get("/events")
def events(days: int = 30, app: AppDb = Depends(app_db), state: AppState = Depends(app_state),
           data_dir: Path = Depends(app_data_dir)):
    """Sign-ups and sign-in problems (failed sign-ups with the reason, failed sign-ins, refused
    invitation codes, addresses blocked for too many failures), newest first, each with the country
    its address is in ("" if not known). countries: the day the country database was downloaded;
    None: there is none, so sign-in isn't kept to the US."""
    found = accounts.events(app, max(1, min(days, accounts.EVENT_DAYS)))
    return {"days": days, "countries": countries.updated(data_dir),
            "events": [e | {"country": state.countries.of(data_dir, e["address"])} for e in found]}


@router.get("/answers")
def answers(days: int = 7, app: AppDb = Depends(app_db)):
    """How the answers of the last `days` days ended, and those that went wrong: errors, no answer
    written, conversations that weren't saved (theo.llm.costs.problems)."""
    return costs.problems(app, max(1, min(days, 90)))


@router.get("/feedback")
def feedback(days: int = 365, app: AppDb = Depends(app_db)):
    """Everything readers have sent: Feedback-dialog messages and notes on answers (rating,
    comment, the question and the start of the answer), newest first; done: marked handled."""
    items = fb.everyone(app, max(1, min(days, 3650)))
    return {"items": items, "open": sum(not i["done"] for i in items)}


class Done(BaseModel):
    done: bool


@router.post("/feedback/{feedback_id}")
def feedback_done(feedback_id: int, req: Done, app: AppDb = Depends(app_db)):
    fb.set_done(app, feedback_id, req.done)
    return {"ok": True}


class Settings(BaseModel):
    limits: dict[str, int] = {}
    site_url: str | None = Field(default=None, max_length=200)


@router.get("/settings")
def settings(app: AppDb = Depends(app_db)):
    """What the owner may change while Theo runs: the limits, and the site's address."""
    return {"limits": accounts.limits(app), "site_url": accounts.site_url(app)}


@router.put("/settings")
def set_settings(req: Settings, app: AppDb = Depends(app_db)):
    try:
        accounts.set_limits(app, req.limits)
    except AccountError as e:
        raise HTTPException(400, str(e))
    if req.site_url is not None:
        url = req.site_url.strip().rstrip("/")
        if url and not url.startswith(("http://", "https://")):
            raise HTTPException(400, "The site address starts with https:// (or http://).")
        accounts.set_setting(app, "site_url", url)
    return settings(app)


@router.get("/attention")
def needs_attention(app: AppDb = Depends(app_db)):
    """What needs the owner (theo.attention): people waiting, open feedback, and answers that went
    wrong, sign-in problems and sign-ups since last looked at; seen: when each was last looked at."""
    return attention.counts(app) | {"seen": attention.last_seen(app)}


class Seen(BaseModel):
    what: str = Field(pattern="^(answers|signins|signups)$")


@router.post("/seen")
def mark_seen(req: Seen, app: AppDb = Depends(app_db)):
    attention.seen(app, req.what)
    return attention.counts(app) | {"seen": attention.last_seen(app)}


@router.get("/public")
def public_list(app: AppDb = Depends(app_db)):
    """Every public link, newest first, with who made it and how often it was opened."""
    return {"pages": public.everyone(app)}


class Featured(BaseModel):
    on: bool


@router.put("/public/{key}/featured")
def public_featured(key: str, req: Featured, app: AppDb = Depends(app_db)):
    """Show a public page among the front page's examples, or stop showing it."""
    if not public.set_featured(app, key, req.on):
        raise HTTPException(404, "No such public link.")
    return {"ok": True}


class Signup(BaseModel):
    question: str = Field(max_length=200)
    answer: str = Field(max_length=200)   # empty: sign-up is closed


@router.get("/signup")
def signup_settings(app: AppDb = Depends(app_db)):
    question, answer = accounts.signup_question(app)
    return {"question": question, "answer": answer, "open": bool(answer)}


@router.put("/signup")
def set_signup(req: Signup, app: AppDb = Depends(app_db)):
    accounts.set_setting(app, "signup_question", " ".join(req.question.split()) or accounts.DEFAULT_QUESTION)
    accounts.set_setting(app, "signup_answer", " ".join(req.answer.split()))
    return signup_settings(app)
