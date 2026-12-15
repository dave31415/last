"""The book queue: books that answers recommend adding to the library, gathered from the saved
conversations' "Beyond your library" sections and ranked by how often they come up.

    uv run theo book-queue            # here, or on the server (a nightly cron job; deploy/README.md)

A small model lists the works each section recommends (each section once: the results are kept by
the section's hash), and the queue in improvements/book-queue.md shows each work's count, its
likely copyright status, the topics it was suggested for and whether the library already has it.
Decisions about a work (added, put in the backlog, not available, not wanted) go in
data/book-decisions.yaml by hand, in dev mode, so the queue stops asking about it.

No questions or names go in the queue, only titles, topics, counts and dates, so the server's copy
(friends' conversations included) can be copied down by deploy/feedback.sh.
"""

from __future__ import annotations

import asyncio
import hashlib
import json
import logging
import re
import tempfile
import unicodedata
from dataclasses import dataclass, field
from datetime import date
from pathlib import Path

import yaml
from claude_agent_sdk import AssistantMessage, ClaudeAgentOptions, ResultMessage, TextBlock, query

from st import catalog, ccel_titles, conversation
from theo.paths import IMPROVEMENTS, REPO_DATA
from theo.llm import costs
from theo.store import AppDb

log = logging.getLogger("theo.bookqueue")

MODEL = "claude-haiku-5-5"
QUEUE = IMPROVEMENTS / "book-queue.md"
DECISIONS = REPO_DATA / "book-decisions.yaml"   # in git and in the image
CACHE = IMPROVEMENTS / ".book-queue-cache.json"


def public_domain_before() -> int:
    """US: published 95+ years ago is public domain (before 1931, in 2026)."""
    return date.today().year - 95


PROMPT = """You read the "Beyond your library" section of an answer from a theology study assistant
and list the written works it recommends reading or adding to the library.

Include a work only if the section recommends it, names it as worth reading, or says the library
lacks it. Leave out:
- works the section says are already in the library ("in your library", "the library has");
- books of the Bible, and confession or catechism sections cited as references;
- ancient sources cited only as evidence (Tacitus, an inscription), unless recommended as reading.

Reply with JSON only, no prose:
{"books": [{"author": "...", "title": "...", "year": 1955, "topic": "..."}]}
- author: the author's or editor's name as usually given ("John Murray"; "Christopher Morgan and
  Robert Peterson, eds.");
- title: the work's usual English title, without subtitle;
- year: the year of first publication if the section gives it or you know it confidently, else null;
- topic: two to four words for what it was recommended on ("adoption", "the extent of the atonement").
If it recommends nothing, reply {"books": []}."""


# ---- the sections

_HEAD = re.compile(r"^(?:\*\*|## |- \*\*)Beyond your library")
_END = ("<details", "## ", "---", "**Sources")


def sections(folder: Path) -> list[tuple[str, str]]:
    """(date, text) of every "Beyond your library" section in the saved conversations."""
    out = []
    for f in sorted(folder.glob("*.md")):
        lines = f.read_text(encoding="utf-8", errors="replace").split("\n")
        day = f.name[:10] if re.match(r"\d{4}-\d{2}-\d{2}", f.name) else ""
        i = 0
        while i < len(lines):
            if _HEAD.match(lines[i]):
                body = [lines[i]]
                i += 1
                while i < len(lines) and not lines[i].startswith(_END):
                    body.append(lines[i])
                    i += 1
                text = "\n".join(body).strip()
                if len(text) > 40:
                    out.append((day, text))
                continue
            i += 1
    return out


# ---- the model

def _parse(reply: str) -> list[dict]:
    m = re.search(r"\{.*\}", reply, re.S)
    if not m:
        return []
    try:
        books = json.loads(m.group(0)).get("books") or []
    except ValueError:
        return []
    return [b for b in books if isinstance(b, dict) and b.get("title")]


async def _ask(app: AppDb, text: str) -> list[dict]:

    opts = ClaudeAgentOptions(
        model=MODEL, system_prompt=PROMPT, tools=[], setting_sources=[], max_turns=1,
        cwd=tempfile.gettempdir(),             # outside the repo, so no project files are picked up
        env={"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_PROMPT_CACHING": "1",
             "CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS": "1"})
    parts: list[str] = []
    async for msg in query(prompt=text[:6000], options=opts):
        if isinstance(msg, AssistantMessage):
            parts += [b.text for b in msg.content if isinstance(b, TextBlock)]
        elif isinstance(msg, ResultMessage) and msg.usage:
            try:
                costs.record(app, {"kind": "book queue"}, MODEL, msg.usage)
            except Exception as e:             # no app database here: the cost goes unrecorded
                log.info("cost not recorded: %r", e)
    return _parse("".join(parts))


def extract(app: AppDb, found: list[tuple[str, str]], ask=None) -> tuple[list[tuple[str, list[dict]]], int]:
    """Each section's works, asking the model only about sections not seen before. Returns
    [(date, works)] and how many sections were new."""
    ask = ask or (lambda text: asyncio.run(_ask(app, text)))
    cache = json.loads(CACHE.read_text()) if CACHE.exists() else {}
    out, new = [], 0
    for day, text in found:
        key = hashlib.sha256(text.encode()).hexdigest()[:16]
        if key not in cache:
            cache[key] = ask(text)
            new += 1
            CACHE.parent.mkdir(parents=True, exist_ok=True)
            CACHE.write_text(json.dumps(cache))        # after each, so an interrupted run isn't lost
        out.append((day, cache[key]))
    return out, new


# ---- merging, matching and the queue

_STOP = {"the", "a", "an", "of", "on", "and", "in", "to", "for", "his", "its"}


def _words(s: str) -> list[str]:
    s = unicodedata.normalize("NFKD", s).encode("ascii", "ignore").decode().lower()
    return [w for w in re.findall(r"[a-z0-9]+", s) if w not in _STOP]


def surname(author: str) -> str:
    """'John Murray' → 'murray'; 'Christopher Morgan and Robert Peterson, eds.' → 'morgan'."""
    first = re.split(r"\s+and\s+|,|&", author or "")[0]
    w = _words(first)
    return w[-1] if w else ""


def same_work(a: tuple[str, str], b: tuple[str, str]) -> bool:
    """(author, title) pairs naming the same work: the same surname, and one title's significant
    words begin the other's (subtitles and editions vary)."""
    return surname(a[0]) == surname(b[0]) and _same(_words(a[1]), _words(b[1]))


def _same(a: list[str], b: list[str]) -> bool:
    n = min(len(a), len(b))
    return n > 0 and a[:n] == b[:n]


@dataclass
class Work:
    author: str
    title: str
    year: int | None
    count: int = 0
    dates: list[str] = field(default_factory=list)
    topics: dict[str, int] = field(default_factory=dict)
    in_library: str | None = None       # the catalog work ID, if the library has it
    ccel: str | None = None             # its path on CCEL (sources/ccel_titles.yaml), if there
    decision: dict | None = None

    @property
    def status(self) -> str:
        if self.year is None:
            return "unknown"
        return "public domain (probably)" if self.year < public_domain_before() else "in copyright"


def library_match(author: str, title: str) -> str | None:
    t, s = _words(title), surname(author)
    for wid, e in catalog.entries().items():
        if e.kind != "work" or not e.title:
            continue
        if _same(t, _words(e.title)) and (not s or s in _words(e.author or "") or s in _words(e.display)):
            return wid
    return None


def ccel_match(author: str, title: str, titles: list[dict] | None = None) -> str | None:
    """The work's CCEL path, if CCEL has it in English (sources/ccel_titles.yaml)."""
    t, s = _words(title), surname(author)
    for e in ccel_titles.load() if titles is None else titles:
        if e.get("language") or not s:
            continue
        if s in _words(e.get("author") or "") and _same(t, _words(e["title"])):
            return e["ccel"]
    return None


def merge(found: list[tuple[str, list[dict]]], decisions: dict) -> list[Work]:
    works: list[Work] = []
    for day, books in found:
        seen: set[int] = set()                          # a work counts once per section
        for b in books:
            name = (b.get("author") or "", b["title"])
            w = next((w for w in works if same_work((w.author, w.title), name)), None)
            if w is None:
                w = Work(*name, b.get("year") if isinstance(b.get("year"), int) else None)
                works.append(w)
            if id(w) in seen:
                continue
            seen.add(id(w))
            w.count += 1
            if day:
                w.dates.append(day)
            if b.get("topic"):
                w.topics[b["topic"]] = w.topics.get(b["topic"], 0) + 1
            if w.year is None and isinstance(b.get("year"), int):
                w.year = b["year"]
    for w in works:
        w.in_library = library_match(w.author, w.title)
        w.ccel = None if w.in_library else ccel_match(w.author, w.title)
        w.decision = next((v for d, v in decisions.items()
                           if same_work(_split_decision(d), (w.author, w.title))), None)
    # most often suggested first; among equals, most recently suggested first
    works.sort(key=lambda w: w.title)
    works.sort(key=lambda w: max(w.dates, default=""), reverse=True)
    works.sort(key=lambda w: w.count, reverse=True)
    return works


def _split_decision(name: str) -> tuple[str, str]:
    """A decisions file key, 'Author: Title', → (author, title)."""
    author, _, title = name.partition(":")
    return author.strip(), title.strip()


def render(works: list[Work], sections_seen: int) -> str:
    def topics(w: Work) -> str:
        return ", ".join(t for t, _ in sorted(w.topics.items(), key=lambda x: -x[1])[:3])

    def line(w: Work) -> str:
        year = f" ({w.year})" if w.year else ""
        last = max(w.dates) if w.dates else "?"
        status = w.status + (f"; **on CCEL** (`{w.ccel}`)" if w.ccel else "")
        return f"| {w.count} | {w.author}, *{w.title}*{year} | {status} | {topics(w)} | {last} |"

    head = "| Times | Work | Copyright | Suggested for | Last |\n|---|---|---|---|---|"
    todo = [w for w in works if not w.in_library and not w.decision]
    decided = [w for w in works if w.decision and not w.in_library]
    have = [w for w in works if w.in_library]
    out = [
        "# Book queue",
        "",
        f"*Made by `theo book-queue` on {date.today().isoformat()} from {sections_seen} \"Beyond your "
        "library\" sections. Don't edit: record decisions in `data/book-decisions.yaml`.*",
        "",
        "Works that answers recommend adding, most often first. \"Copyright\" is a guess from the "
        f"year (US: published before {public_domain_before()}); check each before adding.",
        "",
        f"## To consider ({len(todo)})",
        "",
    ]
    ready = [w for w in todo if w.ccel]
    if ready:
        out += [f"On CCEL, ready to add with the CCEL importer ({len(ready)}): "
                + "; ".join(f"{w.author}, *{w.title}*" for w in ready) + ".", ""]
    repeat = [w for w in todo if w.count > 1]
    once = [w for w in todo if w.count == 1]
    if repeat:
        out += [head] + [line(w) for w in repeat] + [""]
    if once:
        out += [f"<details><summary>Suggested once ({len(once)})</summary>", "", head]
        out += [line(w) for w in sorted(once, key=lambda w: (w.status != "public domain (probably)", w.author))]
        out += ["", "</details>", ""]
    if decided:
        out += [f"## Decided ({len(decided)})", ""]
        for w in decided:
            d = w.decision or {}
            out.append(f"- **{d.get('status', '?')}:** {w.author}, *{w.title}* (suggested {w.count}×)"
                       + (f". {d['note']}" if d.get("note") else ""))
        out.append("")
    if have:
        out += [f"## Already in the library ({len(have)})", "",
                "Named in answers written before the work was added, or as reading in the library. "
                "A work that keeps appearing here may be missing from the study rules' list.", ""]
        out += [f"- {w.author}, *{w.title}* → `{w.in_library}` ({w.count}×)" for w in have]
        out.append("")
    return "\n".join(out)


def run(app: AppDb, folder: Path | None = None, ask=None) -> tuple[Path, int, int, int]:
    """Build the queue. Returns (path, sections, new sections, works to consider)."""
    found = sections(folder or conversation.CONV_DIR)
    per_section, new = extract(app, found, ask)
    decisions = yaml.safe_load(DECISIONS.read_text()) if DECISIONS.exists() else {}
    works = merge(per_section, decisions or {})
    IMPROVEMENTS.mkdir(exist_ok=True)
    QUEUE.write_text(render(works, len(found)))
    todo = sum(1 for w in works if not w.in_library and not w.decision)
    return QUEUE, len(found), new, todo
