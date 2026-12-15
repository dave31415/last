"""Check that the code still builds the real library exactly as it stands in data/.

    uv run python tests/compare_library.py            # ingest and index (about 3 minutes)
    uv run python tests/compare_library.py --books    # ingest only (about 2 minutes)

Runs `st ingest` and `st index --no-vectors` into a temporary folder and compares the result with
data/books/ and data/theology.db: every file, and every table's rows. The tests only know the small
fixture library, so run this after changing anything under src/st/ingest/ or src/st/index/. It
needs the source texts (`st fetch`), and data/ must be up to date with the code as it was before
the change. Nothing in data/ is written.
"""

from __future__ import annotations

import argparse
import filecmp
import hashlib
import os
import sqlite3
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data"
# Tables that record when or from what the index was built, not what is in it.
NOT_CONTENT = {"meta"}


def run_st(data: Path, *args: str) -> None:
    """Run an `st` command in this process's Python, building into `data`."""
    env = {**os.environ, "ST_DATA": str(data), "ST_DIRECT": "1"}
    subprocess.run([sys.executable, "-m", "st.client", *args], cwd=ROOT, env=env, check=True,
                   stdout=subprocess.DEVNULL)


def differing_files(old: Path, new: Path) -> list[str]:
    """Paths that are missing on one side or differ in content."""
    out: list[str] = []

    def walk(cmp: filecmp.dircmp, at: Path) -> None:
        out.extend(f"only before: {at / n}" for n in cmp.left_only)
        out.extend(f"only now:    {at / n}" for n in cmp.right_only)
        _, differ, errors = filecmp.cmpfiles(cmp.left, cmp.right, cmp.common_files, shallow=False)
        out.extend(f"differs:     {at / n}" for n in [*differ, *errors])
        for name, sub in cmp.subdirs.items():
            walk(sub, at / name)

    walk(filecmp.dircmp(old, new), Path())
    return sorted(out)


def table_fingerprints(db_file: Path) -> dict[str, tuple[int, str]]:
    """Table → (row count, a hash of its rows in sorted order)."""
    db = sqlite3.connect(f"file:{db_file}?mode=ro", uri=True)
    names = [n for (n,) in db.execute(
        "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")]
    out = {}
    for name in names:
        if name in NOT_CONTENT:
            continue
        try:
            rows = sorted(repr(r) for r in db.execute(f'SELECT * FROM "{name}"'))
        except sqlite3.Error:       # a search table's internals: its content table is compared
            continue
        out[name] = (len(rows), hashlib.sha256("\n".join(rows).encode()).hexdigest())
    db.close()
    return out


def differing_tables(old: Path, new: Path) -> list[str]:
    before, now = table_fingerprints(old), table_fingerprints(new)
    return [f"{t}: {before.get(t, ('absent',))[0]} rows before, {now.get(t, ('absent',))[0]} now"
            + ("" if before.get(t, (0,))[0] != now.get(t, (0,))[0] else " (same count, different rows)")
            for t in sorted({*before, *now}) if before.get(t) != now.get(t)]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--books", action="store_true", help="Compare data/books/ only; skip the index")
    args = ap.parse_args()
    with tempfile.TemporaryDirectory(prefix="st-compare-") as tmp:
        data = Path(tmp)
        print("Ingesting the library…", flush=True)
        run_st(data, "ingest")
        problems = differing_files(DATA / "books", data / "books")
        if not args.books:
            print("Building the index…", flush=True)
            run_st(data, "index", "--no-vectors")
            problems += differing_tables(DATA / "theology.db", data / "theology.db")
    for p in problems[:60]:
        print(p)
    if len(problems) > 60:
        print(f"… and {len(problems) - 60} more")
    print("The library is unchanged." if not problems else f"{len(problems)} differences.")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
