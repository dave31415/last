"""Shared text rendering for a node, used by `st read` and by the Theo web API."""

from __future__ import annotations

import re
import sqlite3
from st.index import query as Q
from st.model import strip_markers


def size(words: int) -> str:
    return f"{words:,}w"


def node_markdown(db: sqlite3.Connection, node: str, max_words: int = 3000, pages: bool = False,
                  header: bool = True, at: str | None = None) -> str:
    """A node as Markdown: the whole subtree if it fits in max_words; otherwise its own text
    plus the outline of its children. header adds the path line and the Cite-as line. `at`: text
    that must be shown (the start of a search's match, in Theo): when it lies beyond the first
    max_words of a long text, the text shown starts a little before it."""
    n = Q.get(db, node)
    clean = (lambda t: t) if pages else (lambda t: strip_markers(t).replace("\n\n\n\n", "\n\n"))
    out: list[str] = []
    if header:
        out.append(f"# {Q.path_str(db, node)}")
        out.append(f"Cite as: {Q.cite(db, node)}  ·  file: data/books/{n['file']}\n")
    if n["total_words"] <= max_words:
        for r in Q.subtree(db, node):
            if r["id"] != node:
                depth = r["depth"] - n["depth"] + 1
                out.append(f"\n{'#' * min(depth + 1, 6)} {r['heading']}  (`{r['id']}`)\n")
            if r["text"]:
                out.append(clean(r["text"]).strip())
        return "\n".join(out)
    out += _own_text(n["text"] or "", clean, max_words, at)
    kids = Q.children(db, node)
    if kids:
        out.append(f"\n[{n['total_words']:,} words in all — too long to show whole. Read a child:]")
        for c in kids:
            out.append(f"- `{c['id']}` {c['heading']} ({size(c['total_words'])})")
    return "\n".join(out)


def _own_text(own: str, clean, max_words: int, at: str | None) -> list[str]:
    """Lines for a node's own text, cut to max_words."""
    words = own.split()
    if at and len(words) > max_words:          # paragraphs kept, from a little before `at`
        return _own_text_at(own, at, max_words)
    if len(words) > max_words:
        return [clean(" ".join(words[:max_words])) + " …",
                f"\n[own text continues: {len(words):,} words in all; use --max-words to read more]"]
    return [clean(own).strip()] if own else []


def _own_text_at(own: str, at: str, max_words: int) -> list[str]:
    """Lines for max_words of a long text, with paragraphs, so that `at` is shown."""
    out = []
    plain = strip_markers(own).replace("\n\n\n\n", "\n\n")
    spans = [m.span() for m in re.finditer(r"\S+", plain)]
    start = _start_before(plain, at, max_words)
    end = min(len(spans), start + max_words)
    if start:
        out.append(f"[starts partway through, {start:,} words in, before the passage found]\n")
    brk = plain.rfind("\n\n", 0, spans[start][0]) if start else -1
    begin = brk + 2 if brk >= 0 else spans[start][0]          # at the start of its paragraph
    out.append(("… " if start and brk < 0 else "") + plain[begin:spans[end - 1][1]].strip() + " …")
    out.append(f"\n[own text continues: {len(own.split()):,} words in all; use --max-words to read more]")
    return out


def _start_before(plain: str, at: str, max_words: int) -> int:
    """The word to start showing a long text from, so that `at` is shown: 0 when it falls in the
    first max_words, else a little before it."""
    i = plain.find(at[:80].strip())
    if i < 0:
        return 0
    w, before = len(plain[:i].split()), min(150, max_words // 4)
    return 0 if w + before < max_words else max(0, w - before)
