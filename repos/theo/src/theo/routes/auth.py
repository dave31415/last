"""Signing in: login and logout, signing up, accepting an invitation, who is signed in, and (for
the owner) making invitations. Every other endpoint requires a signed-in user (current_user)."""

from __future__ import annotations

import time
from pathlib import Path

from fastapi import APIRouter, Depends, HTTPException, Request, Response
from pydantic import BaseModel, Field

from st.index.database import IndexDb
from st import licence
from theo import accounts, attention
from theo.llm import costs
from theo import settings as theo_settings
from theo import state as theo_state
from theo.accounts import AccountError, User
from theo.settings import Settings
from theo.state import AppState
from theo.store import AppDb, CacheDb, UsageDb

router = APIRouter()
COOKIE = "theo_login"
LOCAL_OWNER = User(0, "local", "Local", "owner")
MAX_FAILURES, WINDOW = 10, 15 * 60
# What someone outside the US is told, whatever they tried. It doesn't say why (a VPN would get round
# it); the admin page does, with the country.
REFUSED_ABROAD = "That didn't work. If you should be able to get in, ask the person who told you about Theo."


def app_settings(request: Request) -> Settings:
    """The settings the app was built with (a dependency for the routes that need them)."""
    return theo_settings.of(request.app)


def app_state(request: Request) -> AppState:
    """What the app keeps in memory (a dependency for the routes that need it)."""
    return theo_state.of(request.app)


def app_data_dir(request: Request) -> Path:
    """The folder Theo keeps its own files in (theo.settings: data), for the functions that read
    or write them."""
    return theo_settings.of(request.app).data


def app_db(request: Request) -> AppDb:
    """app.db: accounts, costs, feedback, public pages (theo.store)."""
    return theo_state.of(request.app).app_db(app_data_dir(request))


def usage_db(request: Request) -> UsageDb:
    """usage.db: what each answer was sent and what it used (theo.store)."""
    return theo_state.of(request.app).usage_db(app_data_dir(request))


def cache_db(request: Request) -> CacheDb:
    """llm_cache.db: the API response cache (theo.store)."""
    return theo_state.of(request.app).cache_db(app_data_dir(request))


def app_index_db(request: Request) -> IndexDb:
    """The library's index (theo.settings: index_db), for the functions that open it."""
    return IndexDb(theo_settings.of(request.app).index_db)


def current_user(request: Request) -> User:
    if not app_settings(request).auth:      # theo serve --no-auth: one local user, the owner
        return LOCAL_OWNER
    user = accounts.user_for(app_db(request), request.cookies.get(COOKIE))
    if not user:
        raise HTTPException(401, "Please sign in.")
    return user


def hidden_for(user: User) -> frozenset[str]:
    """The works this user doesn't see (st.licence)."""
    return frozenset(licence.hidden(user.is_owner))


def owner_only(user: User = Depends(current_user)) -> User:
    if not user.is_owner:
        raise HTTPException(403, "Only the owner can do that.")
    return user


def _me(app: AppDb, user: User, auth: bool) -> dict:
    """auth: whether readers sign in (theo.settings)."""
    me = {"username": user.username, "name": user.name, "role": user.role,
          "quota": accounts.allowance(app, user), "auth": auth}
    if user.is_owner and auth:
        needs = attention.counts(app)                    # the Admin button's count, the reminder
        me["attention"], me["waiting"] = needs, needs["waiting"]
    # answer settings: the account's, or None (then adopt_browser: take the browser's, once)
    me["prefs"] = accounts.prefs(app, user.id)
    if me["prefs"] is None:
        me["adopt_browser"] = accounts.adopts_browser_prefs(app, user.id)
    return me


def _sign_in(app: AppDb, response: Response, request: Request, user: User) -> dict:
    response.set_cookie(COOKIE, accounts.login(app, user), max_age=accounts.LOGIN_DAYS * 86400, httponly=True,
                        samesite="lax", secure=request.url.scheme == "https", path="/")
    return _me(app, user, app_settings(request).auth)


class Prefs(BaseModel):
    answer: dict
    profile: dict


@router.put("/api/prefs")
def save_prefs(req: Prefs, user: User = Depends(current_user), app: AppDb = Depends(app_db)):
    """The reader's answer settings (Settings › Answers and About you), kept with the account."""
    try:
        accounts.set_prefs(app, user.id, req.model_dump())
    except AccountError as e:
        raise HTTPException(400, str(e))
    return {"ok": True}


class Login(BaseModel):
    username: str = Field(max_length=200)
    password: str = Field(max_length=500)


class Accept(BaseModel):
    username: str = Field(max_length=200)
    name: str = Field(max_length=200)
    password: str = Field(max_length=500)


class SignUp(BaseModel):
    email: str = Field(max_length=200)
    name: str = Field(max_length=200)
    password: str = Field(max_length=500)
    answer: str = Field(max_length=200)


class NewInvite(BaseModel):
    note: str = Field(default="", max_length=200)      # who it's for, to recognise it later
    role: str = "friend"


@router.get("/api/me")
def me(request: Request, response: Response, user: User = Depends(current_user),
       app: AppDb = Depends(app_db)):
    token = request.cookies.get(COOKIE)
    if token:                          # renew the cookie too, as user_for renewed the login
        response.set_cookie(COOKIE, token, max_age=accounts.LOGIN_DAYS * 86400, httponly=True,
                            samesite="lax", secure=request.url.scheme == "https", path="/")
    return _me(app, user, app_settings(request).auth)


def _client(request: Request) -> str:
    return request.client.host if request.client else "?"


def _attempt(app: AppDb, request: Request, who: str = "", username: str = "") -> None:
    """Count a try at a password, a sign-up answer or an invitation code as a failure, before it is
    checked, so that tries sent together are all counted; _succeeded takes it back. After
    MAX_FAILURES from one address in WINDOW, refuse (and log the first refusal of each run, for the
    admin page)."""
    state, address, now = app_state(request), _client(request), time.time()
    with state.failures_lock:
        failures = state.sign_in_failures
        if len(failures) > 1000:                         # forget addresses not heard from lately
            for old in [a for a, tries in failures.items() if tries[-1][0] <= now - WINDOW]:
                del failures[old]
        recent = [t for t in failures.get(address, []) if t[0] > now - WINDOW]
        blocked, first = len(recent) >= MAX_FAILURES, len(recent) == MAX_FAILURES
        if not blocked or first:                         # one more when first blocked: log a block once
            recent.append((now, username.strip().lower()))
        failures[address] = recent
    if first:
        accounts.record_event(app, "blocked", address, who, f"{MAX_FAILURES} failures in {WINDOW // 60} minutes")
    if blocked:
        raise HTTPException(429, "Too many failed attempts. Try again in a few minutes.")


def _succeeded(request: Request, username: str = "") -> None:
    """The last _attempt wasn't a failure. After signing in, the earlier ones at the same username
    are forgotten too, but never those at another's: having an account gives no more guesses."""
    state, address, username = app_state(request), _client(request), username.strip().lower()
    with state.failures_lock:
        tries = state.sign_in_failures.get(address, [])
        if username:
            tries = [t for t in tries if t[1] != username]
        else:
            last = max((i for i, t in enumerate(tries) if not t[1]), default=None)
            tries = [t for i, t in enumerate(tries) if i != last]
        if tries:
            state.sign_in_failures[address] = tries
        else:
            state.sign_in_failures.pop(address, None)


def _abroad(request: Request) -> bool:
    """Whether the request comes from outside the US, as far as is known (theo.countries)."""
    return app_state(request).countries.abroad(app_data_dir(request), _client(request))


def _refuse_abroad(app: AppDb, request: Request, kind: str, who: str = "", detail: str = "") -> None:
    """Refuse to make an account from outside the US; detail: more for the admin page."""
    if _abroad(request):
        accounts.record_event(app, kind, _client(request), who, "outside the US" + (f"; {detail}" if detail else ""))
        raise HTTPException(400, REFUSED_ABROAD)


def _wrong_answer(answer: str) -> str:
    return f"wrong answer: \u201c{answer.strip()[:80]}\u201d"


@router.post("/api/login")
def login(req: Login, request: Request, response: Response, app: AppDb = Depends(app_db)):
    _attempt(app, request, req.username, req.username)
    user = accounts.authenticate(app, req.username, req.password)
    abroad = _abroad(request)
    if user and abroad and not (user.is_owner or user.abroad):
        accounts.record_event(app, "login_failed", _client(request), req.username, "right password, but outside the US")
        raise HTTPException(401, REFUSED_ABROAD)
    if not user:
        known = any(p["username"].lower() == req.username.strip().lower() for p in accounts.people(app))
        accounts.record_event(app, "login_failed", _client(request), req.username,
                              "wrong password" if known else "no such account")
        # from abroad, the same words as for a right password: they don't tell which it was
        raise HTTPException(401, REFUSED_ABROAD if abroad else "That username and password don't match.")
    _succeeded(request, req.username)
    return _sign_in(app, response, request, user)


@router.post("/api/logout")
def logout(request: Request, response: Response, app: AppDb = Depends(app_db)):
    accounts.logout(app, request.cookies.get(COOKIE))
    response.delete_cookie(COOKIE, path="/")
    return {"ok": True}


@router.get("/api/signup")
def signup_open(app: AppDb = Depends(app_db)):
    """Whether anyone may sign up, and the question they must answer (not the answer)."""
    question, answer = accounts.signup_question(app)
    return {"open": bool(answer), "question": question, "trial": accounts.trial_questions(app)}


class TooManySignUps(Exception):
    """A limit on new accounts is reached; which one, for the admin page."""


def _room_for_another(app: AppDb, request: Request) -> None:
    here, every = accounts.sign_ups_today(app, _client(request))
    if here >= accounts.limit(app, "signups_per_address"):
        raise TooManySignUps(f"right answer, but {here} sign-ups from this address in a day (Admin, Settings)")
    if every >= accounts.limit(app, "signups_per_day"):
        raise TooManySignUps(f"right answer, but {every} sign-ups in all in a day (Admin, Settings)")


@router.post("/api/signup")
def sign_up(req: SignUp, request: Request, response: Response, app: AppDb = Depends(app_db)):
    who = f"{' '.join(req.name.split())} <{req.email.strip()}>"
    _attempt(app, request, who)
    right = accounts.answer_matches(req.answer, accounts.signup_question(app)[1])
    _refuse_abroad(app, request, "signup_failed", who, "right answer" if right else _wrong_answer(req.answer))
    wrong = not right and bool(accounts.signup_question(app)[1])
    if not wrong:                             # only guesses at the answer count like failed sign-ins
        _succeeded(request)
    try:
        with app_state(request).sign_up_lock:
            if right:
                _room_for_another(app, request)
            user = accounts.sign_up(app, req.email, req.name, req.password, req.answer)
            accounts.record_event(app, "signup", _client(request), who)
    except TooManySignUps as e:
        accounts.record_event(app, "signup_failed", _client(request), who, str(e))
        raise HTTPException(429, "Too many people have signed up today. Try again tomorrow, or ask the person "
                                 "who told you about Theo for an invitation.")
    except AccountError as e:
        msg = str(e)
        reason = (_wrong_answer(req.answer) if wrong
                  else "sign-up closed" if "isn't open" in msg
                  else "email already has an account" if "already" in msg
                  else msg)
        accounts.record_event(app, "signup_failed", _client(request), who, reason)
        raise HTTPException(400, msg)
    return _sign_in(app, response, request, user)


def _code_state(app: AppDb, token: str) -> str:
    return "a good code" if accounts.invitation(app, token) else "expired, used or unknown code"


@router.get("/api/invitations/{token}")
def invitation(token: str, request: Request, app: AppDb = Depends(app_db)):
    _attempt(app, request)
    _refuse_abroad(app, request, "invite_failed", detail=_code_state(app, token))
    if not accounts.invitation(app, token):
        accounts.record_event(app, "invite_failed", _client(request), "", "expired, used or unknown code")
        raise HTTPException(404, "This invitation has expired or has already been used.")
    _succeeded(request)
    return {"ok": True}


@router.post("/api/invitations/{token}")
def accept(token: str, req: Accept, request: Request, response: Response, app: AppDb = Depends(app_db)):
    _attempt(app, request)
    _refuse_abroad(app, request, "invite_failed", req.username, _code_state(app, token))
    if not accounts.invitation(app, token):
        raise HTTPException(400, "This invitation has expired or has already been used.")
    _succeeded(request)
    try:
        user = accounts.accept(app, token, req.username, req.name, req.password)
    except AccountError as e:
        raise HTTPException(400, str(e))
    return _sign_in(app, response, request, user)


@router.post("/api/invitations")
def new_invitation(req: NewInvite, request: Request, _: User = Depends(owner_only),
                   app: AppDb = Depends(app_db)):
    try:
        token = accounts.invite(app, req.role, req.note)
    except AccountError as e:
        raise HTTPException(400, str(e))
    # the browser builds the link from its own address (path); link is for anything else
    base = accounts.site_url(app) or str(request.base_url).rstrip("/")
    friend = User(-1, "", "", req.role)
    return {"link": f"{base}/join/{token}", "path": f"/join/{token}", "days": accounts.INVITE_DAYS,
            "daily_questions": accounts.daily_limit(app, friend)}


@router.get("/api/admin/costs")
def admin_costs(days: int = 7, _: User = Depends(owner_only), app: AppDb = Depends(app_db)):
    """The owner's Usage dialog: API cost by user, purpose, model and day (theo.llm.costs)."""
    return costs.report(app, max(1, min(days, 365)))


@router.get("/api/costs")
def my_costs(days: int = 30, user: User = Depends(current_user), app: AppDb = Depends(app_db)):
    """A reader's own usage: what their questions cost (the owner pays), and today's quota."""
    r = costs.report(app, max(1, min(days, 365)), user_id=user.id)
    mine = r["users"][0] if r["users"] else {"cost": 0.0, "calls": 0}
    return {"days": r["days"], "cost": mine["cost"], "questions": accounts.questions_in(app, user, r["days"]),
            "kinds": [{"label": k["label"], "cost": k["cost"]} for k in r["kinds"]],
            "daily": [{"day": d["day"], "cost": d["cost"]} for d in r["daily"]],
            "quota": accounts.allowance(app, user)}


@router.get("/api/typical-times")
def typical_times(_: User = Depends(current_user), app: AppDb = Depends(app_db)):
    """How long answers usually take, so the page can tell readers what to expect."""
    return costs.typical_times(app)
