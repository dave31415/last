"""Download the source texts listed in catalog.yaml into texts/, verifying checksums.

Nothing in texts/ is kept in git: this module rebuilds it from the original sites.
Files marked `user_supplied` can't be downloaded and must be copied in by hand.
A file whose entry has `was:` (its previous name) is moved there from the old name when the
checksum matches, so renaming files in the catalog never needs a new download.
"""

from __future__ import annotations

import hashlib
import io
import time
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

from st import catalog
from st.paths import ROOT

UA = {"User-Agent": "Mozilla/5.0 (st fetch; personal study library)"}


def _sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _get(url: str) -> bytes:
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=120) as r:
        return r.read()


def migrate(root: Path = ROOT) -> list[str]:
    """Move files from their previous names (`was:`) to their catalog paths."""
    report = []
    texts = root / "texts"
    for f in catalog.all_files():
        if not f.was:
            continue
        new, old = texts / f.path, texts / f.was
        if new.exists() or not old.exists():
            continue
        if f.sha256 and _sha(old.read_bytes()) != f.sha256:
            report.append(f"changed   {f.was}: not renamed to {f.path} (differs from the recorded version)")
            continue
        new.parent.mkdir(parents=True, exist_ok=True)
        old.rename(new)
        report.append(f"renamed   {f.was} -> {f.path}")
        try:                                   # drop folders the rename emptied
            for d in (old.parent, old.parent.parent):
                if d != texts and not any(d.iterdir()):
                    d.rmdir()
        except OSError:
            pass
    return report


def _download(f, zips: dict[str, bytes]) -> bytes:
    """One file's bytes: the URL itself, or one member of a zip (each zip fetched once)."""
    if not f.zip_member:
        return _get(f.url)
    if f.url not in zips:
        zips[f.url] = _get(f.url)
    with zipfile.ZipFile(io.BytesIO(zips[f.url])) as z:
        return z.read(f.zip_member)


def _fetch_file(f, dest: Path, zips: dict[str, bytes]) -> str:
    """Download one file to dest. Returns its line for the report."""
    try:
        data = _download(f, zips)
    except Exception as e:                       # keep going; report at the end
        return f"FAILED    {f.path}: {e}"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_bytes(data)
    ok = not f.sha256 or _sha(data) == f.sha256
    return (f"{'fetched ' if ok else 'fetched*'}  {f.path}"
            + ("" if ok else "  (* upstream file has changed since catalog.yaml was written)"))


def fetch(force: bool = False, root: Path = ROOT) -> list[str]:
    report = migrate(root)
    texts = root / "texts"
    files = catalog.all_files()
    zips: dict[str, bytes] = {}
    missing_supplied = []
    for f in files:
        dest = texts / f.path
        if dest.exists() and not force:
            if f.sha256 and _sha(dest.read_bytes()) != f.sha256:
                report.append(f"changed   {f.path} (differs from the recorded version)")
        elif f.user_supplied or not f.url:
            missing_supplied.append(f)
        else:
            report.append(_fetch_file(f, dest, zips))
    for f in missing_supplied:
        lic = next((e.licence.get("terms") for e in [*catalog.entries().values(), *catalog.bibles()]
                    if f in e.files), "")
        report.append(f"MISSING   {f.path}: user-supplied ({lic}). Copy your own file here.")
    n_coll = 0
    for _, c in catalog.collections():
        n_coll += len(c["files"])
        report += _fetch_collection(c, force, texts)
    if not report:
        report.append(f"All {len(files) + n_coll} source files present and unchanged.")
    return report


def _fetch_collection(c: dict, force: bool, texts: Path) -> list[str]:
    """One directory of files from one site (e.g. a sermon per PDF), politely spaced."""
    report: list[str] = []
    d = texts / c["dir"]
    changed = fetched = failed = 0
    first = True
    for name, sha in c["files"].items():
        dest = d / name
        if dest.exists() and not force:
            if _sha(dest.read_bytes()) != sha:
                changed += 1
                report.append(f"changed   {c['dir']}/{name} (differs from the recorded version)")
            continue
        if not first:
            time.sleep(float(c.get("delay", 1.0)))
        first = False
        try:
            data = _get(c["base_url"] + urllib.parse.quote(name))
        except Exception as e:
            failed += 1
            report.append(f"FAILED    {c['dir']}/{name}: {e}")
            continue
        d.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
        fetched += 1
        if _sha(data) != sha:
            changed += 1
            report.append(f"fetched*  {c['dir']}/{name}  (* upstream file has changed since it was listed)")
    if fetched or changed or failed:
        report.append(f"collection {c['dir']}: {fetched} fetched, {changed} changed, {failed} failed, "
                      f"{len(c['files'])} in all")
    return report
