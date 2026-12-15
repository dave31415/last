"""Deleting a saved conversation, everywhere its words are kept.

Removed: the conversation's Markdown (conversations/<name>.md) and its entries in .sessions.json
and .settings.json; Claude Code's transcript and per-session files (claude/projects/*/<id>.jsonl,
session-env/<id>, …), which "continue this conversation" resumes from; who it belonged to
(app.db chats); the answer log's copy of its questions and what they read (usage.db); its
answers in the response cache (theo.llm.llmcache, those tagged with the conversation); and the Terse
versions kept of its answers (theo.chat.summarize); its questions and answers in the search over
past conversations (theo.chat.search). Its public links stay, so a shared link doesn't
just break, but say the conversation was deleted and hold none of it (theo.public.mark_deleted).

Kept, holding no words: the cost and timing logs (theo.llm.costs) and the questions counted against
each reader's limit (app.db questions), so deleting gives no question back. Feedback someone sent
keeps what they sent. Nightly backups age out after 30 days (deploy/backup.sh)."""

from __future__ import annotations

import json
import re
import shutil
from pathlib import Path

from theo import accounts, public
from theo.llm import llmcache
from theo.chat import search, usage
from theo.chat import summarize as summarizer
from theo.store import AppDb, CacheDb, UsageDb

ID = re.compile(r"^[\w-]+$")


def _drop_key(path: Path, key: str) -> None:
    try:
        data = json.loads(path.read_text())
    except (OSError, ValueError):
        return
    if key in data:
        del data[key]
        path.write_text(json.dumps(data, indent=1))


def claude_files(claude_home: Path, session_id: str) -> list[Path]:
    """Claude Code's files for one session: its transcript, and anything named after it in the
    folders beside (session-env/<id>, todos/<id>-…, a projects/*/<id>/ folder of tool results)."""
    if not ID.match(session_id or ""):
        return []
    home = claude_home
    found = list(home.glob(f"projects/*/{session_id}.jsonl")) + list(home.glob(f"projects/*/{session_id}"))
    found += [p for p in home.glob(f"*/{session_id}*") if p.parent.name not in ("projects", "plugins", "backups")]
    return sorted(set(found))


def delete(app_db: AppDb, usage_db: UsageDb, cache_db: CacheDb, path: Path, session_id: str | None,
           claude_home: Path) -> dict:
    """Delete a saved conversation (its file in conversations/) and, if known, everything kept
    under its Claude Code session ID, in Theo's files and in Claude Code's folder (claude_home).
    Returns what was removed, for the log and the tests."""
    sessions_file, settings_file = path.parent / ".sessions.json", path.parent / ".settings.json"
    removed: dict[str, int] = {}
    if path.is_file():
        path.unlink()
        removed["file"] = 1
    removed["search"] = search.forget(app_db, path.name)
    if session_id:
        _drop_key(sessions_file, session_id)
        _drop_key(settings_file, session_id)
        n = 0
        for p in claude_files(claude_home, session_id):
            if p.is_dir():
                shutil.rmtree(p, ignore_errors=True)
            else:
                p.unlink(missing_ok=True)
            n += 1
        removed["claude_files"] = n
        removed["owner"] = accounts.forget_chat(app_db, session_id)
        removed["answer_log"] = usage.forget(usage_db, session_id)
        removed["cached"] = llmcache.forget(cache_db, session_id)
        removed["terse"] = summarizer.forget(app_db, session_id)
        removed["public_links"] = public.mark_deleted(app_db, session_id)
    return removed
