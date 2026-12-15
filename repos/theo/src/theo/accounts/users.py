"""Users and their logins: creating and changing accounts, signing in and out, and the answer
settings kept with an account."""

from __future__ import annotations

import json
import secrets
import sqlite3
from datetime import timedelta

from argon2.exceptions import InvalidHashError, VerifyMismatchError

from theo.accounts.db import AccountError, CODE_ALPHABET, LOGIN_DAYS, ROLES, STATUSES, User, _check, _hash, _hasher, _now, _user
from theo.accounts.passwords import check_password
from theo.store import AppDb


# Every device signed in to an account is signed out.
SIGN_OUT_EVERYWHERE = "DELETE FROM logins WHERE user_id=(SELECT id FROM users WHERE username=?)"


def create_user(app: AppDb, username: str, name: str, password: str, role: str = "friend",
                status: str = "approved") -> User:
    with app.connect() as db:
        return add_user(db, username, name, password, role, status)


def add_user(db: sqlite3.Connection, username: str, name: str, password: str, role: str, status: str) -> User:
    """create_user as part of a larger change to the database."""
    if role not in ROLES or status not in STATUSES:
        raise AccountError(f"Unknown role {role!r} or status {status!r}")
    username, name = _check(username, name)
    check_password(password, username, name)
    sql = "INSERT INTO users (username, name, password, role, created, status) VALUES (?,?,?,?,?,?)"
    try:
        cur = db.execute(sql, (username, name, _hasher.hash(password), role, _now().isoformat(), status))
    except sqlite3.IntegrityError:
        raise AccountError("That username is taken.") from None
    assert cur.lastrowid is not None
    return User(cur.lastrowid, username, name, role, status)


def authenticate(app: AppDb, username: str, password: str) -> User | None:
    sql = "SELECT * FROM users WHERE username=? AND disabled=0"
    with app.connect() as db:
        row = db.execute(sql, (username.strip(),)).fetchone()
    if not row:
        _hasher.hash(password)               # same time taken whether or not the user exists
        return None
    try:
        _hasher.verify(row["password"], password)
    except (VerifyMismatchError, InvalidHashError):
        return None
    return _user(row)


def set_password(app: AppDb, username: str, password: str) -> None:
    """A new password; every device signed in to the account is signed out (a lost phone, say)."""
    find = "SELECT username, name FROM users WHERE username=?"
    update = "UPDATE users SET password=? WHERE username=?"
    with app.connect() as db:
        row = db.execute(find, (username,)).fetchone()
        if not row:
            raise AccountError(f"No user {username!r}")
        check_password(password, row["username"], row["name"])
        db.execute(update, (_hasher.hash(password), username))
        db.execute(SIGN_OUT_EVERYWHERE, (username,))


def set_disabled(app: AppDb, username: str, disabled: bool) -> None:
    update = "UPDATE users SET disabled=? WHERE username=?"
    with app.connect() as db:
        if not db.execute(update, (int(disabled), username)).rowcount:
            raise AccountError(f"No user {username!r}")
        if disabled:
            db.execute(SIGN_OUT_EVERYWHERE, (username,))


def username_of(app: AppDb, user_id: int) -> str:
    sql = "SELECT username FROM users WHERE id=?"
    with app.connect() as db:
        row = db.execute(sql, (user_id,)).fetchone()
    if not row:
        raise AccountError(f"No user {user_id}")
    return row["username"]


def set_status(app: AppDb, user_id: int, status: str) -> None:
    """Approve someone ("approved"), or put them back on the trial ("trial")."""
    if status not in STATUSES:
        raise AccountError(f"Unknown status {status!r}")
    # approving starts the daily allowance afresh: free questions don't count against the first day
    approved_at = _now().isoformat() if status == "approved" else None
    sql = "UPDATE users SET status=?, approved_at=? WHERE id=?"
    with app.connect() as db:
        if not db.execute(sql, (status, approved_at, user_id)).rowcount:
            raise AccountError(f"No user {user_id}")


def set_limit(app: AppDb, user_id: int, limit: int | None) -> None:
    """Questions a day for this person once approved (None: the default, the admin page's Questions a day)."""
    if limit is not None and not 0 <= limit <= 1000:
        raise AccountError("A daily limit is between 0 and 1000 questions.")
    sql = "UPDATE users SET daily_limit=? WHERE id=?"
    with app.connect() as db:
        if not db.execute(sql, (limit, user_id)).rowcount:
            raise AccountError(f"No user {user_id}")


def set_abroad(app: AppDb, user_id: int, allowed: bool) -> None:
    """Let this person sign in from outside the US (someone travelling), or not."""
    sql = "UPDATE users SET abroad=? WHERE id=?"
    with app.connect() as db:
        if not db.execute(sql, (int(allowed), user_id)).rowcount:
            raise AccountError(f"No user {user_id}")


def new_password() -> str:
    """A password to give someone (a reset): four groups of letters and digits."""
    return "-".join("".join(secrets.choice(CODE_ALPHABET.lower()) for _ in range(4)) for _ in range(4))


def users(app: AppDb) -> list[sqlite3.Row]:
    sql = "SELECT id, username, name, role, created, disabled, last_seen FROM users ORDER BY id"
    with app.connect() as db:
        return db.execute(sql).fetchall()


def recently_active(app: AppDb, hours: int = 24) -> list[dict]:
    """Accounts seen in the last `hours`, most recent first, with their questions in that time."""
    since = (_now() - timedelta(hours=hours)).isoformat()
    sql = """
        SELECT u.id, u.username, u.name, u.last_seen,
               (SELECT count(*) FROM questions q WHERE q.user_id = u.id AND q.at > ?) AS questions
        FROM users u WHERE u.last_seen > ? ORDER BY u.last_seen DESC"""
    with app.connect() as db:
        return [dict(r) for r in db.execute(sql, (since, since))]


def owner(app: AppDb) -> User | None:
    sql = "SELECT * FROM users WHERE role='owner' AND disabled=0 ORDER BY id"
    with app.connect() as db:
        return _user(db.execute(sql).fetchone())


def login(app: AppDb, user: User) -> str:
    """A new login token for the cookie."""
    token = secrets.token_urlsafe(32)
    drop_expired = "DELETE FROM logins WHERE expires < ?"
    add = "INSERT INTO logins VALUES (?,?,?,?)"
    expires = (_now() + timedelta(days=LOGIN_DAYS)).isoformat()
    with app.connect() as db:
        db.execute(drop_expired, (_now().isoformat(),))
        db.execute(add, (_hash(token), user.id, _now().isoformat(), expires))
    return token


def user_for(app: AppDb, token: str | None) -> User | None:
    """The signed-in user, extending the login to LOGIN_DAYS from now (at most once a day), so
    someone who keeps using Theo stays signed in."""
    if not token:
        return None
    now = _now()
    signed_in = ("SELECT u.*, l.expires AS login_expires FROM logins l JOIN users u ON u.id = l.user_id "
                 "WHERE l.token=? AND l.expires > ? AND u.disabled=0")
    extend = "UPDATE logins SET expires=? WHERE token=?"
    seen = "UPDATE users SET last_seen=? WHERE id=?"
    with app.connect() as db:
        row = db.execute(signed_in, (_hash(token), now.isoformat())).fetchone()
        if row and row["login_expires"] < (now + timedelta(days=LOGIN_DAYS - 1)).isoformat():
            db.execute(extend, ((now + timedelta(days=LOGIN_DAYS)).isoformat(), _hash(token)))
        if row and (row["last_seen"] or "") < (now - timedelta(minutes=1)).isoformat():
            db.execute(seen, (now.isoformat(), row["id"]))                 # once a minute
    return _user(row)


def logout(app: AppDb, token: str | None) -> None:
    if token:
        sql = "DELETE FROM logins WHERE token=?"
        with app.connect() as db:
            db.execute(sql, (_hash(token),))


# What answers are shaped by (Settings › Answers and About you), kept with the account so they
# follow the reader to any device and aren't shared by people using one browser. Display settings
# (theme, text size…) stay in the browser.
PREF_KEYS = ("answer", "profile")
PREFS_MAX = 4000                         # bytes of JSON: a few choices, never free text


def prefs(app: AppDb, user_id: int) -> dict | None:
    """This reader's saved answer settings, or None if they haven't any yet."""
    sql = "SELECT value FROM prefs WHERE user_id=?"
    with app.connect() as db:
        row = db.execute(sql, (user_id,)).fetchone()
    return json.loads(row["value"]) if row else None


def set_prefs(app: AppDb, user_id: int, value: dict) -> None:
    kept = {k: value[k] for k in PREF_KEYS if isinstance(value.get(k), dict)}
    text = json.dumps(kept, ensure_ascii=False)
    if len(text.encode()) > PREFS_MAX:
        raise AccountError("Those settings are too large.")
    sql = ("INSERT INTO prefs VALUES (?,?,?) "
           "ON CONFLICT(user_id) DO UPDATE SET value=excluded.value, updated=excluded.updated")
    with app.connect() as db:
        db.execute(sql, (user_id, text, _now().isoformat()))


def adopts_browser_prefs(app: AppDb, user_id: int) -> bool:
    """An account from before answer settings moved to the server, with none saved yet: it takes
    the ones its browser has (once). A newer account starts from the defaults."""
    has_prefs = "SELECT 1 FROM prefs WHERE user_id=?"
    created = "SELECT created FROM users WHERE id=?"
    moved = "SELECT value FROM settings WHERE key='prefs_since'"
    with app.connect() as db:
        if db.execute(has_prefs, (user_id,)).fetchone():
            return False
        row = db.execute(created, (user_id,)).fetchone()
        since = db.execute(moved).fetchone()
    return bool(row is None or (since and row["created"] < since["value"]))   # None: no-auth's owner
