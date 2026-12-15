"""A single essay saved from a web page (a WordPress post, as HTML or a browser's .mhtml).

The post's body (`entry-content`, or the REST API's `content`) becomes the work. A paragraph that is all bold is a heading:
plain bold is a section, bold italic a subsection of the section before it, unless the catalog
lists its title under `top`. A bold paragraph longer than a heading (a publication note) and
anything before the first heading become the work's own text. The paragraphs after a heading
named "Notes", "Footnotes" or "Endnotes" are the notes ('12 Phil 1.23.', '* Delivered as…'),
and their markers in the text ('at least.1') become Markdown footnotes on the section that
cites them. Markers are found in order, each after the last, so verse references written the
same way ('2 Timothy 2.18') aren't taken for them.

catalog.yaml: ingest: {importer: web_essay, top: [<heading>, ...]}
"""

from __future__ import annotations

import email
import json
import re
from email import policy
from html.parser import HTMLParser
from pathlib import Path

from st.model import Node, Work

NOTES = {"notes", "footnotes", "endnotes"}
HEADING_MAX = 80                        # characters; a longer bold paragraph (a publication note) isn't a heading


def read_html(path: Path) -> str:
    """The HTML of a saved page: the file itself, the page inside a browser's .mhtml, or the post
    from a WordPress site's REST API (`/wp-json/wp/v2/posts?slug=…`, saved as .json), which, unlike
    the page itself, comes back byte-identical on every download, so its checksum holds."""
    raw = path.read_bytes()
    if path.suffix.lower() == ".json":
        post = json.loads(raw)
        post = post[0] if isinstance(post, list) else post
        return f'<div class="entry-content">{post["content"]["rendered"]}</div>'
    if path.suffix.lower() not in (".mhtml", ".mht"):
        return raw.decode("utf-8")
    msg = email.message_from_bytes(raw, policy=policy.default)
    for part in msg.walk():
        if part.get_content_type() == "text/html":
            return part.get_payload(decode=True).decode(   # type: ignore[union-attr]  # bytes, with decode=True
                part.get_content_charset() or "utf-8")
    raise ValueError(f"{path}: no HTML page inside")


class _Paragraphs(HTMLParser):
    """The post body's paragraphs, as Markdown, each with whether it is all bold or bold italic."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.depth = 0                  # div nesting inside entry-content (0: not inside)
        self.para: list[str] | None = None
        self.fmt: list[str] = []        # open strong/em, innermost last
        self.plain = False              # some text in this paragraph isn't bold
        self.italic = False             # some bold text is also italic
        self.out: list[tuple[str, bool, bool]] = []   # (markdown, all bold, italic)

    def handle_starttag(self, tag, attrs):
        cls = dict(attrs).get("class") or ""
        if self.depth == 0:
            if tag == "div" and "entry-content" in cls.split():
                self.depth = 1
            return
        if tag == "div":
            self.depth += 1
        elif tag == "p":
            self.para, self.fmt, self.plain, self.italic = [], [], False, False
        elif self.para is not None and tag in ("strong", "b", "em", "i"):
            self.fmt.append("**" if tag in ("strong", "b") else "*")
            self.para.append(self.fmt[-1])
        elif self.para is not None and tag == "br":
            self.para.append(" ")

    def handle_endtag(self, tag):
        if self.depth == 0:
            return
        if tag == "div":
            self.depth -= 1
        elif tag == "p" and self.para is not None:
            text = " ".join("".join(self.para).split())
            if text:
                self.out.append((text, not self.plain, self.italic))
            self.para = None
        elif self.para is not None and tag in ("strong", "b", "em", "i") and self.fmt:
            self.para.append(self.fmt.pop())

    def handle_data(self, data):
        if self.para is None:
            return
        self.para.append(data)
        if data.strip():
            if "**" not in self.fmt:
                self.plain = True
            elif "*" in self.fmt:
                self.italic = True


def _unformat(s: str) -> str:
    return re.sub(r"\*+", "", s).strip()


def _mark_notes(paras: list[list[str]], numbers: list[str]) -> list[list[str]]:
    """Each note number's first marker after the previous one ('least.1') → '[^1]'; returns, per
    paragraph, the numbers marked in it."""
    marked: list[list[str]] = [[] for _ in paras]
    at = (0, 0)                         # (paragraph, offset) the next marker comes after
    for n in numbers:
        pat = re.compile(rf"(?<=[A-Za-z.,;:!?”\"’)\]*]){re.escape(n)}(?!\d)")
        for i in range(at[0], len(paras)):
            text = paras[i][0]
            m = pat.search(text, at[1] if i == at[0] else 0)
            if m:
                paras[i][0] = text[: m.start()] + f"[^{n}]" + text[m.end():]
                marked[i].append(n)
                at = (i, m.start() + len(f"[^{n}]"))
                break
    return marked


def build(path: Path, wid: str, author: str, title: str, year: int, tradition: str, category: str,  # noqa: C901
          short: str = "", top: list[str] | None = None) -> Work:
    p = _Paragraphs()
    p.feed(read_html(path))
    if not p.out:
        raise ValueError(f"{path}: no entry-content paragraphs found")
    top_titles = {t.lower() for t in top or []}

    # split into the body and the notes
    body: list[list] = []                # [text, is a heading, italic]
    notes: dict[str, str] = {}
    in_notes = False
    for text, bold, italic in p.out:
        head = bold and len(_unformat(text)) <= HEADING_MAX
        if head and _unformat(text).lower() in NOTES:
            in_notes = True
            continue
        if in_notes:
            m = re.match(r"(\d+|\*+)\s+(.*)", text.replace("\xa0", " "))
            if m:
                notes[m.group(1)] = m.group(2).strip()
            elif notes:                 # a note running on into a second paragraph
                last = next(reversed(notes))
                notes[last] += "\n\n" + text
            continue
        body.append([text.replace("\xa0", " "), head, italic])

    numbers = sorted((k for k in notes if k.isdigit()), key=int)
    marked = _mark_notes(body, numbers)

    root = Node(id=wid, level="Work", title=title)
    preface = [f"*{notes[k]}*" for k in notes if not k.isdigit()]   # '* This is the … lecture'
    section: Node | None = None
    parent: Node = root
    counts = {id(root): 0}
    texts: dict[int, list[str]] = {id(root): []}
    cites: dict[int, list[str]] = {id(root): []}
    for (text, head, italic), ns in zip(body, marked):
        if head:
            name = _unformat(text)
            sub = italic and section is not None and name.lower() not in top_titles
            parent = section if sub and section is not None else root
            counts[id(parent)] = counts.get(id(parent), 0) + 1
            node = Node(id=f"{parent.id}.s{counts[id(parent)]}", level="Subsection" if sub else "Section",
                        title=name)
            parent.children.append(node)
            if not sub:
                section = node
            parent = node
            texts[id(node)], cites[id(node)] = [], []
            continue
        texts[id(parent)].append(" ".join(text.split()))
        cites[id(parent)].extend(ns)

    # what comes before the first heading, and unnumbered notes, as a section of its own: the
    # work itself carries no text
    about = [re.sub(r"^\*\*(.*)\*\*$", r"\1", t) for t in texts[id(root)]] + preface
    texts[id(root)] = []
    if about:
        node = Node(id=f"{wid}.about", level="Section", title="About this essay", kind="front_matter")
        root.children.insert(0, node)
        texts[id(node)] = about
    for node in root.walk():
        node.text = "\n\n".join(texts.get(id(node), []))
        if cites.get(id(node)):
            node.text += "\n\n" + "\n".join(f"[^{n}]: {notes[n]}" for n in cites[id(node)])
    levels = ["Section", "Subsection"] if any(c.children for c in root.children) else ["Section"]
    return Work(id=wid, author=author, title=title, year=year, tradition=tradition, levels=levels,
                file_level="Work", root=root, category=category, short=short)
