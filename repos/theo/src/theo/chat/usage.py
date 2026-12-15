"""Learning what context the agent actually uses ("learning from regret").

Every answer is logged to data/usage.db: each command the agent ran, each chunk the `st` tools
delivered, and behavioural signals of use, namely cited (`st sources`) and quoted word for word
in the answer. Repeat searches and reads ("faults") are derived from the logged commands. These
behavioural signals are the primary ones (see docs/Adaptive_Context_Management_Proposal_v2.pdf
§5: what the agent does over what it says).

Optional experiment (usage.REPORT = True): at the end of each answer the agent also adds a hidden
block naming the passages it relied on:

    <theo-usage>{"used": [{"id": "wcf.7.2", "as": "cited"}, ...], "wish": "..."}</theo-usage>

It costs only a few output tokens, but self-reports can be unfaithful and the instruction might
change the answers, so it's off by default and checked against the behavioural signals. Theo
strips the block from what the reader sees (and the save-conversation hook strips it from the
.md file).
"""

from __future__ import annotations


import json
import re
from dataclasses import dataclass, field
from datetime import datetime, timezone

from st.errors import NotReady
from st.index.database import IndexDb
from st.index import query as Q

from theo.store import UsageDb


TAG = "theo-usage"
ROLES = ("quoted", "cited", "informed", "navigated")

# The in-band self-report is an optional experiment, off; turn it on here to try it.
REPORT = False


def report_enabled() -> bool:
    return REPORT


INSTRUCTION = f"""# Usage report (hidden from the reader)

At the very end of every answer for which you ran `st` commands, after everything else
(including Sources and Beyond your library), add one line:

<{TAG}>{{"used": [{{"id": "<node id>", "as": "<role>"}}, ...], "wish": "<optional>"}}</{TAG}>

- `used`: every node ID, as `st` printed it during this answer, whose text you relied on. Roles:
  `quoted` (you quoted its words), `cited` (you cited it without quoting), `informed` (it shaped
  the answer but isn't cited), `navigated` (a search hit or outline entry that led you to what
  you used). Leave out everything else; anything not listed counts as unused.
- `wish`: optionally, a few words on what you looked for and didn't find.

The reader never sees this line. Don't mention it, and leave it out when you ran no `st` command."""

BLOCK = re.compile(rf"\s*<{TAG}>(.*?)</{TAG}>\s*", re.S)
NODE = r"[a-z]\w*(?:\.[\w-]+)+"
HIT = re.compile(rf"^\s*- `({NODE})`", re.M)
READ_CMD = re.compile(rf"\bst\s+read\s+({NODE}|[a-z]\w*)")
SOURCES_CMD = re.compile(r"\bst\s+sources\s+((?:[a-z]\w*(?:\.[\w-]+)*\s*)+)")
ST_SUB = re.compile(r"\bst\s+([a-z][a-z-]*)")
QUOTE = re.compile(r"[\"“]([^\"”]{30,400})[\"”]")


# ---------------------------------------------------------------- the block in the answer

class StreamFilter:
    """Passes streamed text through until the usage block starts, then holds the rest back.
    A partial `<theo-usage` at the end of a piece is held until the next piece decides it."""

    OPEN = f"<{TAG}>"

    def __init__(self) -> None:
        self.held = ""
        self.hiding = False

    def feed(self, text: str) -> str:
        if self.hiding:
            return ""
        buf = self.held + text
        i = buf.find(self.OPEN)
        if i >= 0:
            self.hiding, self.held = True, ""
            return buf[:i].rstrip()
        # keep back any tail that could be the start of the tag
        for k in range(min(len(self.OPEN) - 1, len(buf)), 0, -1):
            if self.OPEN.startswith(buf[-k:]):
                self.held = buf[-k:]
                return buf[:-k]
        self.held = ""
        return buf

    def flush(self) -> str:
        """Whatever was held back and turned out not to be the tag."""
        out, self.held = ("" if self.hiding else self.held), ""
        return out

    def reset(self) -> None:
        self.held, self.hiding = "", False


def split_report(answer: str) -> tuple[str, dict | None]:
    """The answer without the block, and the parsed report (None if absent or malformed)."""
    m = None
    for m in BLOCK.finditer(answer):
        pass
    clean = BLOCK.sub("\n", answer).strip()
    if not m:
        return clean, None
    try:
        report = json.loads(m.group(1))
    except ValueError:
        return clean, {"malformed": m.group(1)[:500]}
    if not isinstance(report, dict):
        return clean, {"malformed": m.group(1)[:500]}
    return clean, report


# ---------------------------------------------------------------- what was delivered

@dataclass
class Chunk:
    node_id: str
    kind: str          # the st subcommand: search, find, toc, read, topic, ...
    call: int          # which tool call in this answer
    rank: int          # position in that call's output (0 for a read)
    chars: int
    text: str = field(default="", repr=False)


# Each st listing prints its entries as "- `id` ...", in its own format:
#   search, topic:  - `id` (Level, 1,234w) — cite
#   find:           - `id` — cite                 (then an indented "> paragraph")
#   toc:            - `id` Heading (1,234w ...)
ENTRY_KIND = [
    (re.compile(rf"^\s*- `{NODE}` \([^)]*\d[\d,]*w\) — "), "search"),
    (re.compile(rf"^\s*- `{NODE}` — "), "find"),
    (re.compile(rf"^\s*- `{NODE}` "), "toc"),
]
READ_HEAD = re.compile(r"^# .*\nCite as: ", re.M)


def _entry_kind(line: str) -> str:
    return next((k for rx, k in ENTRY_KIND if rx.match(line)), "listing")


def delivered(calls: list[tuple[str, str]]) -> list[Chunk]:
    """Chunks the st tools put into the context during one answer, from (command, output)
    pairs. A listing entry is its "- `id`" line plus the indented lines under it; each read is
    the text from its "# heading / Cite as:" lines to the next read or entry."""
    out: list[Chunk] = []
    for i, (cmd, result) in enumerate(calls):
        if not ST_SUB.search(cmd):
            continue
        lines = result.split("\n")
        rank, n = 0, 0
        while n < len(lines):
            hit = HIT.match(lines[n])
            if hit:
                j = n + 1
                while j < len(lines) and lines[j].startswith((" ", "\t")) and not HIT.match(lines[j]):
                    j += 1
                block = "\n".join(lines[n:j])
                rank += 1
                out.append(Chunk(hit.group(1), _entry_kind(lines[n]), i, rank, len(block), block))
                n = j
            else:
                n += 1
        reads = READ_CMD.findall(cmd)
        if not reads:
            continue
        heads = [m.start() for m in READ_HEAD.finditer(result)]
        if len(heads) == len(reads):              # one "# … / Cite as:" header per read, in order
            for nid, a, b in zip(reads, heads, heads[1:] + [len(result)]):
                seg = result[a:b]
                cut = HIT.search(seg)             # a listing printed after this read isn't part of it
                seg = seg[:cut.start()] if cut and READ_HEAD.search(seg[cut.start():]) is None else seg
                out.append(Chunk(nid, "read", i, 0, len(seg), seg))
        else:                                     # can't tell them apart: share the output
            for nid in reads:
                out.append(Chunk(nid, "read", i, 0, len(result) // len(reads), result))
    return out


def cited(commands: list[str]) -> set[str]:
    return {nid for c in commands for m in SOURCES_CMD.finditer(c) for nid in m.group(1).split()}


def quoted_in(answer: str, text: str) -> int:
    """How many of the answer's quotations (30+ characters) appear word for word in text."""
    norm = lambda s: re.sub(r"\s+", " ", s.replace("’", "'").replace("‘", "'")).strip().lower()
    body = norm(text)
    return sum(1 for q in QUOTE.findall(answer) if norm(q).strip(" .,;:…") and norm(q).strip(" .,;:…") in body)


# ---------------------------------------------------------------- the log

def related(a: str, b: str) -> bool:
    return a == b or a.startswith(b + ".") or b.startswith(a + ".")


def forget(usage: UsageDb, conversation: str) -> int:
    """Remove a deleted conversation's answers and what they read (theo.chat.forget). Returns how many."""
    if not usage.path.exists():
        return 0
    with usage.connect() as db:
        answers_of = "SELECT id FROM answers WHERE conversation=?"
        ids = [r[0] for r in db.execute(answers_of, (conversation,))]
        for table, col in (("calls", "answer_id"), ("chunks", "answer_id"), ("answers", "id")):
            delete_theirs = f"DELETE FROM {table} WHERE {col}=?"
            db.executemany(delete_theirs, [(i,) for i in ids])
    return len(ids)


def record(usage: UsageDb, *, conversation: str | None, question: str, prefs: dict | None, cost: float | None,
           answer: str, report: dict | None, calls: list[tuple[str, str]], commands: list[str]) -> int:
    """Log one answer and its delivered chunks. Returns the answer's row id."""
    chunks = delivered(calls)
    used = {}
    if report and isinstance(report.get("used"), list):
        for u in report["used"]:
            if isinstance(u, dict) and isinstance(u.get("id"), str):
                used[u["id"]] = u.get("as") if u.get("as") in ROLES else "informed"
    cites = cited(commands)
    ok = int(bool(report and "malformed" not in report))
    with usage.connect() as db:
        insert_answers = ("INSERT INTO answers (at, conversation, question, prefs, cost_usd, report, wish, report_ok, "
                          "answer_chars, report_asked) VALUES (?,?,?,?,?,?,?,?,?,?)")
        cur = db.execute(
            insert_answers, (datetime.now(timezone.utc).isoformat(timespec="seconds"), conversation, question,
             json.dumps(prefs) if prefs else None, cost, json.dumps(report) if report else None,
             (report or {}).get("wish") if ok else None, ok, len(answer), int(report_enabled())))
        aid = cur.lastrowid
        insert_calls = "INSERT INTO calls VALUES (?,?,?,?)"
        db.executemany(insert_calls, [(aid, i, cmd, len(out)) for i, (cmd, out) in enumerate(calls)])
        insert_chunks = "INSERT INTO chunks VALUES (?,?,?,?,?,?,?,?,?,?)"
        db.executemany(insert_chunks, [(aid, c.node_id, c.node_id.split(".")[0], c.kind, c.call, c.rank, c.chars,
              used.get(c.node_id) or next((r for n, r in used.items() if c.kind == "read" and related(n, c.node_id)), None),
              int(any(related(c.node_id, x) for x in cites)),
              quoted_in(answer, c.text) if c.kind in ("read", "find") else 0)
             for c in chunks])
    assert aid is not None
    return aid


# ---------------------------------------------------------------- the report

def report_text(usage: UsageDb, index_db: IndexDb) -> str:
    """`theo usage`: what was delivered and what behaviour shows was used, then faults, then
    (if any answers asked for it) how far the self-report agrees with behaviour."""
    if not usage.path.exists():
        return "No usage logged yet (data/usage.db)."
    db = usage.connect()
    totals = "SELECT COUNT(*), COALESCE(SUM(cost_usd), 0) FROM answers"
    n, cost = db.execute(totals).fetchone()
    if not n:
        return "No usage logged yet."
    out = [f"{n} answers logged, ${cost:.2f} in all.\n"]

    # A listing entry counts as opened if the same answer later read that node (or a part of it).
    db.create_function("related", 2, lambda a, b: int(related(a, b)))
    chunks_with_opened = """CREATE TEMP VIEW IF NOT EXISTS c AS
        SELECT ch.*, EXISTS(SELECT 1 FROM chunks r WHERE r.answer_id = ch.answer_id AND r.kind = 'read'
                            AND r.call >= ch.call AND related(r.node_id, ch.node_id)) AS opened
        FROM chunks ch"""
    db.execute(chunks_with_opened)
    all_chars = "SELECT SUM(chars) FROM chunks"
    total = db.execute(all_chars).fetchone()[0] or 1
    out.append("Delivered by the st tools, and what behaviour shows was used")
    out.append(f"  {'kind':8} {'chunks':>6} {'chars':>9} {'share':>6} {'cited':>6} {'quoted':>7} {'opened':>7}")
    by_kind = ("SELECT kind, COUNT(*), SUM(chars), AVG(cited), AVG(quotes > 0), AVG(opened) FROM c "
                "GROUP BY kind ORDER BY SUM(chars) DESC")
    for kind, k, chars, cited_, quoted, opened in db.execute(by_kind):
        out.append(f"  {kind:8} {k:>6} {chars:>9,} {chars / total:>6.0%} {cited_:>6.0%} "
                   f"{(f'{quoted:.0%}' if kind in ('read', 'find') else '–'):>7} "
                   f"{(f'{opened:.0%}' if kind != 'read' else '–'):>7}")
    out.append("  (cited: named in st sources; quoted: the answer quotes it word for word;")
    out.append("   opened: a listing entry the agent went on to read)\n")

    out.append("Search hits opened, by rank")
    by_rank = ("SELECT rank, COUNT(*), AVG(opened OR cited) FROM c WHERE kind = 'search' "
                  "GROUP BY rank ORDER BY rank LIMIT 8")
    rows = db.execute(by_rank).fetchall()
    out.append("  " + "  ".join(f"#{r}: {u:.0%} of {k}" for r, k, u in rows) if rows else "  (none)")
    shelves = {}
    try:
        shelves = {w["id"]: w["category"].split("/")[0] for w in Q.works(index_db.connect())}
    except NotReady:
        pass
    by_shelf: dict[str, list[int]] = {}
    search_hits = "SELECT work_id, (opened OR cited) FROM c WHERE kind = 'search'"
    for work, used in db.execute(search_hits):
        by_shelf.setdefault(shelves.get(work, work), []).append(used)
    if by_shelf:
        out.append("  by shelf: " + "; ".join(f"{s} {sum(v) / len(v):.0%} of {len(v)}"
                                               for s, v in sorted(by_shelf.items(), key=lambda kv: -len(kv[1]))))
    out.append("")

    out.append("Faults (signs that something needed had to be fetched again)")
    repeated_commands = ("SELECT COUNT(*) FROM (SELECT answer_id, command FROM calls "
                     "GROUP BY answer_id, command HAVING COUNT(*) > 1)")
    rep_cmd = db.execute(repeated_commands).fetchone()[0]
    repeated_reads = ("SELECT COUNT(*) FROM (SELECT answer_id, node_id FROM chunks WHERE kind = 'read' "
                       "GROUP BY answer_id, node_id HAVING COUNT(*) > 1)")
    rep_read = db.execute(repeated_reads).fetchone()[0]
    reread_later = """SELECT COUNT(DISTINCT a2.id || ch2.node_id) FROM chunks ch2
        JOIN answers a2 ON a2.id = ch2.answer_id
        JOIN answers a1 ON a1.conversation = a2.conversation AND a1.id < a2.id
        JOIN chunks ch1 ON ch1.answer_id = a1.id AND ch1.node_id = ch2.node_id AND ch1.kind = 'read'
        WHERE ch2.kind = 'read'"""
    across = db.execute(reread_later).fetchone()[0]
    out.append(f"  repeated commands within an answer: {rep_cmd}")
    out.append(f"  passages read twice within an answer: {rep_read}")
    out.append(f"  passages read again in a later answer of the same chat: {across}\n")

    reports = "SELECT COUNT(*), SUM(report_ok) FROM answers WHERE report_asked = 1"
    asked = db.execute(reports).fetchone()
    out.append("Self-report (optional experiment, usage.REPORT)")
    if not asked[0]:
        out.append("  not asked in any logged answer")
    else:
        out.append(f"  asked in {asked[0]} answers, valid in {asked[1] or 0}")
        agreement = """SELECT
              AVG(CASE WHEN reported_as IS NOT NULL THEN (cited OR quotes > 0 OR opened) END),
              AVG(CASE WHEN (cited OR quotes > 0) THEN reported_as IS NOT NULL END),
              AVG(reported_as IS NOT NULL)
            FROM c JOIN answers a ON a.id = c.answer_id WHERE a.report_asked = 1 AND a.report_ok = 1"""
        agree = db.execute(agreement).fetchone()
        if agree[2] is not None:
            out.append(f"  reported as used: {agree[2]:.0%} of delivered chunks")
            out.append(f"  of those, backed by behaviour (cited, quoted or opened): {agree[0] or 0:.0%}")
            out.append(f"  of chunks behaviour says were used, reported: {agree[1] or 0:.0%}")
    return "\n".join(out)
