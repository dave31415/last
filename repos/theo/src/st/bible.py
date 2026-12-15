"""Bible references (parsing, book names) and the public-domain Bibles in texts/bibles/.

Sources and licences: texts/bibles/README.md. The verses are loaded into data/theology.db
by `st index`, as the tables `verses` and `verses_fts`; reading them back is st.index.scripture
and st.index.query.
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

from st import catalog


# id, file (under texts/bibles/), label, note — files, labels and notes come from catalog.yaml
_ORDER = ["kjv", "asv", "bsb", "svv", "tr", "wlc", "rv", "geneva", "web", "sblgnt", "lxx", "lxx_en"]


@lru_cache(maxsize=1)
def versions() -> list[tuple[str, str, str | None, str | None]]:
    """The Bibles, in display order: (id, file under the texts folder, label, note)."""
    out = []
    for vid in _ORDER:
        e = catalog.bible(vid)
        out.append((vid, catalog.bible_file(vid), e.label, e.note))
    return out


LXX = {"lxx", "lxx_en"}

# USFM book codes (eBible), in the same canonical order as BOOKS
USFM = ["GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI", "1CH", "2CH", "EZR",
        "NEH", "EST", "JOB", "PSA", "PRO", "ECC", "SNG", "ISA", "JER", "LAM", "EZK", "DAN", "HOS", "JOL", "AMO",
        "OBA", "JON", "MIC", "NAM", "HAB", "ZEP", "HAG", "ZEC", "MAL", "MAT", "MRK", "LUK", "JHN", "ACT", "ROM",
        "1CO", "2CO", "GAL", "EPH", "PHP", "COL", "1TH", "2TH", "1TI", "2TI", "TIT", "PHM", "HEB", "JAS", "1PE",
        "2PE", "1JN", "2JN", "3JN", "JUD", "REV"]
# variant codes some eBible files use
USFM_ALIAS = {"EZE": "EZK", "JOE": "JOL", "NAH": "NAM", "SOL": "SNG", "JOH": "JHN", "MAR": "MRK", "JAM": "JAS",
              "PHI": "PHP", "1JO": "1JN", "2JO": "2JN", "3JO": "3JN"}
DEFAULT = ["kjv", "asv", "bsb"]

# canonical order and the abbreviations the authors use
BOOKS: list[tuple[str, list[str]]] = [
    ("Genesis", ["gen", "gn", "ge"]), ("Exodus", ["ex", "exod", "exo"]), ("Leviticus", ["lev", "lv"]),
    ("Numbers", ["num", "numb", "nu", "nm"]), ("Deuteronomy", ["deut", "dt", "deu"]),
    ("Joshua", ["josh", "jos"]), ("Judges", ["judg", "jdg", "jud"]), ("Ruth", ["ru", "rth"]),
    ("I Samuel", ["1 sam", "1 sa", "1 samuel"]), ("II Samuel", ["2 sam", "2 sa", "2 samuel"]),
    ("I Kings", ["1 kings", "1 kgs", "1 ki"]), ("II Kings", ["2 kings", "2 kgs", "2 ki"]),
    ("I Chronicles", ["1 chron", "1 chr", "1 ch"]), ("II Chronicles", ["2 chron", "2 chr", "2 ch"]),
    ("Ezra", ["ezr"]), ("Nehemiah", ["neh"]), ("Esther", ["esth", "est"]), ("Job", ["jb"]),
    ("Psalms", ["ps", "psa", "psalm", "pss"]), ("Proverbs", ["prov", "pr", "prv"]),
    ("Ecclesiastes", ["eccl", "eccles", "ecc", "qoh"]),
    ("Song of Solomon", ["song", "song of songs", "cant", "canticles", "sol", "ss"]),
    ("Isaiah", ["isa", "is"]), ("Jeremiah", ["jer", "je"]), ("Lamentations", ["lam"]),
    ("Ezekiel", ["ezek", "eze", "ezk"]), ("Daniel", ["dan", "dn"]), ("Hosea", ["hos"]),
    ("Joel", ["jl"]), ("Amos", ["am"]), ("Obadiah", ["obad", "ob"]), ("Jonah", ["jon"]),
    ("Micah", ["mic"]), ("Nahum", ["nah"]), ("Habakkuk", ["hab"]), ("Zephaniah", ["zeph", "zep"]),
    ("Haggai", ["hag"]), ("Zechariah", ["zech", "zec"]), ("Malachi", ["mal"]),
    ("Matthew", ["matt", "mt", "mat"]), ("Mark", ["mk", "mar", "mrk"]), ("Luke", ["lk", "luk"]),
    ("John", ["jn", "jno", "joh"]), ("Acts", ["ac", "act"]), ("Romans", ["rom", "ro", "rm"]),
    ("I Corinthians", ["1 cor", "1 co"]), ("II Corinthians", ["2 cor", "2 co"]),
    ("Galatians", ["gal", "ga"]), ("Ephesians", ["eph", "ephes"]), ("Philippians", ["phil", "php"]),
    ("Colossians", ["col"]), ("I Thessalonians", ["1 thess", "1 thes", "1 th"]),
    ("II Thessalonians", ["2 thess", "2 thes", "2 th"]), ("I Timothy", ["1 tim", "1 ti"]),
    ("II Timothy", ["2 tim", "2 ti"]), ("Titus", ["tit"]), ("Philemon", ["philem", "phm", "philemon"]),
    ("Hebrews", ["heb"]), ("James", ["jas", "jam", "jms"]), ("I Peter", ["1 pet", "1 pe", "1 pt"]),
    ("II Peter", ["2 pet", "2 pe", "2 pt"]), ("I John", ["1 john", "1 jn", "1 jno"]),
    ("II John", ["2 john", "2 jn"]), ("III John", ["3 john", "3 jn"]), ("Jude", ["jud"]),
    ("Revelation of John", ["rev", "revelation", "apoc", "re"]),
]
# short display names: "1 Corinthians", "Revelation"
DISPLAY = {name: re.sub(r"^(I{1,3}) ", lambda m: f"{len(m.group(1))} ", name).replace(" of John", "")
           for name, _ in BOOKS}
DISPLAY["Psalms"] = "Psalm"


def _key(s: str) -> str:
    s = s.lower().replace(".", " ")
    s = re.sub(r"^(iii|ii|i|first|second|third|1st|2nd|3rd)\s+",
               lambda m: {"i": "1", "ii": "2", "iii": "3", "first": "1", "second": "2", "third": "3",
                          "1st": "1", "2nd": "2", "3rd": "3"}[m.group(1)] + " ", s)
    s = re.sub(r"^([123])(?=[a-z])", r"\1 ", s)          # "1cor" → "1 cor"
    return " ".join(s.split())


def _aliases() -> dict[str, str]:
    """Every name and abbreviation of a book, normalized → the book."""
    out = {_key(a): name for name, abbrs in BOOKS for a in [name, DISPLAY[name], *abbrs]}
    out["jud"] = "Judges"       # ambiguous with Jude; "Jude" itself still resolves to Jude
    return out


_ALIASES = _aliases()


def book_names() -> dict[str, list[str]]:
    """Every way a book may be written in a reference, normalized ("1 cor", "romans"):
    {"aliases": names and abbreviations, "full": full names only}."""
    full = {k for name, _ in BOOKS for k in (name.lower(), DISPLAY[name].lower())}
    return {"aliases": sorted(_ALIASES), "full": sorted(full)}


def book_name(s: str) -> str | None:
    k = _key(s)
    if k in _ALIASES:
        return _ALIASES[k]
    # unique prefix, e.g. "Philipp", "Deuteron"
    hits = {v for a, v in _ALIASES.items() if a.startswith(k) and len(k) >= 3}
    return hits.pop() if len(hits) == 1 else None


@dataclass
class Ref:
    book: str
    ch1: int
    v1: int | None
    ch2: int
    v2: int | None

    def __str__(self) -> str:
        b = DISPLAY[self.book]
        if self.v1 is None:
            return f"{b} {self.ch1}" + (f"–{self.ch2}" if self.ch2 != self.ch1 else "")
        if self.ch2 != self.ch1:
            return f"{b} {self.ch1}:{self.v1}–{self.ch2}:{self.v2}"
        return f"{b} {self.ch1}:{self.v1}" + (f"–{self.v2}" if self.v2 != self.v1 else "")


REF = re.compile(r"""^\s*(?P<book>(?:[123]|i{1,3})?\s*\.?\s*[A-Za-z][A-Za-z .]*?)\s*\.?\s*
                     (?P<rest>\d.*)$""", re.X | re.I)


NEW_BOOK = re.compile(r"^(?:[123]|i{1,3})?\s*\.?\s*[A-Za-z]{2}", re.I)    # '1 Cor. 6:17', 'Gal 2:20'


def _piece(piece: str, book: str, ch: int | None, after_verse: bool, ref: str) -> tuple[Ref, int | None]:
    """One piece of a reference ('5:12-21', '23', '18') in `book`, after chapter `ch`. after_verse:
    the piece before it named a verse. Returns the Ref and the chapter that later pieces are in."""
    piece = piece.replace(".", ":").rstrip("ab")   # "23.1" → "23:1"; "5a" → "5"
    mm = re.fullmatch(r"(\d+)(?::(\d+))?(?:\s*-\s*(\d+)(?::(\d+))?)?(?:\s*ff?:?)?", piece)
    if not mm:
        raise ValueError(f"Can't read {piece!r} in {ref!r}")
    a = int(mm.group(1))
    b, c, d = (int(x) if x else None for x in mm.groups()[1:])
    if b is None and ch is not None and ":" not in piece and after_verse:
        # "John 3:16, 18" → verse 18 of chapter 3; "3:16-18, 20-22" likewise
        return Ref(book, ch, a, ch, c or a), ch
    if b is None:                 # whole chapter(s): "Ps 23", "Isa 52-53"
        return Ref(book, a, None, c or a, None), c or a
    if c is not None and d is not None:             # "1:1-2:3"
        return Ref(book, a, b, c, d), c
    return Ref(book, a, b, a, c or b), a           # "5:12" or "5:12-21"


def parse(ref: str) -> list[Ref]:
    """'Rom. 5:12-21', '1 Cor 13', 'John 3:16, 18; 4:24', 'Gen 1:1-2:3', 'Ps. 23.1', and lists that
    change book: 'John 15:5; 1 Cor. 6:17; Gal. 2:20'."""
    m = REF.match(ref)
    if not m:
        raise ValueError(f"Not a Bible reference: {ref!r}")
    book = book_name(m.group("book"))
    if not book:
        raise ValueError(f"Unknown book: {m.group('book')!r}")
    out: list[Ref] = []
    ch = None
    for piece in re.split(r"\s*[;,]\s*", m.group("rest").replace("–", "-").replace("—", "-")):
        if not piece:
            continue
        if NEW_BOOK.match(piece) and not re.fullmatch(r"ff?\.?", piece, re.I):
            out += parse(piece)           # another book: '…; 1 Cor. 6:17'
            book, ch = out[-1].book, out[-1].ch2       # and what follows is in it
            continue
        r, ch = _piece(piece, book, ch, bool(out) and out[-1].v1 is not None, ref)
        out.append(r)
    return out


# Forgiving lookup for a reference typed into the reader (resolve): spelling and spacing are
# repaired here, never in parse(), which also decides what in an answer is linked as Scripture.
def _full_names() -> dict[str, str]:
    """Each book's full names, normalized → the book."""
    out = {_key(a): name for name, _ in BOOKS for a in (name, DISPLAY[name])}
    out[_key("Revelation")] = "Revelation of John"
    out[_key("Song of Songs")] = "Song of Solomon"
    return out


_FULL = _full_names()
ONE_CHAPTER = {"Obadiah", "Philemon", "II John", "III John", "Jude"}
_TYPED = re.compile(r"^\s*((?:[123]\s*)?[a-z][a-z .']*?)\s*(\d.*)?$", re.I)


def _edits(a: str, b: str) -> int:
    """Edit distance, counting two swapped letters as one edit ("jhon" -> "john")."""
    d = [[i + j if i * j == 0 else 0 for j in range(len(b) + 1)] for i in range(len(a) + 1)]
    for i in range(1, len(a) + 1):
        for j in range(1, len(b) + 1):
            d[i][j] = min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] != b[j - 1]))
            if i > 1 and j > 1 and a[i - 1] == b[j - 2] and a[i - 2] == b[j - 1]:
                d[i][j] = min(d[i][j], d[i - 2][j - 2] + 1)
    return d[-1][-1]


def guess_book(s: str) -> str | None:
    """The book a misspelled name most likely means ("joihn", "mathew", "philipians",
    "revelations"): the closest full name within a few edits (more for longer names), then the
    closest abbreviation one edit away. None when nothing is close or two books tie."""
    k = _key(s)
    if len(k) < 3:
        return None
    for names, most in ((_FULL, 1 if len(k) <= 5 else 2 if len(k) <= 9 else 3), (_ALIASES, 1)):
        best: dict[str, int] = {}
        for a, book in names.items():
            if abs(len(a) - len(k)) <= most and (n := _edits(k, a)) <= most:
                best[book] = min(n, best.get(book, n))
        if best:
            low = min(best.values())
            hits = [b for b, n in best.items() if n == low]
            return hits[0] if len(hits) == 1 else None
    return None


def _tidy(rest: str) -> str:
    """'3 16' -> '3:16'; 'chapter 3 verse 16', '3v16', '3 vs 16' -> '3:16'. A dash is left alone:
    'John 3-16' is chapters 3 to 16, as in 'Gen 1-3'."""
    r = re.sub(r"\b(?:chapter|chap|ch)\b\.?", " ", rest, flags=re.I)
    r = re.sub(r"\s*(?<![a-z])(?:verses?|vv?|vs|ver)\.?\s*(?=\d)", ":", r, flags=re.I)
    r = re.sub(r"\s*:\s*", ":", r.strip())
    return re.sub(r"^(\d+)\s+(\d+)", r"\1:\2", r)


def _verses_of_one_chapter(refs: list[Ref]) -> list[Ref]:
    """'Jude 3' is verse 3 of Jude's only chapter, not chapter 3."""
    return [Ref(r.book, 1, r.ch1, 1, r.ch2) if r.book in ONE_CHAPTER and r.v1 is None and r.ch2 > 1 else r
            for r in refs]


def resolve(text: str) -> tuple[str, bool] | None:
    """A reference typed into the reader, read forgivingly: (the reference, whether the book name
    was a guess). 'john 3 16', 'jn 3v16', 'joihn 3 16', 'first corinthians 13 4', and a book alone
    ('romans': its first chapter). None if it can't be read as a reference."""
    s = " ".join(text.strip().rstrip(".;,").split())
    s = re.sub(r"\s+\b(?:chapter|chap)\b\.?\s*", " ", s, flags=re.I)     # 'John chapter 3'
    if not s:
        return None
    try:
        return "; ".join(map(str, _verses_of_one_chapter(parse(s)))), False
    except ValueError:
        pass
    m = _TYPED.match(s)
    if not m:
        return None
    named = m.group(1).strip()
    book = book_name(named)
    guessed = book is None
    book = book or guess_book(named)
    if not book:
        return None
    try:
        refs = _verses_of_one_chapter(parse(f"{DISPLAY[book]} {_tidy(m.group(2) or '1')}"))
    except ValueError:
        return None
    return "; ".join(map(str, refs)), guessed


def _vpl_rows(vid: str, path: Path):
    order = {code: i for i, code in enumerate(USFM, 1)}
    names = [name for name, _ in BOOKS]
    line = re.compile(r"^(\w{3}) (\d+):(\d+) (.*)$")
    for raw in path.read_text(encoding="utf-8-sig").splitlines():
        m = line.match(raw)
        if not m:
            continue
        code = USFM_ALIAS.get(m.group(1), m.group(1))
        if code not in order:                  # deuterocanonical books
            continue
        text = " ".join(re.sub(r"[\u2e00-\u2e0f\u27e6\u27e7]", "", m.group(4)).split())   # apparatus sigla
        if text:
            i = order[code]
            yield vid, i, names[i - 1], int(m.group(2)), int(m.group(3)), text


def lxx_psalm(ch: int, v: int | None = None) -> int:
    """English (Hebrew) Psalm number → Septuagint number. Ps 9–10 and 114–115 are joined in the
    LXX; 116 and 147 are split."""
    if ch <= 8 or ch >= 148:
        return ch
    if ch in (9, 10):
        return 9
    if ch in (114, 115):
        return 113
    if ch == 116:
        return 114 if (v or 1) <= 9 else 115
    if ch == 147:
        return 146 if (v or 1) <= 11 else 147
    return ch - 1


def load(texts: Path, version: str) -> dict:
    file = next(f for v, f, _, _ in versions() if v == version)
    return json.loads((texts / file).read_text(encoding="utf-8"))


def verse_rows(texts: Path):
    """(version, book_ord, book, chapter, verse, text) for every verse of every version, read from
    the texts folder."""
    order = {name: i for i, (name, _) in enumerate(BOOKS, 1)}
    for vid, file, _, _ in versions():
        if not (texts / file).exists():
            continue
        if file.endswith(".txt"):
            yield from _vpl_rows(vid, texts / file)
            continue
        for b in load(texts, vid)["books"]:
            if b["name"] not in order:     # apocrypha in the Statenvertaling
                continue
            for c in b["chapters"]:
                for v in c["verses"]:
                    text = " ".join(v["text"].split())
                    if text:
                        yield vid, order[b["name"]], b["name"], c["chapter"], v["verse"], text
