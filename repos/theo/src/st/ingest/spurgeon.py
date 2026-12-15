"""C. H. Spurgeon's sermons (New Park Street and Metropolitan Tabernacle Pulpit), from the
spurgeongems.org PDFs: one PDF per sermon (chsN.pdf), in the folder named by `dir:` in
sources/spurgeon_mtp.yaml (texts/sermons/Spurgeon_Metropolitan-Tabernacle-Pulpit/).

Each PDF's first page carries the title, "NO. N", the delivery line ("DELIVERED ON LORD'S-DAY
MORNING, JULY 16, 1871 ...") and the text with its reference; the footer names the volume.
Pages 2+ carry a running header (page number, short title, "Sermon #N") and footer ("Volume 17",
page number). The sermon ends with "PORTION OF SCRIPTURE READ BEFORE SERMON—..." and the site's
editorial note ("Taken from The Metropolitan Tabernacle Pulpit ..."), which is dropped.

Tree: Volume › Sermon › Division. Divisions are Spurgeon's own heads: paragraphs opening
"I.", "II.", ... in sequence. The sermon node holds the header and introduction.
Pages are PDF pages within each sermon's file; the printed volume pagination isn't carried.
"""

from __future__ import annotations

from typing import Any
import re
from pathlib import Path

from st import catalog
from st.bible import parse as parse_ref
from st.ingest.pdf import finish, normalize, page_texts
from st.model import Node, Work, roman_to_int
from st.text import CAPS_RUN, tidy_title


def _folder(texts_dir: Path) -> Path:
    """The sermon folder, from the collection manifest (catalog.yaml → sources/spurgeon_mtp.yaml)."""
    c = next(c for e, c in catalog.collections() if e.id == "spurgeon_mtp")
    return texts_dir / c["dir"]


SERMON_TAG = re.compile(r"^Sermons?\s*#\s*\d+[\w\-–—, ]*$", re.I)
VOLUME = re.compile(r"^Volume\s+(\d+)$", re.I)
# 'NO. 1000', 'NO 1406', 'N0. 165', 'NOS. 141-142', 'NO. 1451A', 'NO. 388-A', 'SERMON NO. 2001-A'
NUMBER = re.compile(r"^(?:SERMON\s+)?N[O0]S?\.?\s*(\d+)(?:\s*[-–—]\s*(\d+)|\s*[-–—]?\s*([A-Za-z]))?\.?$")

# Files not ingested, with the reason (the site keeps several duplicate or alternate copies)
SKIP = {
    "chs 566.pdf": "older copy of chs566.pdf",
    "chs 567.pdf": "older copy of chs567.pdf",
    "chs221-A.pdf": "second copy of the pastoral letter No. 221",
    "chs388-A.pdf": "copy of chs388a.pdf",
    "chs388-B.pdf": "copy of chs388b.pdf",
    "chs30 E.pdf": "alternate edition of No. 30 with one paragraph removed",
}


class NotASermon(ValueError):
    """A preface, notice or address by someone else: skipped, not an error."""


EDITORIAL = re.compile(r"^Taken from The (?:Metropolitan Tabernacle|New Park Street) Pulpit", re.I)
END_MATTER = re.compile(r"^(PORTION[S]? OF SCRIPTURE READ|HYMNS? FROM|EXPOSITION BY)", re.I)
HEAD = re.compile(r"^([IVXL]+)\.\s+(.*)", re.S)
HEAD_LINE = re.compile(r"^[IVXL]+\.\s+\S")


def _is_marker(line: str) -> bool:
    s = line.strip()
    return s.isdigit() or bool(SERMON_TAG.match(s)) or bool(VOLUME.match(s)) \
        or s.lower() == "metropolitan tabernacle pulpit" or s.lower() == "new park street pulpit"


def _strip_page(text: str) -> list[str]:
    """Drop the running header (up to and including the second marker line among the first
    four non-blank lines) and trailing footer lines (page number, 'Volume N')."""
    lines = [l.rstrip() for l in text.split("\n")]
    idx = [i for i, l in enumerate(lines) if l.strip()]
    top = idx[:4]
    marks = [i for i in top if _is_marker(lines[i])]
    if len(marks) >= 2:
        lines = lines[marks[-1] + 1:]
    elif marks and marks[0] == top[0]:
        lines = lines[marks[0] + 1:]
    while lines and (not lines[-1].strip() or _is_marker(lines[-1])):
        lines.pop()
    return lines


def _is_ref(line: str) -> bool:
    s = line.strip().rstrip(".")
    if not s or len(s) > 40 or s[0] in "“\"(":
        return False
    try:
        return bool(parse_ref(s))
    except ValueError:
        return False


def _header(lines: list[str]) -> tuple[dict, list[str]]:  # noqa: C901
    """Parse the first page's header. Returns (meta, remaining lines)."""
    nonblank = [l.strip() for l in lines if l.strip()]
    meta: dict[str, Any] = {"title": "", "number": None, "delivery": "", "text": "", "ref": "", "note": ""}
    meta["preamble"] = []
    i = next((k for k, l in enumerate(nonblank[:60]) if NUMBER.match(l)), None)
    if i is None:
        raise NotASermon("no 'NO. N' line in the header")
    if i <= 6:
        t0 = 0
    else:                         # a letter printed before the sermon: the title is the caps block above
        t0 = i
        while t0 > 0 and i - t0 < 4 and nonblank[t0 - 1].isupper():
            t0 -= 1
        meta["preamble"] = nonblank[:t0]
    m = NUMBER.match(nonblank[i])
    assert m                                   # i is a line that matches
    meta["number"], meta["to"], meta["letter"] = int(m.group(1)), m.group(2), (m.group(3) or "").upper()
    banner = re.compile(r"TABERNACLE\s+PULPIT\s+VOL|^THE METROPOLITAN$|^Published in \d{4}", re.I)
    title_lines = [l for l in nonblank[t0:i] if not banner.search(l)]
    meta["title"] = re.sub(r",?\s+Or\s+", ", or ", tidy_title(" ".join(title_lines)))
    i += 1
    if i < len(nonblank) and nonblank[i].upper() in ("A SERMON", "A SHORT SERMON"):
        i += 1
    # the delivery block runs to the text's opening quote; with no text (a letter, a notice), it is
    # the run of capitalised lines, so the letter's body isn't swallowed
    q = next((k for k in range(i, min(i + 8, len(nonblank))) if nonblank[k][0] in "“\""), None)
    if q is not None:
        delivery, i = nonblank[i:q], q
    else:
        delivery = []
        while i < len(nonblank) and nonblank[i].isupper() and len(delivery) < 6:
            delivery.append(nonblank[i])
            i += 1
    joined = " ".join(delivery)
    by = re.search(r"\bBY\s+((?:THE\s+)?(?:REV\.?\s+)?[A-Z’'. ]+)", joined)
    if by and "SPURGEON" not in joined.upper():        # an address by another preacher at the Tabernacle
        raise NotASermon(f"by {by.group(1).strip().title()}, not Spurgeon")
    # text: from the opening quote to the reference line
    j = i
    while j < len(nonblank) and j < i + 30 and not _is_ref(nonblank[j]):
        j += 1
    if j < len(nonblank) and _is_ref(nonblank[j]) and i < len(nonblank) and nonblank[i][0] in "“\"":
        meta["text"] = " ".join(nonblank[i:j])
        meta["ref"] = nonblank[j].rstrip(".")
        i = j + 1
    elif not delivery and not meta["title"]:
        raise ValueError("header not recognised")
    if not meta["title"] and delivery:      # title printed in the delivery block ('X BY C. H. SPURGEON')
        meta["title"] = tidy_title(re.split(r"\s+BY\s+", delivery[0])[0])
        delivery[0] = delivery[0][len(re.split(r"\s+BY\s+", delivery[0])[0]):].strip()
        delivery = [d for d in delivery if d]
    meta["delivery"] = tidy_title(" ".join(delivery).replace(",", " ,")).replace(" ,", ",")
    if i < len(nonblank) and nonblank[i].startswith("("):
        k = i
        while k < len(nonblank) and not nonblank[k].rstrip().endswith(")"):
            k += 1
        meta["note"] = " ".join(nonblank[i:k + 1])
        i = k + 1
    # hand back the rest, keeping blank lines for paragraphing
    rest_start = nonblank[i] if i < len(nonblank) else None
    pos = next((n for n, l in enumerate(lines) if rest_start is not None and l.strip() == rest_start
                and n >= i), len(lines))
    return meta, lines[pos:]


def _delivery_sentence(d: str) -> str:
    d = re.sub(r"\bBy C\. H\. Spurgeon,?\s*", "by C. H. Spurgeon ", d, flags=re.I)
    d = re.sub(r"\bLord’s-Day\b", "Lord’s-day", d)
    d = re.sub(r"\b(Morning|Evening|Afternoon)\b", lambda m: m.group(1).lower(), d)
    d = " ".join(d.split()).rstrip(",")
    return d[:1].upper() + d[1:] + "."


def _division_title(para: str) -> str:
    """Spurgeon marks each head by setting its key phrase in capitals ("let us consider THE
    CAUSES OF THIS UNBELIEF"). Use the sentence holding that phrase when it is short, else the
    phrase alone; with no capitals, the opening sentence or words."""
    head = HEAD.match(para)
    assert head, para
    body = head.group(2).strip()
    sentences = re.findall(r".+?(?:[.?!](?=\s|$)|$)", body)[:3]
    for sent in sentences:
        sent = sent.strip()
        caps = next((c for c in CAPS_RUN.finditer(sent) if len(c.group(0).replace(" ", "")) >= 5), None)
        if caps is None:
            continue
        if sent.isupper() or caps.group(0).strip(" ,;—?!.") == sent.strip(" ,;—?!."):
            return tidy_title(sent.rstrip("."))
        if len(sent.split()) <= 18:
            return sent.rstrip(".")
        return tidy_title(caps.group(0).strip(" ,;—"))
    first = sentences[0].strip() if sentences else body
    if len(first.split()) <= 16:
        return first.rstrip(".")
    words = first.split()
    return " ".join(words[:12]).rstrip(",;:") + "…"


def sermon(path: Path) -> tuple[int | None, Node]:  # noqa: C901
    """(volume, sermon node) for one PDF. The volume is None when the PDF has no footer."""
    pages = [normalize(t) for t in page_texts(path)]
    if not pages or not pages[0].strip():
        raise ValueError("no extractable text (damaged or empty PDF?)")
    vol = next((int(m.group(1)) for p in pages for l in p.split("\n")
                if (m := VOLUME.match(l.strip()))), None)
    meta, body0 = _header(_strip_page(pages[0]))
    raw = list(body0)
    if meta["preamble"]:           # e.g. a letter "To the Readers" printed before the sermon
        raw = ["*Printed with this sermon:*", ""] + meta["preamble"] + [""] + raw
    for p, t in enumerate(pages[1:], 2):
        raw += [f"\n<!-- p.{p} -->\n"] + _strip_page(t)
    # drop the site's editorial note; keep the Scripture-reading line as a closing note
    out, end_notes = [], []
    for l in raw:
        s = l.strip()
        if EDITORIAL.match(s):
            break
        if END_MATTER.match(s):
            end_notes.append(s)
            continue
        if end_notes and s and not s.startswith("<!--"):
            end_notes[-1] += " " + s           # wrapped end-matter line
            continue
        if HEAD_LINE.match(s):
            out.append("")                     # a head always starts a paragraph
        out.append(l)
    text = finish("\n".join(out))

    n, letter = meta["number"], meta["letter"]
    sid = f"spurgeon_mtp.v{vol or 0}.s{n}{letter.lower()}"
    label = f"Nos. {n}–{meta['to']}" if meta["to"] else f"No. {n}{letter}"
    title = meta["title"] + (f" ({meta['ref']})" if meta["ref"] else "")
    node = Node(id=sid, level="Sermon", number=label, title=title,
                page_start="1", page_end=str(len(pages)))
    head = [f"*{_delivery_sentence(meta['delivery'])}*"] if meta["delivery"] else []
    if meta["text"]:
        head.append(f"> {meta['text']} — {meta['ref']}")
    if meta["note"]:
        head.append(meta["note"])

    # split into Spurgeon's numbered heads (I., II., ... in sequence)
    paras = re.split(r"\n\s*\n", text)
    parts: list[list[str]] = [head]
    page = "1"
    starts = []
    expect = 1
    for para in paras:
        m = HEAD.match(para)
        if m and roman_to_int(m.group(1)) == expect:
            parts.append([])
            starts.append((m.group(1), _division_title(para), page))
            expect += 1
        parts[-1].append(para)
        for pm in re.finditer(r"<!-- p\.(\S+?) -->", para):
            page = pm.group(1)
    tail = [tidy_title(n.split("—", 1)[0]) + ": " + tidy_title(n.split("—", 1)[1])
            if "—" in n else n for n in end_notes]
    if tail:
        parts[-1].append("\n\n".join(f"*{t}.*" for t in tail))
    node.text = "\n\n".join(parts[0]).strip()
    for k, ((num, dtitle, pg), body) in enumerate(zip(starts, parts[1:])):
        nxt = starts[k + 1][2] if k + 1 < len(starts) else node.page_end
        node.children.append(Node(id=f"{sid}.{num.lower()}", level="Division", number=num, title=dtitle,
                                  text="\n\n".join(body).strip(), page_start=pg, page_end=nxt))
    return vol, node


def _num(s: Node) -> int:
    m = re.match(r"s(\d+)", s.id.rsplit(".", 1)[1])
    assert m, s.id
    return int(m.group(1))


def _renumber(s: Node, vol: int) -> None:
    """Move a sermon (and its divisions) into volume `vol`."""
    old = s.id
    for n in s.walk():
        n.id = n.id.replace(old, f"spurgeon_mtp.v{vol}.{old.rsplit('.', 1)[1]}", 1)


def _file_key(p: Path) -> tuple[int, str]:
    m = re.match(r"chs(\d+)", p.stem)
    return (int(m.group(1)) if m else 10**6, p.stem)


def build(texts_dir: Path) -> Work:  # noqa: C901
    d = _folder(texts_dir)
    files = sorted(d.glob("chs*.pdf"), key=_file_key)
    if not files:
        raise FileNotFoundError(d)
    root = Node(id="spurgeon_mtp", level="Work", title="The Metropolitan Tabernacle Pulpit")
    parsed: list[tuple[int | None, Node, str]] = []
    skipped, problems = [], []
    for f in files:
        if f.name in SKIP:
            skipped.append(f"{f.name} ({SKIP[f.name]})")
            continue
        try:
            vol, s = sermon(f)
        except NotASermon as e:
            skipped.append(f"{f.name} ({e})")
            continue
        except Exception as e:                 # one unreadable PDF must not sink the whole ingest
            problems.append(f"{f.name}: {type(e).__name__}: {e}")
            continue
        parsed.append((vol, s, f.name))
    # a PDF without the 'Volume N' footer takes the volume of the sermons numbered around it
    known = sorted((_num(s), v) for v, s, _ in parsed if v is not None)
    vols: dict[int, Node] = {}
    seen: dict[str, str] = {}
    for vol, s, fname in parsed:
        if vol is None:
            if not known:
                problems.append(f"{fname}: no volume footer, and no other sermon to infer it from")
                continue
            vol = max((v for k, v in known if k <= _num(s)), default=known[0][1])
            _renumber(s, vol)
        if s.id in seen:
            problems.append(f"{fname}: duplicate of {seen[s.id]} ({s.id}), skipped")
            continue
        seen[s.id] = fname
        if vol not in vols:
            vols[vol] = Node(id=f"spurgeon_mtp.v{vol}", level="Volume", number=f"Vol. {vol}", title="")
        vols[vol].children.append(s)
    for v in sorted(vols):
        node = vols[v]
        node.children.sort(key=lambda s: (_num(s), s.id))
        node.page_start, node.page_end = None, None
        root.children.append(node)
    print(f"spurgeon_mtp: {len(seen)} sermons in {len(vols)} volumes; {len(skipped)} files skipped "
          f"(prefaces, duplicates, other preachers); {len(problems)} problems")
    for p in problems:
        print("  problem: " + p)
    return Work(
        id="spurgeon_mtp", author="C. H. Spurgeon",
        title="The New Park Street and Metropolitan Tabernacle Pulpit", year=1855,
        tradition="Reformed Baptist", levels=["Volume", "Sermon", "Division"], file_level="Sermon",
        root=root, category="sermons", short="MTP",
        page_note="Pages are pages of each sermon's spurgeongems.org PDF (lightly edited text: spelling, "
                  "punctuation, deity pronouns); the printed volume pagination isn't carried. "
                  "Cite by volume and sermon number.",
    )
