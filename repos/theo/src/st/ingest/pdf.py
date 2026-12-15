"""PDF helpers: per-page text via Poppler's pdftotext, outlines and links via pypdf."""

from __future__ import annotations

from typing import Any
import re
import subprocess
import unicodedata
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

from pypdf import PdfReader


@lru_cache(maxsize=None)
def page_texts(path: str | Path) -> list[str]:
    """Text of every page (index 0 = PDF page 1), in reading order."""
    out = subprocess.run(
        ["pdftotext", "-enc", "UTF-8", str(path), "-"],
        check=True, capture_output=True, text=True,
    ).stdout
    pages = out.split("\f")
    if pages and not pages[-1].strip():
        pages.pop()
    return pages


@dataclass
class OutlineItem:
    depth: int
    page: int          # 1-based PDF page
    title: str


def outline(path: str | Path) -> list[OutlineItem]:
    r = PdfReader(str(path))
    items: list[OutlineItem] = []

    def walk(entries, depth):
        for e in entries:
            if isinstance(e, list):
                walk(e, depth + 1)
            else:
                try:
                    p = r.get_destination_page_number(e) + 1   # type: ignore[operator]  # None is caught below
                except Exception:
                    continue
                items.append(OutlineItem(depth, p, " ".join(str(e.title).split())))

    walk(r.outline, 0)
    return items


def link_targets(path: str | Path, page: int) -> list[int]:
    """1-based target pages of internal links on a page, in annotation order."""
    r = PdfReader(str(path))
    targets = []
    for a in r.pages[page - 1].get("/Annots") or []:
        a = a.get_object()
        d = a.get("/Dest") or (a.get("/A") or {}).get("/D")
        if d is None:
            continue
        if isinstance(d, list):
            targets.append(r.get_page_number(d[0].get_object()) + 1)   # type: ignore[operator]  # None: a broken PDF, an error
        else:
            nd = r.named_destinations.get(str(d))
            if nd is not None:
                targets.append(r.get_destination_page_number(nd) + 1)   # type: ignore[operator]
    return targets


# ---------------------------------------------------------------- text cleanup

_HYPHEN_BREAK = re.compile(r"(\w)-\n(\w)")


def normalize(text: str) -> str:
    text = unicodedata.normalize("NFC", text)
    text = text.replace("­", "")           # soft hyphen
    text = text.replace("ﬁ", "fi").replace("ﬂ", "fl")
    return text


def join_lines(text: str) -> str:
    """Turn hard-wrapped PDF lines into paragraphs.

    A new paragraph starts after a blank line, or when the previous line is
    clearly short (ends well before the right margin) and ends a sentence.
    """
    text = _HYPHEN_BREAK.sub(lambda m: m.group(1) + m.group(2) if m.group(2).islower() else m.group(0), text)
    lines = [l.rstrip() for l in text.split("\n")]
    width = sorted((len(l) for l in lines if l.strip()), reverse=True)
    full = width[len(width) // 10] if width else 80   # ~90th percentile line length
    paras: list[list[str]] = [[]]
    for l in lines:
        if not l.strip():
            if paras[-1]:
                paras.append([])
            continue
        if paras[-1]:
            prev = paras[-1][-1]
            if len(prev) < full * 0.85 and prev.rstrip()[-1:] in '.:;?!”"’)':
                paras.append([])
        paras[-1].append(l.strip())
    return "\n\n".join(" ".join(p) for p in paras if p)


def norm_key(s: str) -> str:
    """Loose key for comparing headings: letters and digits only, lowercase."""
    s = unicodedata.normalize("NFKD", s)
    return re.sub(r"[^a-z0-9]", "", s.lower())


# ------------------------------------------------------- splitting by headings

@dataclass
class Head:
    page: int                 # 1-based PDF page where the heading is expected
    title: str                # heading text to look for
    payload: Any = None       # caller's data (e.g. the Node)
    find: bool = True         # False: starts at top of page, nothing to strip


@dataclass
class Footnote:
    page: int
    n: str
    text: str


_FN_START = re.compile(r"^(\d{1,3})\.\s+\S")


def split_footnotes(text: str) -> tuple[str, list[tuple[str, str]]]:
    """Grudem/Strong style: a bare marker line 'N' followed by 'N. note text…'
    at the bottom of the page. Returns (body, [(n, note)])."""
    lines = text.split("\n")
    for i, l in enumerate(lines):
        s = l.strip()
        if s.isdigit():
            rest = [x for x in lines[i + 1:] if x.strip()]
            if rest and rest[0].strip().startswith(f"{s}. "):
                notes: list[tuple[str, str]] = []
                for x in rest:
                    m = _FN_START.match(x.strip())
                    if m and (not notes or int(m.group(1)) > int(notes[-1][0])):
                        notes.append((m.group(1), x.strip()[len(m.group(1)) + 1:].strip()))
                    elif notes:
                        notes[-1] = (notes[-1][0], notes[-1][1] + " " + x.strip())
                notes = [(n, re.sub(r"\s+\d{1,3}$", "", t)) for n, t in notes]
                return "\n".join(lines[:i]), notes
    return text, []


def _match_len(lines: list[str], i: int, key: str) -> int:
    """How many lines starting at i spell out the heading `key` (0 = no match)."""
    acc = ""
    for j in range(i, min(i + 4, len(lines))):
        k = norm_key(lines[j])
        if not k:
            if acc:
                continue
            return 0
        acc += k
        if acc == key or (len(acc) >= 8 and acc.startswith(key) and len(acc) - len(key) <= 3):
            return j - i + 1
        if not key.startswith(acc):
            return 0
    return 0


def _keys(title: str) -> list[str]:
    """Ways a heading may appear in the text: as given, without a trailing
    footnote number, without its 'Part 2' / 'Chapter 6' / 'A.' prefix."""
    t = re.sub(r"\s+\d{1,3}$", "", title.strip())
    bare = re.sub(r"^(Part|Chapter|Book|Section)\s+[\dIVXLC]+\.?\s*|^[A-Z\d]{1,2}\.\s+", "", t, flags=re.I)
    keys = []
    for k in (title, t, bare):
        nk = norm_key(k)
        # short keys match too easily, but a full heading with its prefix ("G. Hell") is distinctive
        if (len(nk) >= 6 or (k is title and len(nk) >= 4 and bare != t)) and nk not in keys:
            keys.append(nk)
    return keys


def assemble(pages: list[str], heads: list[Head], end_page: int,  # noqa: C901
             label=lambda p: str(p)) -> tuple[list[str], list[str]]:
    """Cut the page range into one text per heading.

    Each heading is searched for on its expected page (or the next one),
    after the previous heading. Returns (texts, not_found_titles).
    Page markers `<!-- p.X -->` are inserted at each page change.
    """
    first = heads[0].page
    lines: list[tuple[int, str]] = []
    for p in range(first, end_page):
        for l in pages[p - 1].split("\n"):
            lines.append((p, l))
    page_start_idx: dict[int, int] = {}
    for idx, (p, _) in enumerate(lines):
        page_start_idx.setdefault(p, idx)

    plain = [l for _, l in lines]
    starts: list[tuple[int, int]] = []    # (first text line, heading line count)
    missing: list[str] = []
    pos = 0
    for h in heads:
        lo = max(pos, page_start_idx.get(h.page, pos))
        hi = page_start_idx.get(h.page + 2, len(lines))
        found = None
        if h.find:
            for key in _keys(h.title):
                for i in range(lo, hi):
                    n = _match_len(plain, i, key)
                    if n:
                        found = (i, n)
                        break
                if found:
                    break
        if found is None:
            if h.find:
                missing.append(h.title)
            found = (lo, 0)
        starts.append(found)
        pos = found[0] + found[1]

    texts = []
    for k, (i, n) in enumerate(starts):
        j = starts[k + 1][0] if k + 1 < len(starts) else len(lines)
        out: list[str] = []
        cur = None
        for p, l in lines[i + n: j]:
            if p != cur:
                cur = p
                out.append(f"\n<!-- p.{label(p)} -->\n")
            out.append(l)
        texts.append("\n".join(out))
    return texts, missing


_MARK = re.compile(r"\s*(<!-- p\.\S+ -->)\s*")


def finish(text: str) -> str:
    """Join lines into paragraphs and put page markers on their own lines."""
    t = join_lines(text)
    t = _MARK.sub(r"\n\n\1\n\n", t).strip()
    # drop a trailing or duplicated marker with no text after it
    t = re.sub(r"(<!-- p\.\S+ -->\s*)+$", "", t).strip()
    t = re.sub(r"(<!-- p\.\S+ -->)\s+(?=<!-- p\.)", "", t)
    return t


def attach_footnotes(text: str, notes: list[tuple[str, str]]) -> str:
    """Turn in-text markers ('word.”14') into [^14] and append the notes."""
    used = []
    for n, note in notes:
        pat = re.compile(rf"(?<=[A-Za-z.,;:!?”\"’)\]]){n}(?!\d)")
        text, c = pat.subn(f"[^{n}]", text, count=1)
        used.append((n, note))
    if used:
        text = text.rstrip() + "\n\n" + "\n".join(f"[^{n}]: {t}" for n, t in used)
    return text
