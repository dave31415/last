"""Which country an address is in, so that signing in and signing up can be kept to the US
(theo.routes.auth).

The answers come from DB-IP's free country database (https://db-ip.com, CC BY 4.0: credit it where
they are shown), one file in Theo's data folder, so no reader's address is sent to anyone.
`theo countries` downloads it, and deploy/countries.cron does so each month. Without the file
nothing is refused; the admin page says so."""

from __future__ import annotations

import csv
import gzip
import ipaddress
import logging
import os
import socket
from array import array
from bisect import bisect_right
from dataclasses import dataclass, field
from datetime import date, timedelta
from pathlib import Path

import httpx

log = logging.getLogger("theo.countries")

FILE = "dbip-country-lite.csv.gz"
URL = "https://download.db-ip.com/free/dbip-country-lite-{month}.csv.gz"
HOME = frozenset({"US", "PR", "GU", "VI", "AS", "MP"})       # the United States and its territories
UNKNOWN = "ZZ"                                               # DB-IP's code for an address in no country
FEWEST = 100_000                                             # ranges; a real file has about 700,000


@dataclass
class Ranges:
    """Where each range of addresses starts, in order, and its country. An IPv6 address is known
    by its first 64 bits: a network is never smaller."""
    v4: array = field(default_factory=lambda: array("Q"))
    v4_codes: list[str] = field(default_factory=list)
    v6: array = field(default_factory=lambda: array("Q"))
    v6_codes: list[str] = field(default_factory=list)

    def find(self, address: str) -> str:
        """The country's two-letter code, or "" if it isn't known (a private address, say)."""
        try:
            ip = ipaddress.ip_address(address)
        except ValueError:
            return ""
        if isinstance(ip, ipaddress.IPv6Address) and ip.ipv4_mapped:
            ip = ip.ipv4_mapped
        if not ip.is_global:
            return ""
        starts, codes, n = (self.v4, self.v4_codes, int(ip)) if ip.version == 4 \
            else (self.v6, self.v6_codes, int(ip) >> 64)
        at = bisect_right(starts, n) - 1
        return codes[at] if at >= 0 and codes[at] != UNKNOWN else ""


def read(path: Path) -> Ranges:
    """The file's ranges: lines of first address, last address, country, in order, with no gaps."""
    r = Ranges()
    known: dict[str, str] = {}
    with gzip.open(path, "rt", encoding="ascii", newline="") as f:
        for first, _, code in csv.reader(f):
            code = known.setdefault(code, code)              # one string per country, not per line
            if ":" in first:
                r.v6.append(int.from_bytes(socket.inet_pton(socket.AF_INET6, first)[:8]))
                r.v6_codes.append(code)
            else:
                r.v4.append(int.from_bytes(socket.inet_pton(socket.AF_INET, first)))
                r.v4_codes.append(code)
    return r


class Countries:
    """The database as a running Theo uses it: read when first needed, and again when a newer file
    has been downloaded."""

    def __init__(self) -> None:
        self._read: dict[Path, tuple[float, Ranges]] = {}

    def of(self, data_dir: Path, address: str) -> str:
        """The country an address is in (US, BE…), or "" if that isn't known."""
        path = data_dir / FILE
        try:
            stamp = path.stat().st_mtime
        except FileNotFoundError:
            return ""
        kept = self._read.get(path)
        if not kept or kept[0] != stamp:
            try:
                ranges = read(path)
            except (OSError, EOFError, ValueError):
                log.exception("can't read %s: countries aren't checked", path)
                ranges = Ranges()
            kept = self._read[path] = (stamp, ranges)
        return kept[1].find(address)

    def abroad(self, data_dir: Path, address: str) -> bool:
        """Known to be outside the US. An address whose country isn't known is not."""
        code = self.of(data_dir, address)
        return bool(code) and code not in HOME


def updated(data_dir: Path) -> str | None:
    """The day the database was downloaded, or None: there is none, and no country is checked."""
    path = data_dir / FILE
    return date.fromtimestamp(path.stat().st_mtime).isoformat() if path.exists() else None


def fetch(data_dir: Path, today: date | None = None) -> tuple[str, int]:
    """Download this month's database (last month's, if this one isn't out yet) and put it in place
    of the old one once it has been read through. Returns its month and how many ranges it has."""
    today = today or date.today()
    months = [f"{d:%Y-%m}" for d in (today, today.replace(day=1) - timedelta(days=1))]
    path, new = data_dir / FILE, data_dir / (FILE + ".tmp")
    for month in months:
        r = httpx.get(URL.format(month=month), follow_redirects=True, timeout=60)
        if r.status_code == 404:
            continue
        r.raise_for_status()
        try:
            new.write_bytes(r.content)
            ranges = read(new)
            count = len(ranges.v4) + len(ranges.v6)
            if count < FEWEST:
                raise ValueError(f"only {count} ranges in the {month} file: kept the old one")
            os.replace(new, path)
        finally:
            new.unlink(missing_ok=True)
        return month, count
    raise FileNotFoundError(f"DB-IP has no country database for {' or '.join(months)}")
