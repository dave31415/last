"""Theo's databases (theo.store): made on first use, upgraded when a table has gained a column."""

from __future__ import annotations

import sqlite3

from theo.store import AppDb, CacheDb, UsageDb


def tables(path) -> set[str]:
    with sqlite3.connect(path) as db:
        return {r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table'")}


def test_nothing_is_made_until_a_database_is_used(tmp_path):
    cache = CacheDb(tmp_path / "data")
    assert not (tmp_path / "data").exists()
    cache.connect().close()
    assert tables(tmp_path / "data" / "llm_cache.db") == {"responses"}
    assert not (tmp_path / "data" / "app.db").exists()


def test_app_db_has_every_table_and_rows_by_name(tmp_path):
    app = AppDb(tmp_path)
    with app.connect() as db:
        assert db.execute("SELECT value FROM settings WHERE key='prefs_since'").fetchone()["value"]
    assert {"users", "api_calls", "feedback", "public_pages", "summaries", "explanations",
            "terse_answers"} <= tables(tmp_path / "app.db")


def test_an_older_database_gains_the_columns_added_since(tmp_path):
    with sqlite3.connect(tmp_path / "usage.db") as old:
        old.execute("CREATE TABLE answers (id INTEGER PRIMARY KEY, at TEXT)")
        old.execute("INSERT INTO answers (at) VALUES ('2026-01-01')")
    with UsageDb(tmp_path).connect() as db:
        assert db.execute("SELECT report_asked FROM answers").fetchone()[0] == 1


def test_a_deleted_file_is_made_again(tmp_path):
    cache = CacheDb(tmp_path)
    cache.connect().close()
    cache.path.unlink()
    cache.connect().close()
    assert tables(cache.path) == {"responses"}
