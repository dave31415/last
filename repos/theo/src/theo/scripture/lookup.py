"""Finding a passage from a description typed into the Bible reader ("the prodigal son", "the love
chapter"), when it can't be read as a reference (st.bible.resolve). One call to a small model, no
tools. Its reply is only a suggestion: the route checks it is a reference to a passage that
exists before the reader goes there.
"""

from __future__ import annotations

import re
import tempfile
import time
from collections import deque

from claude_agent_sdk import AssistantMessage, ClaudeAgentOptions, TextBlock, query

from theo import accounts, config
from theo.llm.llmproxy import Proxy
from theo.store import AppDb

MODEL = config.LOOKUP_MODEL

PROMPT = """You find Bible passages for a Bible reader's "go to" box. The reader typed something
that isn't a plain reference: a description of a passage ("the prodigal son", "where Jesus walks
on water"), a name for one ("the love chapter", "the Beatitudes"), or a badly garbled reference.

Reply with only the reference of the one passage they most likely mean, like "Luke 15:11-32" or
"1 Corinthians 13", using the book names of the 66-book Protestant Bible. No other words.
If it doesn't describe a passage in the Bible, reply with only: NONE"""


def allowed(app: AppDb, used: dict[int, deque], user_id: int) -> bool:
    """Whether this reader has lookups left in the last 24 hours (and count this one). used: when
    each reader's recent lookups were (theo.state.AppState.lookups_used)."""
    q, now = used.setdefault(user_id, deque()), time.time()
    while q and q[0] < now - 86400:
        q.popleft()
    if len(q) >= accounts.limit(app, "lookups_per_day"):          # per reader: cheap, not free
        return False
    q.append(now)
    return True


def _options(llm_url: str) -> ClaudeAgentOptions:
    return ClaudeAgentOptions(
        model=MODEL,
        system_prompt=PROMPT,
        tools=[],
        setting_sources=[],                    # no CLAUDE.md, settings or skills
        max_turns=1,
        cwd=tempfile.gettempdir(),             # outside the repo, so no project files are picked up
        env={"ANTHROPIC_BASE_URL": llm_url,   # through the cache
             "CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS": "1",
             # one call: no session title (a second call with the whole prompt) and no prompt
             # caching (a one-off request; caching would only add the write's premium)
             "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_PROMPT_CACHING": "1"},
    )


async def suggest(proxy: Proxy, text: str, user_id: int | None = None) -> str | None:
    """The model's reference for `text`, unchecked, or None if it found no passage. proxy: this
    server's API pass-through."""
    parts: list[str] = []
    # a pass-through path for this call alone, so its cost is logged against the reader
    key = proxy.register(user_id=user_id, chat=None, kind="lookup")
    try:
        async for msg in query(prompt=text[:200], options=_options(proxy.url(key))):
            if isinstance(msg, AssistantMessage):
                parts += [b.text for b in msg.content if isinstance(b, TextBlock)]
    finally:
        proxy.release(key)
    reply = " ".join("".join(parts).split()).strip(" .\"'")
    if not reply or re.fullmatch(r"none", reply, re.I):
        return None
    return reply.splitlines()[0][:80]
