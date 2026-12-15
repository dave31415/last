"""The settings of an `st` process, read from the environment in one place: load().

Nothing else in `st` reads the environment. An entry point (the `st` command, the lookup service,
a script) calls load() once and passes the Settings on. Kept to the standard library, because the
`st` client imports it and must start in a few milliseconds.

The variables:

  ST_DATA, ST_TEXTS        the library's folders, when not the project's data/ and texts/ (the
                           tests' fixture library)
  ST_SOCKET                the lookup service's socket, when not DATA/st.sock
  ST_DIRECT=1              the client always runs the command itself
  ST_SERVICE_ONLY=1        the client never does: an error if the service can't take it
  ST_HIDE                  comma-separated work IDs this reader may not see. Theo sets it for the
                           `st` commands of a chat's agent.
  THEO_SETTINGS            the reader's settings in words, as JSON: Theo sets it for a chat's agent,
                           and the Stop hook (st save-conversation) saves it with the conversation
  ST_FROM_READER=1         the command comes from the chat of a reader who isn't the owner. Theo
                           sets it; `st log-improvement` marks its entries with it
  TYPESAFE_API_KEY         the key for Jev; else the file TYPESAFE_API_KEY_FILE names
"""

from __future__ import annotations

import os
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_KEY_FILE = Path.home() / ".config" / "jev" / "api_key.txt"


@dataclass(frozen=True)
class Settings:
    data: Path                        # what st and Theo build or collect: books, index, caches
    texts: Path                       # the source texts
    socket: Path                      # the lookup service's socket
    direct: bool = False              # the client runs every command itself
    service_only: bool = False        # the client never runs a command itself
    hidden: frozenset[str] = frozenset()    # works this reader may not see
    reader_settings: str = ""         # THEO_SETTINGS as given (JSON), "" in terminal study mode
    from_reader: bool = False         # run by the chat of a reader who isn't the owner
    typesafe_api_key: str = ""        # the key for Jev, if given directly
    typesafe_api_key_file: Path = DEFAULT_KEY_FILE

    @property
    def books_dir(self) -> Path:
        """The works as Markdown, written by `st ingest`."""
        return self.data / "books"

    @property
    def index_db(self) -> Path:
        """The SQLite index, written by `st index`. The vectors and the caches sit beside it."""
        return self.data / "theology.db"


def for_agent(hidden: frozenset[str] = frozenset(), reader_settings: str = "",
              reader: bool = False) -> dict[str, str]:
    """The variables to add to the environment of a chat's agent, so that its `st` commands load
    these settings (the works to hide; the reader's settings as JSON, saved with the conversation;
    whether the chat is a reader's and not the owner's)."""
    env = {}
    if reader:
        env["ST_FROM_READER"] = "1"
    if hidden:
        env["ST_HIDE"] = ",".join(sorted(hidden))
    if reader_settings:
        env["THEO_SETTINGS"] = reader_settings
    return env


def environment() -> dict[str, str]:
    """This process's environment, as the client sends it to the lookup service with a command:
    the service reads the command's settings from it with load()."""
    return dict(os.environ)


def load(env: Mapping[str, str] | None = None) -> Settings:
    """The settings in `env`: this process's environment, or the one a client sent the lookup
    service with its command."""
    env = os.environ if env is None else env
    data = Path(env["ST_DATA"]) if env.get("ST_DATA") else ROOT / "data"
    return Settings(
        data=data,
        texts=Path(env["ST_TEXTS"]) if env.get("ST_TEXTS") else ROOT / "texts",
        socket=Path(env["ST_SOCKET"]) if env.get("ST_SOCKET") else data / "st.sock",
        direct=bool(env.get("ST_DIRECT")),
        service_only=bool(env.get("ST_SERVICE_ONLY")),
        hidden=frozenset(w for w in env.get("ST_HIDE", "").split(",") if w),
        reader_settings=env.get("THEO_SETTINGS") or "",
        from_reader=bool(env.get("ST_FROM_READER")),
        typesafe_api_key=env.get("TYPESAFE_API_KEY", "").strip(),
        typesafe_api_key_file=Path(env.get("TYPESAFE_API_KEY_FILE") or DEFAULT_KEY_FILE).expanduser(),
    )
