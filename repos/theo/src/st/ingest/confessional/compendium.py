"""Confessions, creeds and catechisms from the Reformed Standards compendium (YAML, Apache-2.0).

Source: https://github.com/reformed-standards/compendium (data/…), copied into
texts/confessions/compendium/ and texts/catechisms/compendium/.

Markers in the text ('[a]') become Markdown footnotes holding the proof texts.
"""

from __future__ import annotations

import re
from pathlib import Path

import yaml

from st.ingest.confessional.common import format_refs, with_footnotes
from st.model import Node, Work


def _load(src: Path, name: str) -> dict:
    return yaml.safe_load((src / f"{name}.yaml").read_text(encoding="utf-8"))


def _text(t: str | None) -> str:
    """Keep paragraph breaks; unwrap lines inside paragraphs."""
    paras = [" ".join(p.split()) for p in re.split(r"\n\s*\n", (t or "").strip())]
    return "\n\n".join(p for p in paras if p)


def _proofs(verses) -> dict[str, str]:
    if isinstance(verses, dict):
        return {str(k): format_refs(v if isinstance(v, list) else [v]) for k, v in verses.items() if v}
    return {}


def _body(item: dict, prefix: str) -> str:
    text = _text(item.get("text") or item.get("answer"))
    verses = item.get("verses")
    if isinstance(verses, list) and verses:          # one list for the whole article (1689)
        return text + f"\n\n[^{prefix}]: {format_refs(verses)}"
    return with_footnotes(text, _proofs(verses), prefix)


def _title(s: str) -> str:
    return " ".join(str(s).split()).rstrip(".")


# --------------------------------------------------------------------------- confessions

def chapters_articles(src: Path, file: str, wid: str, short: str, title: str, year: int, tradition: str,
                      note: str = "") -> Work:
    """Chapter > Section (WCF-shaped: 1689, Savoy)."""
    d = _load(src, file)
    root = Node(id=wid, level="Work", title=title)
    for c in d["chapters"]:
        n = int(c["number"])
        ch = Node(id=f"{wid}.{n}", level="Chapter", number=f"Chapter {n}", title=_title(c["name"]))
        for a in c.get("articles", []):
            k = int(a["number"])
            ch.children.append(Node(id=f"{wid}.{n}.{k}", level="Section", number=f"{n}.{k}", title="",
                                    text=_body(a, f"{n}.{k}")))
        root.children.append(ch)
    return Work(id=wid, author=d.get("author", ""), title=title, year=year, tradition=tradition,
                levels=["Chapter", "Section"], file_level="Chapter", root=root, category="standards/confessions",
                short=short, page_note=note or "Cited by chapter and section.")


def articles(src: Path, file: str, wid: str, short: str, title: str, year: int, tradition: str,
             level: str = "Article", roman: bool = False, file_level: str = "Work", note: str = "") -> Work:
    """A flat list of numbered articles/chapters (Belgic, Scots, Second Helvetic, 39 Articles)."""
    d = _load(src, file)
    root = Node(id=wid, level="Work", title=title)
    for c in d["chapters"]:
        n = int(c["number"])
        num = _roman(n) if roman else str(n)
        root.children.append(Node(id=f"{wid}.{n}", level=level, number=f"{level} {num}", title=_title(c["name"]),
                                  text=_body(c, f"{n}")))
    return Work(id=wid, author="", title=title, year=year, tradition=tradition, levels=[level],
                file_level=file_level, root=root, category="standards/confessions", short=short,
                page_note=note or f"Cited by {level.lower()}.")


def _roman(n: int) -> str:
    vals = [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"),
            (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")]
    out = ""
    for v, s in vals:
        while n >= v:
            out, n = out + s, n - v
    return out


def dort(src: Path) -> Work:
    d = _load(src, "canons-of-dort")
    heads = ["I", "II", "III/IV", "V"]
    root = Node(id="dort", level="Work", title="The Canons of Dort")
    for c, head in zip(d["chapters"], heads):
        seg = head.replace("/", "-").lower()
        h = Node(id=f"dort.{seg}", level="Head", number=f"Head {head}", title=_title(c["name"]))
        for a in c["articles"]:
            k = int(a["number"])
            h.children.append(Node(id=f"dort.{seg}.a{k}", level="Article", number=f"{head}.{k}", title="",
                                   text=_body(a, f"{seg}a{k}")))
        if c.get("rejections"):
            rej = Node(id=f"dort.{seg}.rej", level="Rejection of Errors", number="",
                       title="Rejection of Errors")
            for a in c["rejections"]:
                k = int(a["number"])
                rej.children.append(Node(id=f"dort.{seg}.rej.r{k}", level="Rejection", number=f"{head}, Rej. {k}",
                                         title="", text=_body(a, f"{seg}r{k}")))
            h.children.append(rej)
        root.children.append(h)
    if d.get("conclusion"):
        root.children.append(Node(id="dort.conclusion", level="Conclusion", title="Conclusion",
                                  text=_text(d["conclusion"])))
    return Work(id="dort", author="Synod of Dort", title="The Canons of Dort", year=1619,
                tradition="Reformed (Dutch)", levels=["Head", "Article"], file_level="Head", root=root,
                category="standards/confessions", short="Dort",
                page_note="Cited by head and article (e.g. Dort I.7; Dort I, Rej. 3).")


def creeds(src: Path) -> Work:
    root = Node(id="creeds", level="Work", title="The Ecumenical Creeds")
    for file, seg, title in [("apostles-creed", "apostles", "The Apostles’ Creed"),
                             ("nicene-creed", "nicene", "The Nicene Creed (381)"),
                             ("athanasian-creed", "athanasian", "The Athanasian Creed"),
                             ("chalcedonian-definition", "chalcedon", "The Definition of Chalcedon (451)")]:
        d = _load(src, file)
        root.children.append(Node(id=f"creeds.{seg}", level="Creed", title=title, text=_body(d, seg)))
    return Work(id="creeds", author="", title="The Ecumenical Creeds", year=451,
                tradition="Ancient church", levels=["Creed"], file_level="Work", root=root,
                category="standards/confessions", short="",
                page_note="Cited by creed. The Apostles’ Creed here is the modern ecumenical (ELLC) wording "
                          "(“descended to the dead”); the traditional form (“descended into hell”, "
                          "“Holy Ghost”) is quoted in HC Q. 23.")


# --------------------------------------------------------------------------- catechisms

def heidelberg(src: Path) -> Work:
    d = _load(src, "heidelberg-catechism")
    root = Node(id="hc", level="Work", title="The Heidelberg Catechism")
    for day in d["days"]:
        n = int(day["number"])
        ld = Node(id=f"hc.ld{n}", level="Lord’s Day", number=f"Lord’s Day {n}", title="")
        for q in day["questions"]:
            k = int(q["number"])
            ld.children.append(Node(id=f"hc.ld{n}.q{k}", level="Question", number=f"Q. {k}",
                                    title=_title(q["question"]) + ("?" if not q["question"].strip().endswith("?") else ""),
                                    text=_body(q, f"q{k}")))
        root.children.append(ld)
    return Work(id="hc", author="Zacharias Ursinus and Caspar Olevianus", title="The Heidelberg Catechism",
                year=1563, tradition="Reformed (German/Dutch)", levels=["Lord’s Day", "Question"],
                file_level="Work", root=root, category="standards/catechisms", short="HC",
                page_note="Cited by question (Lord’s Day in brackets).")


def young_children(src: Path) -> Work:
    d = _load(src, "catechism-young-children")
    root = Node(id="cyc", level="Work", title="Catechism for Young Children")
    for q in d["questions"]:
        k = int(q["number"])
        root.children.append(Node(id=f"cyc.q{k}", level="Question", number=f"Q. {k}",
                                  title=" ".join(q["question"].split()), text=_body(q, f"q{k}")))
    return Work(id="cyc", author="Joseph P. Engles", title="Catechism for Young Children", year=1840,
                tradition="Reformed (Presbyterian)", levels=["Question"], file_level="Work", root=root,
                category="standards/catechisms", short="CYC", page_note="Cited by question.")


# --------------------------------------------------------------------------- church order

HISTORICAL = ("Historical Westminster Assembly document (1645), not a PCA standard: the PCA's own "
              "rules are in its Book of Church Order. Cited by section title.")


def sections(src: Path, file: str, wid: str, short: str, title: str, year: int,
             first_title: str = "Preface") -> Work:
    """Unnumbered sections in order (Form of Government, Directory for Worship)."""
    d = _load(src, file)
    root = Node(id=wid, level="Work", title=title)
    for i, c in enumerate(d["chapters"], 1):
        name = _title(c.get("name") or "") or first_title
        root.children.append(Node(id=f"{wid}.s{i}", level="Section", number="", title=name,
                                  text=_body(c, f"s{i}")))
    return Work(id=wid, author="Westminster Assembly", title=title, year=year,
                tradition="Reformed (Presbyterian) — historical", levels=["Section"], file_level="Work",
                root=root, category="standards/church_order", short=short, page_note=HISTORICAL)
