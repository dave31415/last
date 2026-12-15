"""Theo's fixed choices: which models do what, and how long an idle chat is kept. They change
with the code (tested and committed), not per server.

What the owner may change while Theo runs (limits, the sign-up question, the site's address) is
kept in app.db and set on the admin page (theo.accounts: LIMITS, setting). Secrets (API keys) stay
in the environment: deploy/theo.env on a server."""

# The answering agent's model; None: Claude Code's default for the account.
MODEL: str | None = None
# Short titles for saved conversations (theo.chat.summarize).
SUMMARY_MODEL = "claude-haiku-5-5"
# Finding a Bible passage from a description in the reader (theo.scripture.lookup).
LOOKUP_MODEL = "claude-haiku-5-5"
# Summaries of the commentaries on a Bible chapter (theo.scripture.summaries).
NOTES_MODEL = "claude-sonnet-5-5"
# An idle chat's Claude Code process is shut down after this long, and resumed from its
# transcript on the next question.
SUSPEND_MINUTES = 10
