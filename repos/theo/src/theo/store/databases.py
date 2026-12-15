"""Theo's three databases, each a Database with its own class: AppDb(data_dir).

    app.db         accounts, costs, feedback, public pages, the summaries, explanations and book
                   introductions kept
    usage.db       what each answer was sent and what it used
    llm_cache.db   the API response cache

A function takes the one it uses (app: AppDb): its signature says which database it touches, and
the type checker refuses the wrong one. Each class only says which file, which tables and which
columns added since; Database does the rest. Nothing is opened or made until one is used."""

from __future__ import annotations

from datetime import datetime, timezone
from pathlib import Path
from theo.store.database import Database


class AppDb(Database):
    """app.db in Theo's data folder (theo.settings: data)."""

    def __init__(self, data_dir: Path):
        full_path = data_dir / "app.db"
        schema = "app.sql"
        # columns added to its tables since each was first made
        columns_added = {
            "users": {"last_seen": "TEXT",                           # 2026-12: Right now in Usage
                      "status": "TEXT NOT NULL DEFAULT 'approved'",  # 2026-12: sign-up
                      "daily_limit": "INTEGER",
                      "approved_at": "TEXT",                         # 2026-12: approval starts the day afresh
                      "abroad": "INTEGER NOT NULL DEFAULT 0"},       # 2026-12: may sign in from outside the US
            # how each answer ended (ok, error, stopped, empty), the error, the Claude Code
            # session, and whether the conversation was saved
            "answer_times": {"outcome": "TEXT", "error": "TEXT", "session": "TEXT", "saved": "INTEGER"},
            "feedback": {"done": "INTEGER NOT NULL DEFAULT 0"},      # 2026-12: admin page
            "public_pages": {"turns": "TEXT",                        # before threads
                             "featured": "INTEGER",                  # before the front page's examples
                             "deleted": "TEXT"},                     # before conversations could be deleted
        }
        # when answer settings moved from the browser to the account (2026-12): an older account
        # takes its browser's settings once (adopts_browser_prefs); a newer one starts from the defaults
        prefs_since = ("INSERT OR IGNORE INTO settings VALUES ('prefs_since', ?)",
                       (datetime.now(timezone.utc).isoformat(),))
        super().__init__(full_path, schema, columns_added, seed=(prefs_since,), rows=True)


class UsageDb(Database):
    """usage.db in Theo's data folder."""

    def __init__(self, data_dir: Path):
        full_path = data_dir / "usage.db"
        schema = "usage.sql"
        # added since the table was first made: logs from before the column existed lack it
        columns_added = {"answers": {"report_asked": "INTEGER DEFAULT 1"}}
        super().__init__(full_path, schema, columns_added)


class CacheDb(Database):
    """llm_cache.db in Theo's data folder."""

    def __init__(self, data_dir: Path):
        full_path = data_dir / "llm_cache.db"
        schema = "llm_cache.sql"
        # added since the table was first made: before responses were tagged with their chat
        columns_added = {"responses": {"chat": "TEXT", "conversation": "TEXT"}}
        super().__init__(full_path, schema, columns_added)
