"""Every book on CCEL (ccel.org/index/title), in sources/ccel_titles.yaml, each marked with the
catalog work that holds it if the library has it. It answers "is this free to add, and where?"
for the book queue and for choosing what to add next.

    uv run python -m st.ccel_titles             # re-mark what the library has (after adding a work)
    uv run python -m st.ccel_titles --refresh   # download CCEL's title index again first

Each entry: ccel (the book's path on ccel.org: `owen/temptation` is
https://ccel.org/ccel/owen/temptation.html, and its ThML is …/owen/temptation.xml), title,
author, language (when not English), classic (CCEL's own mark), have (the catalog work ID).
A `note` written by hand on an entry is kept when the file is remade.
"""

from __future__ import annotations

import html
import re
import sys
import urllib.request
from functools import lru_cache

import yaml

from st import catalog
from st.paths import ROOT

FILE = ROOT / "sources" / "ccel_titles.yaml"
INDEX = "https://ccel.org/index/title"

# Works the library has from somewhere other than CCEL, or whose CCEL copy has another path.
ALSO = {
    "wcf": ["anonymous/westminster3"], "wsc": ["anonymous/westminster1"],
    "wlc": ["anonymous/westminster2"], "hc": ["anonymous/heidelberg", "creeds/heidelberg-cat"],
    "dort": ["anonymous/canonsofdort"], "scots": ["anonymous/scotconf"],
    "helvetic2": ["creeds/helvetic.htm"], "art39": ["cofe/39articles/index"], "lbcf": ["anonymous/bcf"],
    "creeds": ["creeds/apostles.creed", "creeds/athanasian.creed", "creeds/nicene.creed"],
    "strong": ["strong/theology1", "strong/theology2", "strong/theology3"],
    "josephus": ["josephus/works"], "aquinas_summa": ["aquinas/summa/home"],
    "spurgeon_mtp": [f"spurgeon/sermons{n:02d}" for n in range(1, 64)],
}


def parse(page: str) -> list[dict]:
    """The title index page → entries, in CCEL's order."""
    out = []
    for p in re.findall(r'<p class="List2">(.*?)</p>', page, re.S):
        m = re.search(r'<a href="/(?:ccel/)?([^"]+?)(?:\.html)?">(.*?)</a>', p, re.S)
        if not m:
            continue
        e = {"ccel": m.group(1), "title": html.unescape(re.sub(r"\s+", " ", m.group(2))).strip()}
        a = re.search(r'class="authorName">\s*\(<a[^>]*>(.*?)</a>', p, re.S)
        if a:
            e["author"] = html.unescape(a.group(1)).strip()
        rest = re.sub(r"<[^>]+>", " ", p.split("</span>")[-1] if a else p[m.end():])
        lang = [x for x in re.findall(r"\(([^()]+)\)", rest) if x != "classic"]
        if lang:
            e["language"] = lang[0]
        if "(classic)" in p:
            e["classic"] = True
        out.append(e)
    return out


def held() -> dict[str, str]:
    """CCEL path → catalog work ID, for every work the library has."""
    out: dict[str, str] = {}
    for wid, e in catalog.entries().items():
        for f in e.files:
            m = re.match(r"https://ccel\.org/ccel/(?:[a-z]/)?([^/]+)/([^/.]+)", f.url or "")
            if m:
                out.setdefault(f"{m.group(1)}/{m.group(2)}", wid)
    for wid, paths in ALSO.items():
        for p in paths:
            out.setdefault(p, wid)
    return out


def write(entries: list[dict]) -> tuple[int, int]:
    have = held()
    for e in entries:
        e.pop("have", None)
        if e["ccel"] in have:
            e["have"] = have[e["ccel"]]
    lines = [
        "# Every book on CCEL (https://ccel.org/index/title), marked `have:` with the catalog work",
        "# that holds it. Made by `uv run python -m st.ccel_titles` (--refresh downloads the index",
        "# again); a `note:` added by hand is kept. ccel: owen/temptation is",
        "# https://ccel.org/ccel/owen/temptation.html, and its ThML is …/owen/temptation.xml.",
        "",
    ]
    for e in entries:
        lines.append("- " + yaml.safe_dump(e, default_flow_style=True, allow_unicode=True,
                                            width=10**6, sort_keys=False).strip())
    FILE.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return len(entries), sum(1 for e in entries if "have" in e)


@lru_cache(maxsize=1)
def load() -> list[dict]:
    return yaml.safe_load(FILE.read_text(encoding="utf-8")) or [] if FILE.exists() else []


def main(argv: list[str]) -> None:
    current = [dict(e) for e in load()]
    if "--refresh" in argv:
        old = {e["ccel"]: e for e in current}
        req = urllib.request.Request(INDEX, headers={"User-Agent": "st-library"})
        entries = parse(urllib.request.urlopen(req, timeout=60).read().decode("utf-8"))
        for e in entries:                                   # keep notes written by hand
            if old.get(e["ccel"], {}).get("note"):
                e["note"] = old[e["ccel"]]["note"]
    else:
        entries = current
    n, have = write(entries)
    print(f"{FILE.relative_to(ROOT)}: {n} titles, {have} in the library")


if __name__ == "__main__":
    main(sys.argv[1:])
