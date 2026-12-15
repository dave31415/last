"""Excerpts for readers: a passage cut to about forty words round the sentence that best matches a
search, with the matched words marked by their offsets, so the client does the emphasis (Theo's
library search). Plain text in, plain text out: no HTML, no FTS markers.

The words of a query match the text loosely, roughly as the index's Porter stemmer does
('duty' finds 'duties', 'mortify' finds 'mortifying'); "quoted phrases" match as phrases."""

from __future__ import annotations

import re
from functools import lru_cache
from dataclasses import dataclass, field

WORDS = 40
# Words that carry no meaning in a search: left out of the keyword half of a search (they match
# nearly every passage and make it slow) and never marked in an excerpt.
STOPWORDS = frozenset("""
a about above after again against all am an and any are as at be because been before being below
between both but by can could did do does doing down during each few for from further had has
have having he her here hers herself him himself his how i if in into is it its itself just me
more most my myself no nor not now of off on once only or other our ours ourselves out over own
same she should so some such than that the their theirs them themselves then there these they
this those through to too under until up very was we were what when where which while who whom
why will with would you your yours yourself yourselves thee thou thy thine ye hath doth unto upon
shall may might must said say says does also let us
""".split())

_WORD = re.compile(r"[\w’']+", re.UNICODE)
_SENTENCE_END = re.compile(r"[.!?;:](?:[”’\"')\]]*)(?=\s)")
_CLOSING = ".,;:!?”’\"')]—-"
_QUOTES = str.maketrans({"’": "'", "‘": "'", "“": '"', "”": '"'})


@dataclass
class Query:
    words: list[str]                 # the meaningful words outside quotes, lower case
    phrases: list[list[str]] = field(default_factory=list)    # each quoted phrase, as words

    @property
    def exact(self) -> bool:
        """Quoted: a search for those words in that order, by keywords alone."""
        return bool(self.phrases)


def balanced(q: str) -> str:
    """The query with straight quotation marks, and one left open closed at the end."""
    q = q.translate(_QUOTES)
    return q + '"' if q.count('"') % 2 else q


def parse(q: str) -> Query:
    """The query's quoted phrases and its other meaningful words. A quotation mark left open
    quotes to the end."""
    q = balanced(q)
    phrases = [[w.lower() for w in _WORD.findall(p)] for p in re.findall(r'"([^"]*)"', q)]
    rest = re.sub(r'"[^"]*"', " ", q)
    words = [w.lower().strip("'") for w in _WORD.findall(rest)]
    return Query([w for w in dict.fromkeys(words) if len(w) > 1 and w not in STOPWORDS],
                 [p for p in phrases if p])


def fts(query: Query) -> str:
    """The query for FTS5: every phrase, and every other word, must appear. Built from words
    alone, so no punctuation typed into the box can be read as FTS syntax."""
    parts = ['"' + " ".join(p) + '"' for p in query.phrases] + [f'"{w}"' for w in query.words]
    return " AND ".join(parts)


def keywords(query: Query) -> str:
    """The meaningful words, for the keyword half of a hybrid search."""
    return " ".join(query.words)


@lru_cache(maxsize=65536)
def stem(w: str) -> str:
    """A rough stem, enough to match a query word to its forms in the text."""
    w = w.lower().translate(_QUOTES).strip("'")
    if w.endswith("'s"):
        w = w[:-2]
    for suffix in ("ations", "ation", "ingly", "ings", "ing", "edly", "ed", "ies", "es", "s", "ly", "y", "e"):
        if w.endswith(suffix) and len(w) - len(suffix) >= 3:
            return w[: -len(suffix)]
    return w


def plain(text: str) -> str:
    """The words alone, in lower case: to compare passages whatever their punctuation."""
    return " ".join(_WORD.findall(clean(text).lower()))


def matches(word_stem: str, stems: set[str]) -> bool:
    """Whether a word of the text (its stem) is one of the query's: the same stem, or one the
    other begins with when the shorter is long enough to mean something ('mortif', 'mortific')."""
    if word_stem in stems:
        return True
    return any(len(s) >= 5 and len(word_stem) >= 5 and (word_stem.startswith(s) or s.startswith(word_stem))
               for s in stems)


def clean(text: str) -> str:
    """Chunk text as a reader would see it: without footnote references, Markdown emphasis and
    heading marks, on one line."""
    text = re.sub(r"\[\^[^\]]*\]", "", text)
    text = re.sub(r"(?m)^\s{0,3}(?:#{1,6}|>)\s*", "", text)
    text = re.sub(r"(?<=\w)\*+(?=\w)", " ", text)          # 'be*conformed', set without spaces
    text = re.sub(r"\*+|(?<!\w)_+|_+(?!\w)", "", text)
    return " ".join(text.split())


@dataclass
class Excerpt:
    text: str
    marks: list[tuple[int, int]]     # [start, end) of each matched word or phrase in text
    anchor: str                      # a few words of the best sentence, to find it on the page


def excerpt(text: str, query: Query, words: int = WORDS) -> Excerpt:
    """About `words` words of `text` round its best-matching sentence (the one with most of the
    query's words; the first, when none matches), with the matches marked."""
    text = clean(text)
    toks = list(_WORD.finditer(text))
    if not toks:
        return Excerpt(text, [], "")
    want = {stem(w) for w in query.words}
    hits = [i for i, t in enumerate(toks) if matches(stem(t.group()), want)]
    spans = _phrase_spans(toks, query.phrases)
    sentences = _sentences(text, toks)

    def score(s: tuple[int, int]) -> int:
        a, b = s
        found = {stem(toks[i].group())[:5] for i in hits if a <= i < b}
        return 2 * sum(1 for p in spans if a <= p[0] < b) + len(found)
    best = max(sentences, key=score)            # the first of the best
    a, b = best
    lo = _start(sentences, best, spans, hits, words)
    hi = min(len(toks), lo + words)
    begin, end = toks[lo].start(), toks[hi - 1].end()
    if hi < len(toks) or end < len(text):
        end += len(text[end:]) - len(text[end:].lstrip(_CLOSING))     # keep closing punctuation
    pre = "… " if lo > 0 else ""
    post = " …" if hi < len(toks) else ""
    shift = len(pre) - begin
    marked = [(toks[i].start(), toks[i].end()) for i in hits if lo <= i < hi]
    marked += [(toks[p].start(), toks[q - 1].end()) for p, q in spans if p >= lo and q <= hi]
    marks = [(s + shift, e + shift) for s, e in _merge(marked)]
    def lettered(upto: int) -> list[str]:       # (numbers aren't words a page can be found by)
        return [t.group() for t in toks[max(a, lo):upto] if re.search(r"[^\W\d_]", t.group())]
    words_of = lettered(b)
    anchor = " ".join((words_of if len(words_of) >= 3 else lettered(hi))[:8])
    return Excerpt(pre + text[begin:end] + post, marks, anchor)


def _sentences(text: str, toks: list[re.Match]) -> list[tuple[int, int]]:
    """The text's sentences (and clauses ended by ; or :), as ranges of word positions."""
    ends = sorted({m.end() for m in _SENTENCE_END.finditer(text)})
    out: list[tuple[int, int]] = []
    start = 0
    for i, t in enumerate(toks):
        if ends and t.start() >= ends[0]:
            while ends and t.start() >= ends[0]:
                ends.pop(0)
            if i > start:
                out.append((start, i))
            start = i
    out.append((start, len(toks)))
    return out


def _start(sentences: list[tuple[int, int]], best: tuple[int, int], spans: list[tuple[int, int]],
           hits: list[int], words: int) -> int:
    """The word an excerpt of `words` words round the best sentence starts at."""
    a, b = best
    if b - a >= words:                          # a long sentence: round its first match
        first = next((p[0] for p in spans if a <= p[0] < b), None)
        first = first if first is not None else next((i for i in hits if a <= i < b), a)
        return max(a, first - words // 3)
    lo, hi = a, min(sentences[-1][1], a + words)    # from its start, with the sentences before it
    for s, _ in reversed([s for s in sentences if s[1] <= a]):  # that fit when it ends the text
        if hi - s >= words:
            break
        lo = s
    return lo


def _phrase_spans(toks: list[re.Match], phrases: list[list[str]]) -> list[tuple[int, int]]:
    """Where each phrase occurs, as ranges of word positions (case and stems ignored)."""
    stems = [stem(t.group()) for t in toks]
    out = []
    for p in phrases:
        want = [stem(w) for w in p]
        n = len(want)
        out += [(i, i + n) for i in range(len(stems) - n + 1) if stems[i:i + n] == want]
    return sorted(out)


def _merge(spans: list[tuple[int, int]]) -> list[tuple[int, int]]:
    out: list[tuple[int, int]] = []
    for s, e in sorted(spans):
        if out and s <= out[-1][1]:
            out[-1] = (out[-1][0], max(out[-1][1], e))
        else:
            out.append((s, e))
    return out
