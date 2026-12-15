"""Theo's own databases (three SQLite files in its data folder) as objects.

    app = AppDb(settings.data)
    def username_of(app: AppDb, user_id): ...

Modules: database (the Database class: one file, its tables, connect()), databases (Theo's three:
AppDb, UsageDb, CacheDb). The tables themselves are the .sql files here; the queries live with the feature that owns each table."""

from theo.store.database import Database
from theo.store.databases import AppDb, CacheDb, UsageDb

__all__ = ["AppDb", "CacheDb", "Database", "UsageDb"]
