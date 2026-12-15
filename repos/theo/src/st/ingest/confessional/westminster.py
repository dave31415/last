"""The Westminster Standards as adopted by the PCA, from the PCA's own PDFs (pcaac.org).

The PDFs set body text, footnote markers, footnote text and the (bold) proof-text
references at different sizes, so words are classified by their height using
`pdftotext -bbox`:

              body        marker     footnote text   reference
    WCF       11.6        8.1        9.26            9.2
    WSC/WLC   9.15–9.23   5.2–6.5    7.38            7.42

Running headers sit at the top of each page (y < 38) and are skipped. Markers are
matched to footnotes by label, in order, so a footnote that continues from an
earlier PDF (the Larger Catechism comes in two parts) is simply dropped.
"""

from __future__ import annotations

import html
import re
import subprocess
from dataclasses import dataclass
from pathlib import Path

from st.ingest.confessional.common import with_footnotes
from st import catalog
from st.model import Node, Work

HEADER_Y = 38
LABEL = re.compile(r"^([a-z]{1,2}´?)\.$")
MARK = re.compile(r"^[a-z]{1,2}´?$")


@dataclass
class Profile:
    body: float        # minimum body-text height
    marker: tuple[float, float]
    ref: float         # height of bold references in footnotes


WCF = Profile(body=10.5, marker=(7.5, 8.8), ref=9.16)
CAT = Profile(body=8.9, marker=(4.5, 7.0), ref=7.42)


def _words(pdf: Path):
    x = subprocess.run(["pdftotext", "-bbox", str(pdf), "-"], capture_output=True, text=True, check=True).stdout
    for page_no, page in enumerate(x.split("<page ")[1:], 1):
        for xmin, ymin, ymax, w in re.findall(
                r'xMin="([\d.]+)" yMin="([\d.]+)" xMax="[\d.]+" yMax="([\d.]+)">([^<]*)<', page):
            y = float(ymin)
            if y < HEADER_Y:
                continue
            yield page_no, y, round(float(ymax) - y, 2), html.unescape(w)


def parse(pdfs: list[Path], prof: Profile) -> tuple[str, dict[str, str]]:  # noqa: C901
    """Body text with markers as '[key]' (key unique per document), and key → references."""
    body: list[str] = []
    marks: list[tuple[str, int]] = []          # (label, index into body of placeholder)
    notes: list[tuple[str, list[str]]] = []    # (label, references) in order
    for pdf in pdfs:
        prev_was_ref = False
        last_y = None
        for _, y, h, w in _words(pdf):
            if h >= prof.body:
                if body and body[-1].endswith("-") and last_y is not None and y > last_y + 1:
                    body[-1] = body[-1][:-1] + w            # hyphenated across a line break
                else:
                    body.append(w)
                last_y = y
                prev_was_ref = False
            elif (h < prof.body and body and re.fullmatch(r"[A-Z]+[.,;:’)]*", w)
                  and re.search(r"(^|\W)[A-Z]$", body[-1])):
                body[-1] += w                              # small capitals: L + ORD → LORD
            elif prof.marker[0] <= h <= prof.marker[1] and MARK.match(w):
                marks.append((w, len(body)))
                body.append("\0")
            else:                                          # footnote area
                m = LABEL.match(w)
                if m and abs(h - prof.ref) > 0.02:
                    notes.append((m.group(1), []))
                    prev_was_ref = False
                    continue
                if not notes:
                    continue
                is_ref = abs(h - prof.ref) <= 0.02
                if is_ref:
                    if prev_was_ref:
                        notes[-1][1][-1] += " " + w
                    else:
                        notes[-1][1].append(w)
                prev_was_ref = is_ref
    # match markers to notes by label, in order
    proofs: dict[str, str] = {}
    j = 0
    for k, (label, pos) in enumerate(marks):
        while j < len(notes) and notes[j][0] != label:
            j += 1
        key = f"m{k}"
        if j < len(notes):
            refs = [re.sub(r"([–,])\s+", r"\1 ", r.rstrip(".")).replace("– ", "–") for r in notes[j][1]]
            proofs[key] = "; ".join(r for r in refs if re.search(r"\d", r))
            j += 1
        body[pos] = f"[{key}]"
    text = " ".join(body)
    text = re.sub(r"\s+\[(m\d+)\]", r"[\1]", text)       # marker sticks to the preceding word
    text = re.sub(r"\s+([)\]])", r"\1", text).replace("( ", "(")
    text = re.sub(r"([a-z])- ([a-z])", r"\1\2", text)    # words broken across lines
    return text, proofs


def _footnoted(text: str, proofs: dict[str, str], prefix: str) -> str:
    """Re-key the document-wide markers as a, b, c… within one article or answer."""
    keys = re.findall(r"\[(m\d+)\]", text)
    local = {}
    for i, k in enumerate(keys):
        local[k] = chr(ord("a") + i % 26) * (i // 26 + 1)     # a … z, aa … zz
    text = re.sub(r"\[(m\d+)\]", lambda m: f"[{local[m.group(1)]}]", text)
    return with_footnotes(text, {local[k]: proofs[k] for k in keys if proofs.get(k)}, prefix)


def build_wcf(texts: Path) -> Work:
    text, proofs = parse([catalog.path(texts, "wcf")], WCF)
    text = text[text.index("Chapter 1 "):]
    root = Node(id="wcf", level="Work", title="The Westminster Confession of Faith")
    chapters = list(re.finditer(r"Chapter (\d+) ", text))
    for i, m in enumerate(chapters):
        n = int(m.group(1))
        chunk = text[m.end(): chapters[i + 1].start() if i + 1 < len(chapters) else len(text)]
        starts = []
        pos, k = 0, 1
        while (p := chunk.find(f"{k}. ", pos)) >= 0 and (k == 1 or p > pos):
            # an article number begins a sentence: previous char is a space or the title end
            if p == 0 or chunk[p - 1] == " ":
                starts.append(p)
                pos, k = p + 2, k + 1
            else:
                pos = p + 1
        title = chunk[:starts[0]].strip() if starts else chunk.strip()
        ch = Node(id=f"wcf.{n}", level="Chapter", number=f"Chapter {n}", title=title)
        for a, p in enumerate(starts, 1):
            end = starts[a] if a < len(starts) else len(chunk)
            body = chunk[p + len(f"{a}. "): end].strip()
            ch.children.append(Node(id=f"wcf.{n}.{a}", level="Section", number=f"{n}.{a}", title="",
                                    text=_footnoted(body, proofs, f"{n}.{a}")))
        root.children.append(ch)
    return Work(id="wcf", author="Westminster Assembly", title="The Westminster Confession of Faith",
                year=1646, tradition="Reformed (Presbyterian) — PCA text", levels=["Chapter", "Section"],
                file_level="Chapter", root=root, category="standards/confessions", short="WCF",
                page_note="Cited by chapter and section. Text and proof texts as adopted by the PCA "
                          "(American revisions; 24.4 and 25.6 as amended).")


def _questions(text: str, prefix: str) -> list[tuple[int, str, str]]:
    out = []
    qs = list(re.finditer(r"Q\. (\d+)\. ", text))
    for i, m in enumerate(qs):
        end = qs[i + 1].start() if i + 1 < len(qs) else len(text)
        chunk = text[m.end():end]
        q, sep, a = chunk.partition(" A. ")
        if not sep:
            continue
        out.append((int(m.group(1)), q.strip(), a.strip()))
    return out


def build_catechism(texts: Path, which: str) -> Work:
    if which == "wsc":
        pdfs, title, wid = [catalog.path(texts, "wsc")], "The Westminster Shorter Catechism", "wsc"
    else:
        pdfs = [catalog.path(texts, "wlc"), catalog.path(texts, "wlc", "part2")]
        title, wid = "The Westminster Larger Catechism", "wlc"
    root = Node(id=wid, level="Work", title=title)
    seen: dict[int, Node] = {}
    for pdf in pdfs:                     # parse separately: the two WLC parts overlap
        text, proofs = parse([pdf], CAT)
        for n, q, a in _questions(text, wid):
            if n in seen and len(seen[n].text) > len(a):
                continue                 # keep the fuller copy of a question the parts share
            seen[n] = Node(id=f"{wid}.q{n}", level="Question", number=f"Q. {n}",
                           title=re.sub(r"\[m\d+\]", "", q), text=_footnoted(a, proofs, f"q{n}"))
    expected = 107 if wid == "wsc" else 196
    missing = [n for n in range(1, expected + 1) if n not in seen]
    if missing:
        print(f"{wid}: questions not found: {missing}")
    root.children = [seen[n] for n in sorted(seen)]
    return Work(id=wid, author="Westminster Assembly", title=title, year=1647,
                tradition="Reformed (Presbyterian) — PCA text", levels=["Question"], file_level="Work",
                root=root, category="standards/catechisms", short=wid.upper(),
                page_note="Cited by question. Text and proof texts as adopted by the PCA.")
