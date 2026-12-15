"""Which passwords are refused when one is chosen (a new account, a new password). Nobody's present
password is checked: signing in doesn't ask."""

from __future__ import annotations

import re

from theo.accounts.db import AccountError


SHORTEST = 10
TOO_EASY = ("That password is too easy to guess. Avoid common words, your own name and runs like 12345; "
            "a few unrelated words work well.")
# What the commonest passwords are made of. A password may hold them, but they don't count towards it.
COMMON = ("password", "passw0rd", "p@ssword", "p@ssw0rd", "passwort", "qwerty", "letmein", "welcome", "iloveyou",
          "trustno1", "changeme", "whatever", "computer", "internet", "administrator", "admin", "login", "master",
          "default", "secret", "monkey", "dragon", "shadow", "sunshine", "princess", "superman", "batman", "pokemon",
          "starwars", "football", "baseball", "basketball", "soccer", "hockey", "michael", "jennifer", "jordan",
          "summer", "winter", "spring", "autumn", "flower", "freedom", "america", "jesus", "christ", "church",
          "bible", "theology", "theo", "1q2w3e4r5t", "1q2w3e4r", "q1w2e3r4t5", "q1w2e3r4", "1qaz", "2wsx", "3edc",
          "zaq1", "xsw2", "qazwsx", "edcrfv")
ROWS = ("abcdefghijklmnopqrstuvwxyz", "01234567890", "qwertyuiopasdfghjklzxcvbnm")
RUN = 4                                  # characters in order ("5678", "dcba", "asdf") that make a run


def _without_runs(text: str) -> str:
    """The text with its runs taken out: characters in the order of the alphabet, of the digits or
    of the keyboard, either way."""
    rows = ROWS + tuple(r[::-1] for r in ROWS)
    out, at = [], 0
    while at < len(text):
        end = at + 1
        while end < len(text) and any(text[at:end + 1] in r for r in rows):
            end += 1
        if end - at >= RUN:
            at = end
        else:
            out.append(text[at])
            at += 1
    return "".join(out)


def check_password(password: str, username: str, name: str) -> None:
    """Refuse a password that is short, or that has little in it besides common words, the person's
    own username and name, and runs."""
    if len(password) < SHORTEST:
        raise AccountError(f"Choose a password of at least {SHORTEST} characters.")
    own = [w for w in re.split(r"[\W_]+", f"{username} {name}".lower()) if len(w) >= 4]
    left = password.lower()
    for word in sorted({*COMMON, *own}, key=len, reverse=True):
        left = left.replace(word, " ")
    left = "".join(c for c in _without_runs(left) if c.isalnum())
    if len(left) < 5 or len(set(left)) < 4:
        raise AccountError(TOO_EASY)
