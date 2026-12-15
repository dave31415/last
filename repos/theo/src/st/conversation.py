"""Save a study-mode conversation as Markdown, from Claude Code's session transcript.

Runs silently as a Stop hook after every reply (see study/.claude/settings.json), so
Claude never has to write the file itself. Each session keeps one file, rewritten
whole each time: conversations/YYYY-MM-DD-<slug>.md.
"""

from __future__ import annotations

from collections.abc import Sequence
import json
import re
from datetime import datetime
from pathlib import Path

from st.index import query as Q
from st.index.database import IndexDb
from st.model import slugify
from st.paths import ROOT

CONV_DIR = ROOT / "conversations"
SESSIONS = CONV_DIR / ".sessions.json"
# session ID -> the reader's settings for each question, in order ([[name, value], ...] or null).
# Theo passes a chat's settings to its Claude Code process as THEO_SETTINGS; terminal study mode
# has none. Kept apart from the Markdown, which is rebuilt from the transcript after every reply.
SETTINGS = CONV_DIR / ".settings.json"
# The Stop hook's failures (st save-conversation never fails loudly: it would break the chat).
# Theo reads the latest line when an answer's conversation turns out not to have been saved.
HOOK_ERRORS = ROOT / "improvements" / "hook-errors.log"
NODE_IN_READ = re.compile(r"\bst\s+read\s+([a-z]\w*(?:\.[\w-]+)*)")
ST_FIND = re.compile(r"\bst\s+find\b")
NODES_IN_SOURCES = re.compile(r"\bst\s+sources\s+((?:[a-z]\w*(?:\.[\w-]+)*\s*)+)")


def _user_text(content) -> str | None:
    if isinstance(content, str):
        text = content
    else:
        parts = [b.get("text", "") for b in content if b.get("type") == "text"]
        if not parts:            # tool results etc.
            return None
        text = "\n".join(parts)
    text = re.sub(r"<system-reminder>.*?</system-reminder>", "", text, flags=re.S).strip()
    if not text or text.startswith("<"):     # slash-command plumbing, hook output
        return None
    return text


USAGE_BLOCK = re.compile(r"\s*<theo-usage>.*?</theo-usage>\s*", re.S)
FIND_HIT = re.compile(r"^- `([a-z]\w*(?:\.[\w-]+)+)` — ", re.M)


def _result_text(block) -> str:
    c = block.get("content")
    if isinstance(c, str):
        return c
    return "\n".join(x.get("text", "") for x in (c or []) if isinstance(x, dict))


def passages_read(commands: list[str], outputs: Sequence[tuple[str, str]]) -> list[str]:
    """The passages an answer read, as node IDs in order: the node of each `st read`, and those
    paragraphs printed by `st find` that the answer went on to cite (the IDs given to
    `st sources`, as themselves or through a section around them or a paragraph inside them). A
    find across a whole work is a search; listing every hit would bury the passages actually used.
    commands: the Bash commands run; outputs: (command, its output) for those with one. The live
    answer (theo.chat.session) and the saved conversation use this same rule."""
    read: list[str] = []
    cited: set[str] = set()
    for cmd in commands:
        for m in NODES_IN_SOURCES.finditer(cmd):
            cited.update(m.group(1).split())
        for nid in NODE_IN_READ.findall(cmd):
            if nid not in read:
                read.append(nid)

    def related(a: str, b: str) -> bool:
        return a == b or a.startswith(b + ".") or b.startswith(a + ".")
    for cmd, out in outputs:
        if not ST_FIND.search(cmd):
            continue
        for nid in FIND_HIT.findall(out or ""):
            if nid not in read and any(related(nid, c) for c in cited):
                read.append(nid)
    return read


def _entries(transcript: Path):
    """The transcript's lines as dicts, skipping any that aren't JSON."""
    for line in transcript.open(encoding="utf-8"):
        try:
            yield json.loads(line)
        except json.JSONDecodeError:
            continue


def _tool_results(content: list, pending: dict[str, tuple[int, str]], turns: list[dict]) -> None:
    """Give each Bash output in a user message to the turn whose command it answers."""
    for b in content:
        if b.get("type") == "tool_result" and b.get("tool_use_id") in pending:
            i, cmd = pending.pop(b["tool_use_id"])
            turns[i]["outputs"].append((cmd, _result_text(b)))


def _assistant(content: list, pending: dict[str, tuple[int, str]], turns: list[dict]) -> None:
    """Add an assistant message's text and tool calls to the latest turn."""
    turn = turns[-1]
    for b in content:
        if b.get("type") == "text" and b.get("text", "").strip():
            text = USAGE_BLOCK.sub("\n", b["text"]).strip()   # Theo's hidden usage report
            if text:
                turn["answer"].append(text)
        elif b.get("type") == "tool_use":
            turn["answer"] = []      # text before a lookup is a progress note
            turn["tools"].append((b.get("name", ""), b.get("input") or {}))
            if b.get("name") == "Bash":
                cmd = (b.get("input") or {}).get("command", "")
                turn["commands"].append(cmd)
                pending[b.get("id")] = (len(turns) - 1, cmd)


def parse(transcript: Path) -> tuple[str | None, list[dict]]:
    """Returns (title, turns); each turn is {q, time, answer: [text], read: [node ids], tools:
    [(name, input)]}: read by passages_read, tools every tool call the answer made, in order."""
    title = None
    turns: list[dict] = []
    pending: dict[str, tuple[int, str]] = {}    # tool_use id of a Bash call -> (turn index, command)
    for d in _entries(transcript):
        t = d.get("type")
        if t == "ai-title":
            title = d.get("aiTitle") or title
        content = (d.get("message") or {}).get("content")
        if d.get("isSidechain") or d.get("isMeta") or t not in ("user", "assistant") or content is None:
            continue
        if t == "user":
            if isinstance(content, list):
                _tool_results(content, pending, turns)
            q = _user_text(content)
            if q:
                turns.append({"q": q, "time": d.get("timestamp"), "answer": [], "tools": [], "commands": [],
                              "outputs": []})
        elif turns and isinstance(content, list):
            _assistant(content, pending, turns)
    for t in turns:
        t["read"] = passages_read(t["commands"], t.pop("outputs"))
    return title, turns


def _local_date(ts: str | None) -> str:
    if not ts:
        return datetime.now().strftime("%Y-%m-%d")
    return datetime.fromisoformat(ts.replace("Z", "+00:00")).astimezone().strftime("%Y-%m-%d")


def _source(index_db: IndexDb | None, node_id: str, hidden: frozenset[str]) -> str:
    """Readable source line linking to the Markdown master copy; falls back to the bare ID (no
    index, or a work this reader doesn't see)."""
    try:
        if index_db is None:
            return f"`{node_id}`"
        db = index_db.connect(hidden)
        row = Q.get(db, node_id)
        line = Q.source_line(db, node_id)
        return f"[{line}](../data/books/{row['file']})" if row and row["file"] else line
    except BaseException:
        return f"`{node_id}`"


SMALL = {"a", "an", "and", "the", "of", "to", "in", "on", "for", "or", "with", "by", "about", "what", "how"}


def short_title(question: str, limit: int = 50) -> str:
    """A title from the first question, for a conversation Claude Code gave none: without a
    leading instruction ('Briefly:', 'In one short paragraph:'), cut at a word, with '…'."""
    q = " ".join(question.split())
    if m := re.match(r"([A-Za-z][A-Za-z ,']{0,40}):\s+(\S.*)", q):    # 'Briefly: …' (not 'Rom 8:28')
        if len(m.group(1).split()) <= 5:
            q = m.group(2)
    q = q[:1].upper() + q[1:]
    if len(q) <= limit:
        return q
    if m := re.match(r"(.{12,%d}?[?!])\s" % limit, q):          # the first question, if it fits
        return m.group(1)
    words = q[:limit + 1].split()[:-1] or [q[:limit]]      # drop the word the limit cut
    while len(words) > 1 and words[-1].lower().strip(",;:") in SMALL:
        words.pop()
    return " ".join(words).rstrip(",;:.-—") + "…"


def render(title: str | None, turns: list[dict], settings: list | None = None,
           index_db: IndexDb | None = None, hidden: frozenset[str] = frozenset()) -> str:
    """settings: per turn, the reader's settings it was answered with ([[name, value], ...]) or
    None; shown after Passages read. index_db: the index the passages read are looked up in
    (without it they are listed by ID only, as are those of `hidden` works)."""
    date = _local_date(turns[0]["time"])
    out = [f"# {title or short_title(turns[0]['q'])}", "", f"*{date}*", ""]
    for i, t in enumerate(turns):
        q = t["q"].strip()
        if "\n" in q or len(q) > 120:
            out += ["---", "", "## Question", "", "> " + q.replace("\n", "\n> "), ""]
        else:
            out += ["---", "", f"## {q}", ""]
        if t["answer"]:
            out += ["\n\n".join(t["answer"]), ""]
        if t["read"]:
            out += ["<details><summary>Passages read</summary>", ""]
            out += [f"- {_source(index_db, n, hidden)}" for n in t["read"]] + ["", "</details>", ""]
        used = settings[i] if settings and i < len(settings) else None
        if used:
            out += ["<details><summary>Settings used</summary>", ""]
            out += [f"- {name}: {value}" for name, value in used] + ["", "</details>", ""]
    return "\n".join(out)


def saved_sessions() -> dict[str, str]:
    """Claude Code session ID -> saved conversation file name."""
    try:
        return json.loads(SESSIONS.read_text())
    except (OSError, ValueError):
        return {}


def settings_used(session_id: str) -> list:
    """The settings each turn of a saved conversation was answered with (None for a turn without)."""
    try:
        return json.loads(SETTINGS.read_text()).get(session_id) or []
    except (OSError, ValueError):
        return []


def hook_error(since: float) -> str | None:
    """The Stop hook's latest failure, if it was logged at or after `since` (time.time())."""
    try:
        if HOOK_ERRORS.stat().st_mtime < since - 1:
            return None
        lines = HOOK_ERRORS.read_text(encoding="utf-8", errors="replace").strip().splitlines()
    except OSError:
        return None
    return lines[-1] if lines else None


def _settings(session_id: str, n: int, current: str) -> list:
    """Each turn's settings, recording the current ones (`current`: JSON, or "" for none) for turns
    new since the last save. Earlier turns keep theirs: a conversation continued later may use
    other settings."""
    try:
        everything = json.loads(SETTINGS.read_text())
    except (OSError, json.JSONDecodeError):
        everything = {}
    try:
        now = json.loads(current or "null")
    except json.JSONDecodeError:
        now = None
    kept = everything.get(session_id, [])
    if len(kept) < n:
        kept += [now] * (n - len(kept))
        everything[session_id] = kept
        SETTINGS.write_text(json.dumps(everything, indent=1))
    return kept


def save(session_id: str, transcript: Path, index_db: IndexDb | None = None,
         hidden: frozenset[str] = frozenset(), reader_settings: str = "") -> Path | None:
    """Save the session as Markdown. index_db: the index (see render). hidden: the works this reader doesn't see. reader_settings:
    the settings the latest answers were given with, as JSON (st.settings: THEO_SETTINGS)."""
    title, turns = parse(transcript)
    if not turns or not any(t["answer"] for t in turns):
        return None
    CONV_DIR.mkdir(exist_ok=True)
    try:
        sessions = json.loads(SESSIONS.read_text())
    except (OSError, json.JSONDecodeError):
        sessions = {}
    name = sessions.get(session_id)
    if not name:
        date = _local_date(turns[0]["time"])
        slug = slugify(" ".join(turns[0]["q"].split()[:7]))
        name = f"{date}-{slug}.md"
        n = 2
        while (CONV_DIR / name).exists():
            name = f"{date}-{slug}-{n}.md"
            n += 1
        sessions[session_id] = name
        SESSIONS.write_text(json.dumps(sessions, indent=1))
    path = CONV_DIR / name
    path.write_text(render(title, turns, _settings(session_id, len(turns), reader_settings), index_db,
                           hidden),
                    encoding="utf-8")
    return path
