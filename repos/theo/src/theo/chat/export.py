"""Export: an answer, or a whole conversation, as a document of the reader's own: Markdown to
download, or the print page (web/src/components/PrintView.tsx) the browser saves as a PDF.

Like public links (theo.public), it is built from the chat's transcript on the server, never from
text a browser sends, with public links' choice of version (Go deeper's when it is shown; the
Regular answer when the Terse summary is) and Go deeper folded into the question it went deeper
on. The document carries no name or account: its settings line gives only the fixed choices the
answers were shaped by (what they centre on, the Bible). Links into the app become plain text, a
passage keeping its short citation. In the Markdown a map or family tree becomes a line saying
what it shows; the print page keeps the blocks, and draws them as the answer did.

A single answer: its question as the title, the answer, its Sources and the other passages read. A
whole conversation: each question a `##` heading, its sources and passages read listed once at
the end, numbered, without repeats.
"""

from __future__ import annotations

import re
import sqlite3
from collections.abc import Callable
from datetime import date

from st.conversation import short_title
from st.errors import NotFound
from st.index import query as Q
from theo import public

# The answer's sections, as the web app splits them (web/src/sections.ts).
SOURCES = re.compile(r"^\s*(?:\*\*Sources:?\*\*:?|#{2,4} Sources)\s*$", re.I)
BEYOND = re.compile(r"^\s*(?:\*\*Beyond your library[.:]?\*\*[.:]?|#{2,4} Beyond your library)", re.I)
BULLET = re.compile(r"^\s*(?:[-*]|\d+\.)\s+(.+)$")
LINK = re.compile(r"\[((?:\\.|[^\]\\])*)\]\(([^)\s]*)\)")
HEADING = re.compile(r"^(#{1,6})(?= )", re.M)
FENCE = re.compile(r"^```.*?^```[ \t]*$", re.S | re.M)
UNSAFE = re.compile(r'[<>:"/\\|?*\x00-\x1f\x7f]')
# The settings line: only the answer settings, which are fixed choices (not About you, nor the
# reader's church).
SHOWN = ("Answers centre on", "Bible")


def _unescape(text: str) -> str:
    return re.sub(r"\\(.)", r"\1", text)


def plain_links(markdown: str, cite: Callable[[str], str] | None = None) -> str:
    """Links into the app as plain text: a passage (`#node:ID`) keeps its short citation in
    brackets unless its text already carries it; Scripture, the Bible reader, maps and the rest
    become their text. Links to other sites are kept."""
    def sub(m: re.Match) -> str:
        text, href = _unescape(m.group(1)), m.group(2)
        if re.match(r"https?://", href):
            return m.group(0)
        node = re.match(r"#(?:user-content-)?node:(.+)$", href)
        if node and cite:
            c = cite(node.group(1))
            if c and c != node.group(1) and c not in text:
                return f"{text} [{c}]"
        return text
    return LINK.sub(sub, markdown)


def take_sources(answer: str) -> tuple[str, list[str]]:
    """The answer without its Sources section, and that section's bullets."""
    keep: list[str] = []
    sources: list[str] = []
    in_sources = in_fence = False
    for line in answer.split("\n"):
        if line.startswith("```"):
            in_fence = not in_fence
        if not in_fence and SOURCES.match(line):
            in_sources = True
            continue
        if in_sources and (BEYOND.match(line) or line.startswith("#")):
            in_sources = False
        if in_sources:
            if m := BULLET.match(line):
                sources.append(m.group(1).strip())
            elif line.strip() and sources:
                sources[-1] += " " + line.strip()      # a bullet's continuation line
            continue
        keep.append(line)
    return re.sub(r"\n{3,}", "\n\n", "\n".join(keep)).strip(), sources


def demote(markdown: str, top: int = 3) -> str:
    """The answer's own headings below the document's: the highest becomes `top` (###)."""
    outside = FENCE.sub("", markdown)
    levels = [len(h) for h in HEADING.findall(outside)]
    if not levels or min(levels) >= top:
        return markdown
    by = top - min(levels)
    parts = re.split(r"(^```.*?^```[ \t]*$)", markdown, flags=re.S | re.M)
    return "".join(p if p.startswith("```") else HEADING.sub(lambda m: "#" * min(6, len(m.group(1)) + by), p)
                   for p in parts)


def filename(title: str, today: date, ext: str = "md") -> str:
    """`Theo - <title> - YYYY-MM-DD.md`: the title cut to 60 characters, without characters a
    file name can't have."""
    t = " ".join(UNSAFE.sub("", title).split())
    if len(t) > 60:
        t = t[:61].rsplit(" ", 1)[0] if " " in t[:61] else t[:60]
    t = t.strip(" .") or "Conversation"
    return f"Theo - {t} - {today.isoformat()}.{ext}"


def _question_heading(question: str, level: str) -> list[str]:
    q = " ".join(question.split())
    if "\n" in question.strip() or len(q) > 120:
        return [f"{level} {short_title(question, 80)}", "", "> " + question.strip().replace("\n", "\n> "), ""]
    return [f"{level} {q}", ""]


def _settings_line(settings: list | None) -> str:
    named = dict((n, v) for n, v in (settings or []) if n in SHOWN)
    return " ".join(f"{n}: {named[n]}." for n in SHOWN if named.get(n))


def document(turns: list[dict], *, title: str, settings: list | None, read: dict[str, str],
             cite: Callable[[str], str] | None, whole: bool, pictures: bool, site: str = "",
             extended: str | None = None, db: sqlite3.Connection | None = None) -> str:
    """The export as Markdown. turns: public.thread()'s (all of them if `whole`, else the one);
    extended: the question whose Go deeper version is shown. settings: those the last answer was
    given with ([[name, value], ...]). read: node ID -> its source line, for the passages read.
    pictures: keep map, family and timeline blocks (the print page draws them), else a line of text
    each (db, the index: a timeline's events listed with their dates)."""
    host = re.sub(r"^https?://", "", site).rstrip("/")
    when = public.long_date(turns[-1]["time"]) if turns[-1].get("time") else ""
    about = ", ".join(x for x in (f"({host})" if host else "", when) if x)
    line = f"*From Theo{' ' + about if about else ''}.{' ' + _settings_line(settings) if _settings_line(settings) else ''}*"
    if whole:
        out = [f"# {title}", "", line, ""]
    else:
        out = _question_heading(turns[0]["question"], "#") + [line, ""]
    sources: list[str] = []
    passages: list[str] = []
    texts: list[str] = []
    for t in turns:
        answer = public.version(t, extended == t["question"])
        texts.append(answer)
        body, cited = take_sources(plain_links(answer, cite))
        if not pictures:
            body = re.sub(r"\n{3,}", "\n\n", public.pictures_as_text(body, db))
        if whole:
            out += _question_heading(t["question"], "##")
        out += [demote(body, 3 if whole else 2).strip(), ""]
        sources += [s for s in cited if s not in sources]
        passages += [read[n] for n in t["read"] if n in read and read[n] not in passages]
    passages = [p for p in passages if p not in sources]      # those cited are listed once, above
    bullet = (lambda i: f"{i + 1}.") if whole else (lambda i: "-")
    if sources:
        out += ["## Sources", ""] + [f"{bullet(i)} {s}" for i, s in enumerate(sources)] + [""]
    if passages:
        out += [f"## {'Other passages' if sources else 'Passages'} read", ""] + [f"{bullet(i)} {s}" for i, s in enumerate(passages)] + [""]
    bible = dict((n, v) for n, v in (settings or [])).get("Bible")
    notes = ["Written by Theo, an AI study tool, from its library: check the sources before relying on it."]
    if bible:
        notes.append(f"Quotations of Scripture are from the {bible} unless marked otherwise.")
    if any(public.has_map(a) for a in texts):
        notes.append("Maps: OpenBible.info (CC BY 4.0).")
    if any(public.has_family(a) for a in texts):
        notes.append("Family trees: Theographic Bible Metadata (CC BY-SA 4.0).")
    out += ["---", "", " ".join(notes), ""]
    return "\n".join(out)


def source_lines(db: sqlite3.Connection | None, ids: list[str]) -> dict[str, str]:
    """node ID -> its source line, for those this reader's index has."""
    out: dict[str, str] = {}
    for nid in ids:
        if db is None or nid in out:
            continue
        try:
            out[nid] = Q.source_line(db, nid)
        except NotFound:
            pass
    return out


def export(turns: list[dict], question: str | None, *, conversation_title: str | None, extended: bool,
           whole: bool, pictures: bool, settings: list, db: sqlite3.Connection | None, site: str,
           today: date) -> tuple[str, str] | None:
    """(file name, Markdown) for the answer to `question` (its latest asking), or the whole
    conversation; None if that question has no answer. turns: public.thread()'s. settings: each
    transcript turn's (conversation.settings_used). db: the index as this reader sees it."""
    if not turns:
        return None
    i = public.find(turns, question) if question else len(turns) - 1
    if i is None:
        return None
    chosen = turns if whole else [turns[i]]
    last = chosen[-1]
    used = settings[last["turn"]] if last["turn"] < len(settings) else None
    title = (conversation_title or short_title(turns[0]["question"])) if whole else \
        short_title(turns[i]["question"], 80)
    read = source_lines(db, [n for t in chosen for n in t["read"]])
    cite = (lambda nid: Q.cite(db, nid)) if db else None
    text = document(chosen, title=title, settings=used, read=read, cite=cite, whole=whole, pictures=pictures,
                    site=site, extended=turns[i]["question"] if extended else None, db=db)
    return filename(title, today), text
