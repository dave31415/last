"""Which commands a chat's agent may run: the check made on every tool call, in Theo's own code.

Claude Code's permission rules alone aren't enough. It lets read-only commands (`cat`, `ls`,
`head`) through inside the folders it treats as the session's own, without consulting the rules,
and one of those folders holds every chat's transcript. So Theo checks each call itself, before
Claude Code decides anything (a PreToolUse hook, theo.chat.options), and refuses what isn't on
this short list:

    uv run st <lookup command> [arguments] [2>&1]
        [| head, tail, cut, wc or sed -n, reading only what is piped to them] ...
    echo <plain words>                       (a separator between two lookups)
    several of these joined by `;`, `&&` or `||`

Everything else in the shell's language is refused: variables, `$(...)`, backticks, redirection
to or from a file, globs, `~`, loops, assignments, comments, background jobs. check() reads the
command the way the shell would (quotes, and what is special outside them) and allows it only if
every word is accounted for; anything it doesn't recognise is a refusal, not a guess.
"""

from __future__ import annotations

import re

# The `st` commands an answer needs. Left out on purpose: catalog (lists the works a reader may
# not see), server, save-conversation (the Stop hook runs it, not the agent), fetch, ingest, index.
LOOKUPS = frozenset({
    "topic", "works", "search", "toc", "read", "find", "near", "sources", "cite", "term", "verse",
    "commentary", "intros", "bible-search", "bibles", "places", "place", "people", "person",
    "events", "event", "log-improvement", "--help",
})

REFUSED = ("Not allowed here. Run only `uv run st <command> ...` with the lookup commands (search, "
           "read, find, toc, verse, sources and the rest of `uv run st --help`), optionally piped to "
           "head, tail, cut, wc or `sed -n 'A,Bp'`, and joined by `;` or `&&` (`echo ----` may separate them). No other "
           "programs, files, variables, loops, globs or redirection (`2>&1` is fine). ")

# Outside quotes, a word may be made of these only. Everything else there means something to the
# shell: globs (* ? [), ~, { }, !, #, \, < > ( ), $, `, and & on its own.
_PLAIN = re.compile(r"[A-Za-z0-9_.,:=/+@%^-]")
_OPERATORS = ("&&", "||", ";", "|")            # longest first
_DISCARDS = ("2>&1", "2>/dev/null", ">/dev/null")   # the only redirections: nothing is written


class Refused(Exception):
    """Why a command isn't allowed, in words for the agent."""


def _double_quoted(command: str, i: int) -> tuple[str, int]:
    """The text of a double-quoted string that opens at i, and where it ends (after the quote)."""
    text: list[str] = []
    i += 1
    while i < len(command):
        d = command[i]
        if d == '"':
            return "".join(text), i + 1
        if d in "$`":
            raise Refused(f"no {d} (even inside double quotes the shell expands it; use single quotes)")
        if d == "\\":
            if command[i + 1:i + 2] not in ('"', "\\"):
                raise Refused('no backslash inside double quotes, except \\" and \\\\')
            i += 1
            d = command[i]
        text.append(d)
        i += 1
    raise Refused("a quote is not closed")


def _quoted(command: str, i: int) -> tuple[str, int]:
    """The text of the quoted string that opens at i, and where it ends."""
    if command[i] == '"':
        return _double_quoted(command, i)
    close = command.find("'", i + 1)
    if close < 0:
        raise Refused("a quote is not closed")
    return command[i + 1:close], close + 1


def _starts(command: str, i: int, choices: tuple[str, ...]) -> str:
    """Which of `choices` the command has at i, or ""."""
    return next((c for c in choices if command.startswith(c, i)), "")


def _words(command: str) -> list[str | tuple[str]]:
    """The command as the shell would split it: words (str, quotes removed) and operators
    (1-tuples: `;`, `&&`, `||`, `|`). `2>&1` and `>/dev/null` are dropped. Raises Refused at
    anything not understood."""
    out: list[str | tuple[str]] = []
    word: list[str] | None = None            # None between words; [] is an empty quoted word
    i = 0
    while i < len(command):
        c = command[i]
        piece: str | None = None             # what this step adds to the current word
        discard = _starts(command, i, _DISCARDS) if word is None else ""
        if discard and command[i + len(discard):i + len(discard) + 1] in ("", " ", "\t", ";", "|", "&"):
            i += len(discard)
            continue
        if c in "'\"":
            piece, i = _quoted(command, i)
        elif _PLAIN.match(c):
            piece, i = c, i + 1
        if piece is not None:
            word = (word or []) + [piece]
            continue
        if word is not None:                 # anything else ends the word
            out.append("".join(word))
            word = None
        op = _starts(command, i, _OPERATORS)
        if c in " \t":
            i += 1
        elif op:
            out.append((op,))
            i += len(op)
        else:
            raise Refused("one line only" if c == "\n" else f"no {c} outside quotes")
    if word is not None:
        out.append("".join(word))
    return out


_COUNT = re.compile(r"-[nc]|[-+]?\d+|-[nc][-+]?\d+")
_LIST = re.compile(r"\d*-?\d*(,\d*-?\d*)*")
_SED = re.compile(r"\d+(,\d+)?p(;\d+(,\d+)?p)*")


def _cut(args: list[str]) -> bool:
    """`cut` with -c, -f, -b lists and a -d delimiter only."""
    expect = ""                                               # the option whose value comes next
    for a in args:
        if expect:
            ok = len(a) == 1 if expect == "-d" else bool(a) and bool(_LIST.fullmatch(a))
            expect = ""
        elif a in ("-c", "-f", "-b", "-d"):
            ok, expect = True, a
        elif a[:2] in ("-c", "-f", "-b"):
            ok = bool(_LIST.fullmatch(a[2:]))
        else:
            ok = a[:2] == "-d" and len(a) == 3
        if not ok:
            return False
    return not expect


_FILTERS = {
    "head": lambda args: all(_COUNT.fullmatch(a) for a in args),
    "tail": lambda args: all(_COUNT.fullmatch(a) for a in args),
    "wc": lambda args: all(re.fullmatch(r"-[lwcm]+", a) for a in args),
    "cut": _cut,
    "sed": lambda args: len(args) == 2 and args[0] == "-n" and bool(_SED.fullmatch(args[1])),
}


def _filter(words: list[str]) -> None:
    """A command after a pipe: one of the few that trim text, with no file named."""
    name, args = words[0], words[1:]
    if name not in _FILTERS:
        raise Refused(f"after a pipe only head, tail, cut, wc or sed -n, not {name}")
    if not _FILTERS[name](args):
        raise Refused(f"{name} may only trim what is piped to it (no file, no other options)")


def _lookup(words: list[str]) -> None:
    """A command before any pipe: an `st` lookup, or an echo of plain words."""
    if words[0] == "echo":                     # a separator between two lookups: its words are literal
        return
    if words[:3] != ["uv", "run", "st"] or len(words) < 4:
        raise Refused("each command must begin `uv run st <command>`")
    if words[3] not in LOOKUPS:
        raise Refused(f"`st {words[3]}` is not a lookup command")


def _check(command: str) -> None:
    words = _words(command)
    if not words:
        raise Refused("empty command")
    stage: list[str] = []
    piped = False                              # this stage reads the one before it
    for w in [*words, (";",)]:
        if isinstance(w, str):
            stage.append(w)
            continue
        if not stage:
            raise Refused("a command is missing")
        (_filter if piped else _lookup)(stage)
        stage, piped = [], w[0] == "|"


def check(command: str) -> str | None:
    """None if the agent may run this shell command, else why not (for the agent to read)."""
    try:
        _check(command)
    except Refused as e:
        return f"{REFUSED}({e}.)"
    return None
