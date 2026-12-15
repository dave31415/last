"""How a chat's Claude Code process is set up: study mode's folder and settings, what the reader
is told about themselves and the works they don't see, and where its API calls go."""

from __future__ import annotations

from claude_agent_sdk.types import SystemPromptPreset
import json

from claude_agent_sdk import (
    ClaudeAgentOptions,
    HookMatcher,
    PermissionResultDeny,
)
from claude_agent_sdk.types import HookContext, HookInput, HookJSONOutput

from st import catalog
from st import settings as st_settings
from theo.chat import commands
from theo.paths import STUDY_DIR
from theo import config


READER = """# Who you are answering

The reader is a member of the church using Theo, not a developer. Answer in the terms of the
library and its books only: never mention commands, tools, node IDs, files, the index, Claude Code,
or how Theo works inside. If something can't be found, say so plainly ("the library has nothing on
this") rather than describing the search. Cite as usual."""


def alternatives_note(hidden: frozenset[str]) -> str:
    """For a chat that can't see some works: which public-domain texts stand in for them, so the
    study instructions' examples (`st read wcf.11.1`) still lead somewhere, and which works named
    in the instructions aren't here at all (Grudem, Bavinck), so the agent doesn't go looking."""
    pairs = [(e.alternative_to, wid) for wid, e in catalog.entries().items()
             if e.alternative_to in hidden and wid not in hidden]
    replaced = {a for a, _ in pairs}
    entries = catalog.entries()
    # A work hidden only as a duplicate of one this chat sees (the owner's 1647 Westminster texts,
    # beside the PCA's) isn't missing: listing it would tell the agent the Westminster Standards
    # aren't here at all.
    duplicates = {w for w in hidden if entries.get(w) and entries[w].alternative_to
                  and entries[w].alternative_to not in hidden}
    missing = [catalog.work(w).display for w in sorted(hidden - replaced - duplicates) if entries.get(w)]
    if not pairs and not missing:
        return ""
    out = ["# Texts in this library"]
    if pairs:
        lines = [f"- `{a}` → `{b}` ({catalog.work(b).display})" for a, b in pairs]
        out.append("Some works named in these instructions aren't available here; use the text listed in "
                   "their place, with the same numbering (`" + pairs[0][0] + ".11.1` → `" + pairs[0][1]
                   + ".11.1`):\n" + "\n".join(lines))
    if missing:
        out.append("These works named in these instructions aren't in this library at all: "
                   + "; ".join(missing) + ". Don't search for them or cite them. If the reader asks for "
                   "one, say it isn't available here and answer from the library's other books.")
    return "\n\n".join(out)


# The one folder the owner's Read tool opens: the works as Markdown, as study/.claude/settings.json
# names it (additionalDirectories). Wherever a link leads is checked, not the path as written.
BOOKS = STUDY_DIR.parent / "data" / "books"


async def _deny(tool_name, tool_input, context):
    """Anything the study settings don't already allow is refused; there is nobody to ask."""
    return PermissionResultDeny(message="Study mode only allows `uv run st` commands.")


def _refuse(why: str) -> HookJSONOutput:
    return {"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny",
                                   "permissionDecisionReason": why}}


async def check_tool_call(call: HookInput, tool_use_id: str | None, context: HookContext) -> HookJSONOutput:
    """Before every tool call (a PreToolUse hook): a shell command runs only if theo.chat.commands
    allows it, Read opens only the books, and only Bash, Skill and Read go on to Claude Code's own
    rules, which a chat's settings narrow further. Claude Code's rules alone let read-only commands through in the
    folder that holds every chat's transcript."""
    tool, given = str(call.get("tool_name")), call.get("tool_input")
    given = given if isinstance(given, dict) else {}
    if tool == "Bash":
        if given.get("run_in_background") or given.get("dangerouslyDisableSandbox"):
            return _refuse("Run the command plainly: not in the background, not outside the sandbox.")
        command = given.get("command")
        why = commands.check(command) if isinstance(command, str) else "No command given."
        return _refuse(why) if why else {}
    if tool == "Read":                      # the owner's chat only: a reader's has no Read tool
        path = given.get("file_path")
        if isinstance(path, str) and (STUDY_DIR / path).resolve().is_relative_to(BOOKS.resolve()):
            return {}
        return _refuse("Read only opens the books under data/books; use `uv run st` for everything else.")
    if tool == "Skill":
        return {}
    return _refuse("Study mode only allows `uv run st` commands.")


def agent_options(llm_url: str, resume: str | None = None, append: str = "",
             hidden: frozenset[str] = frozenset(), reader: bool = False,
             settings: list[list[str]] | None = None) -> ClaudeAgentOptions:
    """llm_url: the chat's secret path on the local API pass-through (never sent to the
    browser). hidden: works this chat's `st` commands don't show. reader: someone other than
    the owner, whose chat has no Read tool, so every text comes through `st` and its hiding.
    settings: the reader's settings in words (theo.reader.prefs.describe); the Stop hook saves them with
    each question of the conversation (st.conversation)."""
    env = {"ANTHROPIC_BASE_URL": llm_url,
           # Study mode has no use for the repo's git status, and it changes the prompt.
           "CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS": "1",
           **st_settings.for_agent(hidden, json.dumps(settings) if settings else "", reader)}
    prompt: SystemPromptPreset = {"type": "preset", "preset": "claude_code"}
    if append:
        prompt["append"] = append
    return ClaudeAgentOptions(
        env=env,
        cwd=STUDY_DIR,
        setting_sources=["project", "local"],
        # The reader's answer preferences (theo.reader.prefs) are appended to the study prompt.
        system_prompt=prompt,
        tools=["Bash", "Skill"] if reader else ["Bash", "Read", "Skill"],
        can_use_tool=_deny,
        # Every tool call passes Theo's own check first; if the check itself fails, the call is refused.
        hooks={"PreToolUse": [HookMatcher(hooks=[check_tool_call], on_failure="block")]},
        include_partial_messages=True,
        model=config.MODEL,
        resume=resume,
    )
