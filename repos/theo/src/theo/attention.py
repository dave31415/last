"""What needs the owner: the admin page's Needs attention, the count on the Admin button, and the
reminder the app shows the owner when something is waiting.

- people waiting for approval (they've used their free questions), until approved or disabled;
- feedback not yet marked handled;
- answers that went wrong, sign-in problems and new sign-ups since the owner last looked at
  them (the admin page marks them seen: seen()), over the last week at most.
"""

from __future__ import annotations

from datetime import datetime, timedelta, timezone

from theo import accounts, feedback
from theo.llm import costs
from theo.store import AppDb

DAYS = 7                                        # how far back the "since you looked" counts go
SEEN = {"answers": "admin_seen_answers", "signins": "admin_seen_signins", "signups": "admin_seen_signups"}
SIGNIN_PROBLEMS = {"signup_failed", "login_failed", "invite_failed", "blocked"}


def _since(app: AppDb, what: str) -> str:
    week = (datetime.now(timezone.utc) - timedelta(days=DAYS)).isoformat()
    return max(accounts.setting(app, SEEN[what]), week)


def counts(app: AppDb) -> dict[str, int]:
    """How many of each need the owner, and the total."""
    events = accounts.events(app, DAYS)
    out = {
        "waiting": sum(p["waiting"] for p in accounts.people(app)),
        "feedback": len(feedback.everyone(app, 3650, include_done=False)),
        "answers": sum(p["at"] > _since(app, "answers") for p in costs.problems(app, DAYS)["problems"]),
        "signins": sum(e["kind"] in SIGNIN_PROBLEMS and e["at"] > _since(app, "signins") for e in events),
        "signups": sum(e["kind"] == "signup" and e["at"] > _since(app, "signups") for e in events),
    }
    return out | {"total": sum(out.values())}


def last_seen(app: AppDb) -> dict[str, str]:
    """When the owner last looked at each ("" if never), so the page can mark what is newer."""
    return {what: accounts.setting(app, key) for what, key in SEEN.items()}


def seen(app: AppDb, what: str) -> None:
    """The owner has looked at these (answers, signins or signups): count only newer ones."""
    if what not in SEEN:
        raise ValueError(f"Not something to mark seen: {what!r}")
    accounts.set_setting(app, SEEN[what], datetime.now(timezone.utc).isoformat())
