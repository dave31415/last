"""The accounts in data/app.db (its tables are in theo/store/app.sql): the User a row becomes, and
the checks on a new username and name (a password's are in theo.accounts.passwords). The other modules of theo.accounts take the database
(app: AppDb, theo.store)."""

from __future__ import annotations

import hashlib
from dataclasses import dataclass
from datetime import datetime, timezone

from argon2 import PasswordHasher


ROLES = ("owner", "friend")
STATUSES = ("trial", "approved")
LOGIN_DAYS = 30
INVITE_DAYS = 14
# Invitation codes: 8 characters without look-alikes (no 0/O, 1/I/L), shown as XXXX-XXXX and read
# without regard to case or dashes. 31^8 is about 850 billion; with failed guesses limited per
# address (theo.routes.auth), a live invitation can't be found by guessing.
CODE_ALPHABET = "23456789ABCDEFGHJKMNPQRSTUVWXYZ"
_hasher = PasswordHasher()


@dataclass
class User:
    id: int
    username: str
    name: str
    role: str
    status: str = "approved"
    own_limit: int | None = None          # questions a day for this person (None: the default)
    abroad: bool = False                  # may sign in from outside the US (the owner always may)

    @property
    def is_owner(self) -> bool:
        return self.role == "owner"


class AccountError(Exception):
    """A problem to show the person: a taken username, a used invitation, a short password."""


def _now() -> datetime:
    return datetime.now(timezone.utc)


def _hash(token: str) -> str:
    return hashlib.sha256(token.encode()).hexdigest()


def _user(row) -> User | None:
    return User(row["id"], row["username"], row["name"], row["role"], row["status"], row["daily_limit"],
                bool(row["abroad"])) if row else None


def _check(username: str, name: str) -> tuple[str, str]:
    username, name = username.strip(), " ".join(name.split())
    if not 2 <= len(username) <= 80 or any(c.isspace() for c in username):
        raise AccountError("Choose a username (or your email address) without spaces.")
    if not name:
        raise AccountError("Please give your name.")
    return username, name
