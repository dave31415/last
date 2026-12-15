"""Terse answers: a short summary of a regular answer, made by a small model.

The research (searching and reading) is what an answer costs; writing it is cheap. So the agent
always writes the regular answer, and the terse one is derived from it here: one call, no tools,
no new claims. Every bracketed citation in the summary must appear in the original; any that
don't are reported so the UI can say so.

A summary made for an answer in a saved conversation is kept (data/app.db, table terse_answers),
so the Terse version is still there when the conversation is opened again (theo.chat.saved). Deleting
the conversation deletes them (theo.chat.forget).
"""

from __future__ import annotations


import json
import re
import tempfile
from datetime import datetime, timezone

from claude_agent_sdk import AssistantMessage, ClaudeAgentOptions, TextBlock, query

from theo import config, reader
from theo.llm.llmproxy import Proxy
from theo.store import AppDb


MODEL = config.SUMMARY_MODEL
CITATION = re.compile(r"\[[^\[\]]{2,120}\]")

PROMPT = """You shorten answers from a theology study tool. You are given one answer. Rewrite it
as a single paragraph of at most about 80 words.

Rules:
- Use only what the answer says. Add no claims, sources, examples or opinions of your own.
- Keep the most important points: the definition or main claim, and where the main authors or
  confessions differ, if the answer says they do.
- Keep citations exactly as written, in square brackets, e.g. [WSC Q. 33] or [Hodge, ST 3:118].
  Don't invent or reformat any. Keep at most three.
- Keep short quotations word for word, or leave them out.
- Output only the paragraph: no heading, no preamble, no Sources list."""


def _options(llm_url: str, audience: str = "") -> ClaudeAgentOptions:
    note = reader.summary_note(audience)          # e.g. a child's summary stays in a child's words
    return ClaudeAgentOptions(
        model=MODEL,
        system_prompt=PROMPT + (f"\n- {note}" if note else ""),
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


def unverified(summary: str, original: str) -> list[str]:
    """Citations in the summary that the original doesn't contain."""
    norm = lambda s: re.sub(r"\s+", " ", s).strip()
    have = {norm(c) for c in CITATION.findall(original)}
    return [c for c in CITATION.findall(summary) if norm(c) not in have]


async def summarize(proxy: Proxy, text: str, user_id: int | None = None, audience: str = "") -> dict:
    """{"text": the summary, "unverified": citations not found in the original}. proxy: this
    server's API pass-through."""
    parts: list[str] = []
    # a pass-through path for this call alone, so its cost is logged against the reader
    key = proxy.register(user_id=user_id, chat=None, kind="summary")
    try:
        async for msg in query(prompt=text, options=_options(proxy.url(key), audience)):
            if isinstance(msg, AssistantMessage):
                parts += [b.text for b in msg.content if isinstance(b, TextBlock)]
    finally:
        proxy.release(key)
    summary = "\n".join(p.strip() for p in parts if p.strip())
    return {"text": summary, "unverified": unverified(summary, text)}


# ---- kept summaries, for saved conversations


def keep(app: AppDb, conversation: str, question: str, summary: dict) -> None:
    """Keep the summary of the answer to `question` in a conversation (its Claude Code session);
    the latest summary of a question asked twice replaces the first."""
    with app.connect() as db:
        sql = ("INSERT OR REPLACE INTO terse_answers (conversation, question, text, unverified, created) "
               "VALUES (?,?,?,?,?)")
        db.execute(sql, (conversation, question.strip(), summary["text"],
                                          json.dumps(summary.get("unverified") or []),
                                          datetime.now(timezone.utc).isoformat(timespec="seconds")))


def kept(app: AppDb, conversation: str) -> dict[str, dict]:
    """question -> {"text", "unverified"}: the summaries kept for a conversation."""
    with app.connect() as db:
        sql = "SELECT question, text, unverified FROM terse_answers WHERE conversation=?"
        rows = db.execute(sql, (conversation,)).fetchall()
    return {r["question"]: {"text": r["text"], "unverified": json.loads(r["unverified"] or "[]")} for r in rows}


def forget(app: AppDb, conversation: str) -> int:
    with app.connect() as db:
        sql = "DELETE FROM terse_answers WHERE conversation=?"
        return db.execute(sql, (conversation,)).rowcount
