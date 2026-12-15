"""Theo runs the lookup service (st.server) beside itself, so the agent's `st` commands start warm:
started with Theo, restarted if it stops, stopped with Theo. THEO_LOOKUPS=0 leaves it out
(theo.settings: each `st` command then loads everything itself, as before)."""

from __future__ import annotations

import asyncio
import contextlib
import logging
import sys

RESTART_AFTER = 5.0      # seconds, after the service stops unexpectedly
log = logging.getLogger("theo.lookups")


async def supervise() -> None:
    """Keep one service running until cancelled (Theo shutting down), then stop it."""
    proc: asyncio.subprocess.Process | None = None
    try:
        while True:
            proc = await asyncio.create_subprocess_exec(sys.executable, "-m", "st.client", "server")
            code = await proc.wait()
            log.error("lookup service stopped (exit %s); restarting in %.0fs", code, RESTART_AFTER)
            await asyncio.sleep(RESTART_AFTER)
    finally:
        if proc and proc.returncode is None:
            proc.terminate()
            with contextlib.suppress(Exception):
                await asyncio.wait_for(proc.wait(), 5)
