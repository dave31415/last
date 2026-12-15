"""Pure helpers for the web UI: plain-language activity labels for tool calls, and turning the
answer's Sources bullets into links to the passages they name.

Answers cite in readable form (the bullets `st sources` prints), not by node ID. The backend
sees the commands the agent ran, so it knows which IDs went into `st sources`; it renders each
ID's source line exactly as `st sources` does and links the matching bullet.
"""

from __future__ import annotations

import re
import shlex
from collections.abc import Callable

from st.conversation import NODES_IN_SOURCES

NODE_LINK = "#node:"          # href prefix the front end opens in the side panel


def cited_ids(commands: list[str]) -> list[str]:
    """Node IDs passed to `st sources`, in order, without repeats."""
    out: list[str] = []
    for cmd in commands:
        for m in NODES_IN_SOURCES.finditer(cmd):
            for nid in m.group(1).split():
                if nid not in out:
                    out.append(nid)
    return out


def _key(line: str) -> str:
    """A source line for matching: the agent sometimes retypes a bullet instead of pasting it,
    with straight quotes for curly ones, a hyphen for a dash or the emphasis stars dropped."""
    plain: dict[str, str | int | None] = {"\u2018": "'", "\u2019": "'", "\u201c": '"', "\u201d": '"',
                                          "\u2013": "-", "\u2014": "-", "*": None, "_": None}
    t = line.strip().translate(str.maketrans(plain))
    return " ".join(t.split()).casefold()


def link_sources(answer: str, lines: dict[str, str]) -> str:
    """Make each bullet `- <source line>` in answer a link to its node.

    lines maps a node ID to its source line (as `st sources` prints it). A bullet that matches
    no line is left as it is."""
    by_line = {_key(line): nid for nid, line in lines.items()}

    def sub(m: re.Match) -> str:
        text = m.group(2).strip()
        nid = by_line.get(_key(text))
        if not nid:
            return m.group(0)
        label = text.replace("[", "\\[").replace("]", "\\]")
        return f"{m.group(1)}[{label}]({NODE_LINK}{nid})"

    return re.sub(r"^(\s*[-*] )(.+)$", sub, answer, flags=re.M)


# st options that take a value (from `st <command> --help`).
_VALUED = {"-c", "--category", "-k", "--k", "-w", "--works", "--within", "-i", "-t", "--tag",
           "-m", "--max-words", "-d", "--depth", "--pool", "--threshold", "-v", "--versions",
           "--version", "--kind", "--what", "--suggestion", "--evidence"}

_VERBS = {
    "search": "Searching",
    "read": "Reading",
    "toc": "Browsing the contents of",
    "verse": "Looking up",
    "bible-search": "Searching the Bible for",
    "sources": "Listing the sources",
    "cite": "Checking a citation",
    "topic": "Looking up the topic",
    "works": "Checking the library",
    "near": "Looking near",
    "log-improvement": "Noting something for the developers",
}


def _without_redirections(tokens: list[str]) -> list[str]:
    """Drop redirections (`2>&1`, `>/dev/null`, `2> err`): their numbers and targets aren't arguments."""
    clean: list[str] = []
    skip_target = False
    for tok in tokens:
        if skip_target:                           # the redirection's target: &1, a file
            skip_target = False
            continue
        if tok and set(tok) <= set("<>&") and ("<" in tok or ">" in tok):
            if clean and clean[-1].isdigit():
                clean.pop()                       # the file descriptor: the 2 of 2>&1
            skip_target = True
            continue
        clean.append(tok)
    return clean


def _is_st(argv: list[str]) -> bool:
    return "st" in argv and argv.index("st") + 1 < len(argv)


def _first_st_command(tokens: list[str]) -> list[str] | None:
    """The first `st` command in a chain like `uv run st read X && uv run st sources X`: what
    follows `st` (the subcommand and its arguments), or None if there is none."""
    argv: list[str] = []
    for tok in tokens + [";"]:
        if tok and all(c in "();<>|&" for c in tok):
            if _is_st(argv):
                break
            argv = []
        else:
            argv.append(tok)
    return argv[argv.index("st") + 1:] if _is_st(argv) else None


def _positional(args: list[str]) -> list[str]:
    """The positional arguments only: options and their values dropped."""
    out, skip = [], False
    for a in args:
        if skip:
            skip = False
        elif a.startswith("-"):
            skip = a in _VALUED and "=" not in a
        else:
            out.append(a)
    return out


def _st_label(sub: str, args: list[str], cite: Callable[[str], str] | None) -> str:
    """The status line for one `st` subcommand with these positional arguments."""
    verb = _VERBS.get(sub, "Looking something up")
    if sub == "topic" and not args:
        return "Listing the topics"
    if sub in ("sources", "works", "log-improvement", "cite") or not args:
        return verb
    if sub == "find":
        return f"Looking for “{args[0]}”"
    target = args[0]
    if sub in ("read", "toc", "near") and cite:
        try:
            target = cite(target)
        except BaseException:          # unknown node: keep the ID
            pass
    if sub in ("search", "bible-search", "topic"):
        target = f"“{target}”"
    return f"{verb} {target}"


def activity(tool: str, tool_input: dict, cite: Callable[[str], str] | None = None) -> str:
    """A short, non-technical status line for one tool call. cite(node_id) -> str is optional
    and turns node IDs into readable citations."""
    if tool == "Skill":
        return "Doing a thorough lookup across the library"
    if tool == "Read":
        return "Reading a book"
    if tool != "Bash":
        return "Working"
    try:
        lex = shlex.shlex(tool_input.get("command", ""), posix=True, punctuation_chars=True)
        lex.whitespace_split = True
        tokens = list(lex)
    except ValueError:
        return "Looking something up"
    rest = _first_st_command(_without_redirections(tokens))
    if not rest:
        return "Looking something up"
    return _st_label(rest[0], _positional(rest[1:]), cite)
