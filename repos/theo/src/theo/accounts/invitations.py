"""Invitations: a code the owner gives someone, which they accept to make their account."""

from __future__ import annotations

import secrets
import sqlite3
from datetime import timedelta


from theo.accounts.db import AccountError, CODE_ALPHABET, INVITE_DAYS, ROLES, User, _hash, _now
from theo.accounts.users import add_user
from theo.store import AppDb


def _code(token: str) -> str:
    """An invitation code as typed (any case, with or without the dash) -> its stored form."""
    return "".join(token.split()).replace("-", "").upper()


def invite(app: AppDb, role: str = "friend", note: str = "", days: int = INVITE_DAYS) -> str:
    """A new invitation; returns its code, e.g. 7KQM-X4TP (shown once: only its hash is kept)."""
    if role not in ROLES:
        raise AccountError(f"Unknown role {role!r}")
    raw = "".join(secrets.choice(CODE_ALPHABET) for _ in range(8))
    token = f"{raw[:4]}-{raw[4:]}"
    with app.connect() as db:
        sql = "INSERT INTO invites (token, role, note, created, expires) VALUES (?,?,?,?,?)"
        db.execute(sql,
                   (_hash(_code(token)), role, note, _now().isoformat(), (_now() + timedelta(days=days)).isoformat()))
    return token


def _invite_row(db: sqlite3.Connection, token: str):
    """The invitation for a code; older, longer invitation tokens are matched exactly."""
    select_invites = "SELECT * FROM invites WHERE token=?"
    return (db.execute(select_invites, (_hash(_code(token)),)).fetchone()
            or db.execute(select_invites, (_hash(token),)).fetchone())


def invitation(app: AppDb, token: str) -> sqlite3.Row | None:
    """The invitation, if it can still be used."""
    with app.connect() as db:
        row = _invite_row(db, token)
    if not row or row["used_by"] is not None or row["expires"] < _now().isoformat():
        return None
    return row


def accept(app: AppDb, token: str, username: str, name: str, password: str) -> User:
    """A new account from an invitation: approved from the start (no trial)."""
    inv = invitation(app, token)
    if not inv:
        raise AccountError("This invitation has expired or has already been used.")
    # Claimed before the account is made, and both or neither: of two people accepting at the same
    # moment, the second finds it used; if the account can't be made, it can still be used.
    claim = "UPDATE invites SET used_by=0 WHERE token=? AND used_by IS NULL"
    used = "UPDATE invites SET used_by=? WHERE token=?"
    with app.connect() as db:
        if not db.execute(claim, (inv["token"],)).rowcount:
            raise AccountError("This invitation has expired or has already been used.")
        user = add_user(db, username, name, password, inv["role"], "approved")
        db.execute(used, (user.id, inv["token"]))
    return user
