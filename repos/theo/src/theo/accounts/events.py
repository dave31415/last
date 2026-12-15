"""Sign-ups and sign-in problems, recorded for the admin page."""

from __future__ import annotations

from datetime import timedelta


from theo.accounts.db import _now
from theo.store import AppDb


# What the admin page shows of sign-ups and sign-in problems; kept for EVENT_DAYS. Never a password.
EVENT_KINDS = {
    "signup": "Signed up",
    "signup_failed": "Sign-up refused",
    "login_failed": "Sign-in failed",
    "invite_failed": "Invitation code refused",
    "blocked": "Too many failures: blocked for a while",
}
EVENT_DAYS = 90


def record_event(app: AppDb, kind: str, address: str = "", who: str = "", detail: str = "") -> None:
    """Log a sign-up, a refused sign-up (detail: why, and a wrong answer as given), a failed
    sign-in or invitation code, or an address blocked for too many failures."""
    with app.connect() as db:
        delete_auth_events = "DELETE FROM auth_events WHERE at < ?"
        db.execute(delete_auth_events, ((_now() - timedelta(days=EVENT_DAYS)).isoformat(),))
        insert_auth_events = "INSERT INTO auth_events VALUES (?,?,?,?,?)"
        db.execute(insert_auth_events, (_now().isoformat(), kind, address[:64], who.strip()[:200], detail[:300]))


def sign_ups_today(app: AppDb, address: str) -> tuple[int, int]:
    """Accounts made by signing up in the last 24 hours: from this address, and in all."""
    since = (_now() - timedelta(days=1)).isoformat()
    sql = "SELECT count(*) AS every, coalesce(sum(address=?), 0) AS here FROM auth_events WHERE kind='signup' AND at > ?"
    with app.connect() as db:
        row = db.execute(sql, (address[:64], since)).fetchone()
    return row["here"], row["every"]


def events(app: AppDb, days: int = 30, most: int = 200) -> list[dict]:
    """The latest sign-up and sign-in events, newest first."""
    since = (_now() - timedelta(days=days)).isoformat()
    with app.connect() as db:
        sql = "SELECT * FROM auth_events WHERE at > ? ORDER BY at DESC LIMIT ?"
        rows = db.execute(sql, (since, most)).fetchall()
    return [dict(r) | {"label": EVENT_KINDS.get(r["kind"], r["kind"])} for r in rows]
