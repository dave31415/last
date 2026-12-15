"""What a running Theo keeps in memory: one AppState per app.

theo.api.create_app makes it and keeps it on the app; a route asks for it with
Depends(theo.routes.auth.app_state) and passes the part a function needs. Nothing here is saved:
a restart begins empty. What is kept on disk has its own module (theo.accounts, theo.llm.costs, ...)."""

from __future__ import annotations

import threading
from collections import deque
from dataclasses import dataclass, field
from pathlib import Path

from theo.chat.sessions import Sessions
from theo.countries import Countries
from theo.llm.llmproxy import Proxy
from theo.settings import Settings
from theo.store import AppDb, CacheDb, UsageDb
from theo.scripture.summaries import Jobs


@dataclass
class AppState:
    proxy: Proxy                 # the API pass-through: its secret paths, cache counts, connection
    sessions: Sessions           # the chats open now
    jobs: Jobs                   # chapter summaries and quick explanations being written
    # client address -> its recent failed sign-ins: when, and the username tried (theo.routes.auth)
    sign_in_failures: dict[str, list[tuple[float, str]]] = field(default_factory=dict)
    failures_lock: threading.Lock = field(default_factory=threading.Lock)
    # held while an account is made by signing up, so that the limits on sign-ups count each one
    sign_up_lock: threading.Lock = field(default_factory=threading.Lock)
    # which country an address is in (theo.routes.auth)
    countries: Countries = field(default_factory=Countries)
    # reader -> when their recent passage lookups by description were (theo.scripture.lookup)
    lookups_used: dict[int, deque] = field(default_factory=dict)
    # reader -> when their library searches in the last minute were (theo.search)
    searches_made: dict[int, deque] = field(default_factory=dict)
    # (index build, hidden works) -> the Sources page's data (theo.routes.library)
    library_cache: dict[tuple[str, frozenset[str]], dict] = field(default_factory=dict)
    # data folder -> when the search over saved conversations was last brought up to date
    # (time.monotonic(); theo.routes.chat)
    conversations_searched: dict[Path, float] = field(default_factory=dict)
    # (index build, hidden works) -> the glossary's term list (theo.routes.library)
    glossary_cache: dict[tuple[str, frozenset[str]], dict] = field(default_factory=dict)
    # data folder -> each of Theo's databases in it (theo.store), made once: a Database remembers
    # that its tables are ready. The tests move the folder.
    _app_dbs: dict[Path, AppDb] = field(default_factory=dict)
    _usage_dbs: dict[Path, UsageDb] = field(default_factory=dict)
    _cache_dbs: dict[Path, CacheDb] = field(default_factory=dict)

    def app_db(self, data_dir: Path) -> AppDb:
        return self._app_dbs.setdefault(data_dir, AppDb(data_dir))

    def usage_db(self, data_dir: Path) -> UsageDb:
        return self._usage_dbs.setdefault(data_dir, UsageDb(data_dir))

    def cache_db(self, data_dir: Path) -> CacheDb:
        return self._cache_dbs.setdefault(data_dir, CacheDb(data_dir))


def create(settings: Settings) -> AppState:
    proxy = Proxy(settings.llm_base, settings.upstream)
    return AppState(proxy=proxy, sessions=Sessions(proxy), jobs=Jobs(proxy))


def of(app) -> AppState:
    """The state of this app (FastAPI), as create_app stored it."""
    return app.state.theo
