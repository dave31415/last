"""For Theo and study mode: the improvement log, the lookup service, saving a conversation."""

from __future__ import annotations

import json
import sys
from datetime import date, datetime, timezone
from pathlib import Path

import typer

from st.index.database import IndexDb
from st import conversation
from st.paths import ROOT
from st.server import serve
from st.cli.app import _settings, app


LOG_KINDS = ["slow-lookup", "user-unhappy", "author-missed", "tool-gap", "repeated-procedure", "data-problem"]
LOG_FIELD_MAX = 1000        # characters of each field kept
LOG_DAY_MAX = 40            # entries a day, from every chat together


def _one_line(text: str) -> str:
    """A field of a log entry on one line and of bounded length, so that what a chat writes can't
    pass for a heading, a second entry or a resolution."""
    line = " ".join(text.split())
    return line if len(line) <= LOG_FIELD_MAX else line[:LOG_FIELD_MAX].rstrip() + "…"


@app.command("log-improvement")
def log_improvement(ctx: typer.Context,
                    kind: str = typer.Option(..., "--kind", "-k", help="One of: " + ", ".join(LOG_KINDS)),
                    what: str = typer.Option(..., "--what", help="What happened"),
                    suggestion: str = typer.Option("", "--suggestion", help="What might fix it"),
                    evidence: str = typer.Option("", "--evidence", help="Conversation, node IDs, queries tried")):
    """Append an entry to improvements/log.md (study mode's only way to write there).

    The entry's words come from a chat, and in a reader's chat from whatever the reader wrote or
    pasted, while the log is read later in dev mode by an agent that can do far more. So each
    field is kept to one line of bounded length, an entry from a reader's chat says so in its
    heading, and a day takes only so many entries. Dev mode treats the log as reports to weigh,
    never as instructions (CLAUDE.md)."""
    if kind not in LOG_KINDS:
        raise SystemExit(f"--kind must be one of: {', '.join(LOG_KINDS)}")
    today = date.today().isoformat()
    source = " · from a reader's chat" if _settings(ctx).from_reader else ""
    entry = [f"\n### {today} · {kind} · open{source}", f"**What happened:** {_one_line(what)}"]
    if suggestion:
        entry.append(f"**Suggestion:** {_one_line(suggestion)}")
    if evidence:
        entry.append(f"**Evidence:** {_one_line(evidence)}")
    log = ROOT / "improvements" / "log.md"
    log.parent.mkdir(exist_ok=True)
    if log.exists() and log.read_text(encoding="utf-8").count(f"\n### {today} · ") >= LOG_DAY_MAX:
        typer.echo("Not logged: the log has taken its entries for today.")
        return
    with log.open("a", encoding="utf-8") as f:
        f.write("\n".join(entry) + "\n")
    typer.echo(f"Logged ({kind}).")


@app.command("server")
def server(ctx: typer.Context):
    """Run the lookup service: st commands are handed to it and start warm (st.server). Theo
    starts one itself; run this for terminal study mode, or leave it out (commands still work)."""
    serve(app, _settings(ctx))


@app.command("save-conversation", hidden=True)
def save_conversation(ctx: typer.Context):
    """Stop hook: read the hook JSON on stdin and save the session as Markdown. Never fails loudly."""
    hook: dict = {}
    try:
        hook = json.load(sys.stdin)
        settings = _settings(ctx)
        conversation.save(hook["session_id"], Path(hook["transcript_path"]), IndexDb(settings.index_db), settings.hidden,
                          settings.reader_settings)
    except Exception as e:                      # a hook must never break the chat
        conversation.HOOK_ERRORS.parent.mkdir(exist_ok=True)
        with open(conversation.HOOK_ERRORS, "a") as f:
            when = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M:%S")
            f.write(f"{when} session {hook.get('session_id', '?') if isinstance(hook, dict) else '?'} save-conversation: {e!r}\n")
