"""A SQLite database: where its file is, how its tables are made, and how to open it."""

from __future__ import annotations

import sqlite3
import threading
from pathlib import Path


class Database:
    """One SQLite database, kept in one file. connect() opens it; the first time, it makes the
    tables and any column a table has gained since the file was made.

    schema: the name of the .sql file beside this module that defines the tables (each statement
    safe to repeat).
    added: {table: {column: definition}}, columns added to a table since it was first made.
    seed: (sql, args) statements run once after that. rows: give rows as sqlite3.Row."""

    def __init__(self, path: Path, schema: str, added: dict[str, dict[str, str]] | None = None,
                 seed: tuple[tuple[str, tuple], ...] = (), rows: bool = False):
        self.path, self.schema, self.added, self.seed, self.rows = path, schema, added or {}, seed, rows
        self._ready = False
        self._lock = threading.Lock()

    def connect(self) -> sqlite3.Connection:
        """A new connection (a connection belongs to the thread that opened it, so none is kept)."""
        if not self._ready or not self.path.exists():
            with self._lock:
                self._prepare()
        return self._open()

    def _open(self) -> sqlite3.Connection:
        db = sqlite3.connect(self.path)
        if self.rows:
            db.row_factory = sqlite3.Row
        return db

    def _prepare(self) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        tables = (Path(__file__).parent / self.schema).read_text(encoding="utf-8")
        with self._open() as db:
            db.executescript(tables)
            for table, columns in self.added.items():
                columns_of = f"PRAGMA table_info({table})"
                have = {r[1] for r in db.execute(columns_of)}
                for column, definition in columns.items():
                    if column not in have:
                        add_column = f"ALTER TABLE {table} ADD COLUMN {column} {definition}"
                        db.execute(add_column)
            for sql, args in self.seed:
                db.execute(sql, args)
        db.close()
        self._ready = True
