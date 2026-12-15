"""How a Theo server is run, read from the environment in one place: load().

Nothing else in Theo reads the environment. `theo serve` loads the settings, applies its options
and builds the app from them (theo.api.create_app); the app keeps them (of(app)) and the routes
pass on what each function needs.

Not here: the fixed choices that change with the code (theo.config), and what the owner changes
on the admin page while Theo runs (theo.accounts: limits, the sign-up question).

The variables:

  THEO_PORT            the port this server listens on: the agent's API calls come back to it
  THEO_AUTH=off        no sign-in: one local user, the owner (theo serve --no-auth)
  THEO_CACHE=0         don't use or fill the API response cache (theo serve --no-cache)
  THEO_LOOKUPS=0       don't run the lookup service (st.server) beside the server
  THEO_LOG_LEVEL       how much is logged (default INFO; DEBUG adds every API call)
  THEO_UPSTREAM        where the agent's API calls really go; else ANTHROPIC_BASE_URL (a gateway
                       already set for Claude Code); else the Anthropic API
  THEO_LLM_LOG         a folder to write each API request's body to
  CLAUDE_CONFIG_DIR    Claude Code's folder (default ~/.claude), where its transcripts are

Where the library is comes from st.settings (ST_DATA): Theo keeps its own files in the same data
folder, and reads the library's index there.
"""

from __future__ import annotations

import os
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

from st import settings as st_settings

ANTHROPIC_API = "https://api.anthropic.com"


@dataclass(frozen=True)
class Settings:
    port: int = 8000
    auth: bool = True                 # readers sign in
    cache: bool = True                # the API response cache is used and filled
    lookups: bool = True              # the lookup service runs beside the server
    log_level: str = "INFO"
    upstream: str = ANTHROPIC_API     # where the agent's API calls are forwarded
    llm_log: Path | None = None       # a folder for each API request's body
    claude_home: Path = Path.home() / ".claude"
    # Where Theo keeps its own files (accounts and costs in app.db, usage.db, llm_cache.db), and
    # the library's index, which it only reads. Both in st's data folder unless set apart.
    data: Path = st_settings.ROOT / "data"
    index_db: Path = st_settings.ROOT / "data" / "theology.db"

    @property
    def llm_base(self) -> str:
        """This server's API pass-through (theo.llm.llmproxy): an agent sends its calls to
        <llm_base>/<its secret key>."""
        return f"http://127.0.0.1:{self.port}/llm"


def load(env: Mapping[str, str] | None = None) -> Settings:
    env = os.environ if env is None else env
    library = st_settings.load(env)
    # The agent's own ANTHROPIC_BASE_URL points back at this server (/llm/<key>): never upstream.
    gateway = env.get("ANTHROPIC_BASE_URL", "")
    upstream = env.get("THEO_UPSTREAM") or (gateway if "/llm/" not in gateway else None) or ANTHROPIC_API
    return Settings(
        port=int(env.get("THEO_PORT", "8000")),
        auth=env.get("THEO_AUTH", "on") != "off",
        cache=env.get("THEO_CACHE", "1") not in ("0", "false", "off", "no"),
        lookups=env.get("THEO_LOOKUPS", "1") != "0",
        log_level=env.get("THEO_LOG_LEVEL", "INFO").upper(),
        upstream=upstream.rstrip("/"),
        llm_log=Path(env["THEO_LLM_LOG"]) if env.get("THEO_LLM_LOG") else None,
        claude_home=Path(env.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude"),
        data=library.data,
        index_db=library.index_db,
    )


def export(settings: Settings) -> None:
    """Put what `theo serve`'s options decide into this process's environment, for the server
    process that `--reload` starts afresh on each change: it can only be told this way, and reads
    it back with load()."""
    os.environ["THEO_PORT"] = str(settings.port)
    os.environ["THEO_AUTH"] = "on" if settings.auth else "off"
    os.environ["THEO_CACHE"] = "1" if settings.cache else "0"


def of(app) -> Settings:
    """The settings a running app (theo.api.create_app) was built with."""
    return app.state.settings
