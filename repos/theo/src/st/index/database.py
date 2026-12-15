"""The library's index (data/theology.db) as an object: IndexDb(settings.index_db).

A function that reads the index takes one (index_db: IndexDb) and opens it with connect(); the
query functions take the connection (st.index.query). The index is only read here: `st index`
writes a new file and puts it in place of the old one (st.index.build). Its tables are the .sql
files in st/index/sql."""

from __future__ import annotations

import re
import sqlite3
from pathlib import Path

from st.errors import NotReady


class Connection(sqlite3.Connection):
    path: Path                               # the index file this is open on (the vectors sit beside it)
    hidden: frozenset[str] = frozenset()     # works this connection doesn't show


class IndexDb:
    """The index in this file (st.settings: index_db). Nothing is opened until connect()."""

    def __init__(self, path: Path):
        self.path = path

    def connect(self, hidden: frozenset[str] | set[str] = frozenset()) -> Connection:
        """Open it, read-only. `hidden` works disappear from every query: temporary views named
        works, nodes, chunks and passages, which SQLite resolves before the tables, show only the
        other works (st.licence decides who sees what; an `st` command hides its settings' ST_HIDE)."""
        if not self.path.exists():
            raise NotReady("No index yet. Run: st index")
        db = sqlite3.connect(f"file:{self.path}?mode=ro", uri=True, factory=Connection)
        db.path = self.path
        db.row_factory = sqlite3.Row
        hidden = frozenset(hidden)
        if hidden:
            if not all(re.fullmatch(r"[\w-]+", w) for w in hidden):
                raise ValueError(f"bad work ID in {sorted(hidden)}")
            ids = ",".join(f"'{w}'" for w in sorted(hidden))
            work_of = "substr(node_id, 1, instr(node_id || '.', '.') - 1)"
            hide_works = f"""
                CREATE TEMP VIEW works AS SELECT * FROM main.works WHERE id NOT IN ({ids});
                CREATE TEMP VIEW nodes AS SELECT * FROM main.nodes WHERE work_id NOT IN ({ids});
                CREATE TEMP VIEW chunks AS SELECT * FROM main.chunks WHERE {work_of} NOT IN ({ids});
            """
            db.executescript(hide_works)
            has_passages = "SELECT 1 FROM main.sqlite_master WHERE name='passages'"
            if db.execute(has_passages).fetchone():
                hide_passages = f"CREATE TEMP VIEW passages AS SELECT * FROM main.passages WHERE work_id NOT IN ({ids})"
                db.execute(hide_passages)
            db.hidden = hidden
        return db
