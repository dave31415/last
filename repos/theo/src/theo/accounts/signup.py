"""Signing up: the question only the church would know, and the trial account a right answer makes."""

from __future__ import annotations

import re


from theo.accounts.db import AccountError, User
from theo.accounts.site import setting
from theo.accounts.users import create_user
from theo.store import AppDb


DEFAULT_QUESTION = "What street is the church on?"
EMAIL = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")
# Words that name a kind of street, ignored when checking an answer ("Main St" = "main street" = "Main").
STREET_WORDS = {"street", "st", "str", "avenue", "ave", "av", "road", "rd", "lane", "ln", "drive", "dr",
                "boulevard", "blvd", "way", "place", "pl", "court", "ct", "terrace", "ter"}
ANSWER_WORDS = 10                       # the most in an answer: room for a full address, not a list of guesses


def signup_question(app: AppDb) -> tuple[str, str]:
    """(question, answer); sign-up is open only when there is an answer."""
    return setting(app, "signup_question") or DEFAULT_QUESTION, setting(app, "signup_answer")


def _plain(answer: str) -> str:
    words = re.sub(r"[^\w\s]", " ", answer.lower()).split()
    while len(words) > 1 and words[-1] in STREET_WORDS:
        words.pop()
    return " ".join(words)


def answer_matches(given: str, expected: str) -> bool:
    """Whether what was given contains the answer, as whole words: any case, punctuation and spacing,
    with or without "Street", "St." and the like, so a full address ("99 Main St, Springfield") is
    right too. Never right in more than ANSWER_WORDS words."""
    want, said = _plain(expected), _plain(given)
    if not want or len(re.findall(r"\w+", given)) > ANSWER_WORDS:
        return False
    kinds = "|".join(sorted(STREET_WORDS))               # "mainstreet" is Main Street too
    return bool(re.search(rf"\b{re.escape(want)}(?:{kinds})?\b", said))


def sign_up(app: AppDb, email: str, name: str, password: str, answer: str) -> User:
    """A new account on the trial; the email address is its username."""
    question, expected = signup_question(app)
    if not expected:
        raise AccountError("Sign-up isn't open. Ask for an invitation instead.")
    if len(re.findall(r"\w+", answer)) > ANSWER_WORDS:
        raise AccountError("Please give just the answer, in a few words.")
    if not answer_matches(answer, expected):
        raise AccountError("That isn't the answer to the question. Ask someone at church if you're not sure.")
    email = email.strip().lower()
    if not EMAIL.match(email):
        raise AccountError("Please give your email address.")
    try:
        return create_user(app, email, name, password, "friend", "trial")
    except AccountError as e:
        if "taken" in str(e):
            raise AccountError("There's already an account with that email address. Sign in instead.") from None
        raise
