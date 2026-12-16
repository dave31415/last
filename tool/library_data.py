#!/usr/bin/env python3
"""Bring the library's data from a copy of the original Theo into this project's data/ folder.

    python3 tool/library_data.py /path/to/theology

It reads the original and changes nothing there. It writes, under data/ (which git ignores: the
text is partly in copyright and must never be committed):

    data/theology.db     the library index, copied
    data/vectors/        the search-by-meaning vectors, copied
    data/catalog.json    what catalog.yaml says about each work that the library adapter needs:
                         shelves (with the wording shown for each), citation style, pages, licence,
                         stand-ins, the note on each Bible; and the hand-kept
                         list of book introductions (data/book_intros.yaml)

With --catalog-only it writes only catalog.json (the copies are 2.5 GB and take a while).
It needs PyYAML to read the catalog (`pip install pyyaml`, or run it with the original's own
Python environment).
"""

from __future__ import annotations

import hashlib
import json
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
DATA = HERE / "data"


def sha(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while block := f.read(1 << 20):
            h.update(block)
    return h.hexdigest()


def copy(src: Path, dst: Path) -> None:
    if dst.exists() and dst.stat().st_size == src.stat().st_size and sha(dst) == sha(src):
        print(f"same      {dst.relative_to(HERE)}")
        return
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)
    if sha(dst) != sha(src):
        sys.exit(f"copy of {src} does not match the original")
    print(f"copied    {dst.relative_to(HERE)}")


def catalog(theo: Path) -> dict:
    import yaml

    doc = yaml.safe_load((theo / "catalog.yaml").read_text(encoding="utf-8"))
    works, bibles = [], []
    for w in doc["works"]:
        if w.get("kind") == "bible":
            bibles.append({"id": w["id"], "label": w.get("label") or w["id"], "note": w.get("note")})
            continue
        licence = w.get("licence") or {}
        cite = w.get("cite") or {}
        works.append({
            "id": w["id"],
            "cite_name": cite.get("name") or "",
            "cite_abbr": cite.get("abbr") or "",
            "cite_style": cite.get("style") or "",
            "pages": w.get("pages") or "printed",
            "serve_to_others": licence.get("serve_to_others", True) is not False,
            "send_to": list(licence.get("send_to") or []),
            "alternative_to": w.get("alternative_to") or "",
        })
    shelves = [{"id": s["id"], "cite": s.get("cite") or "", "prompt": s.get("prompt") or "",
                "categories": [{"id": c["id"], "name": c["name"]} for c in s["categories"]]}
               for s in doc.get("shelves", [])]
    intros_file = theo / "data" / "book_intros.yaml"
    intros = {}
    if intros_file.exists():
        for book, entry in (yaml.safe_load(intros_file.read_text(encoding="utf-8")) or {}).items():
            intros[book] = list((entry or {}).get("add") or [])
    return {"shelves": shelves, "works": works, "bibles": bibles, "book_intros": intros}


def main() -> None:
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if len(args) != 1:
        sys.exit(__doc__)
    theo = Path(args[0]).resolve()
    if not (theo / "catalog.yaml").exists():
        sys.exit(f"{theo} has no catalog.yaml: it is not the original Theo")
    DATA.mkdir(exist_ok=True)
    if "--catalog-only" not in sys.argv:
        copy(theo / "data" / "theology.db", DATA / "theology.db")
        for f in sorted((theo / "data" / "vectors").glob("*")):
            copy(f, DATA / "vectors" / f.name)
    (DATA / "catalog.json").write_text(json.dumps(catalog(theo), indent=1, ensure_ascii=False), encoding="utf-8")
    print("wrote     data/catalog.json")


if __name__ == "__main__":
    main()
