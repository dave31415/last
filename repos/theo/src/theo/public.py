"""Public links: a conversation up to one of its answers, published at /pub/<key> for anyone with
the link.

"Create public link" under an answer saves a snapshot (data/app.db, table public_pages) of the
conversation so far: each question and answer up to and including that one (or that one alone, if
the reader prefers), read from the chat's own transcript on the server (st.conversation.parse,
what the saved conversations are made from), never text sent by a browser, so nothing can be
published under Theo's name that Theo didn't write. The transcript outlives restarts, so any
answer can be published. Go deeper's answer is folded into the question it went deeper on. The
page is rendered from the snapshot: later changes to Theo don't alter it. It shows no name or
account. Keys are short and random, so the pages can't be found by counting. Pages are kept out
of search engines for now (noindex). The person who made a link, or the owner (admin page), can
unpublish it.
"""

from __future__ import annotations


import sqlite3
import html
import json
import re
import secrets
from datetime import datetime, timezone
from pathlib import Path

from markdown_it import MarkdownIt

from st.bible import parse as parse_refs
from st.conversation import parse
from st.index import events as E
from theo import pictures

from theo.store import AppDb

# Theo's owner, at the foot of every public page; the app has the same line (OwnerFooter.tsx).
OWNER_LINE = "Theo © 2026 Dryfe Sands, LLC"

# How Theo words Go deeper to the agent (theo.routes.chat.DEEPER): such a turn is the thorough
# version of the answer before it, not a question of its own.
DEEPER = "Go deeper on my question: "
ALPHABET = "abcdefghjkmnpqrstuvwxyz23456789"      # no 0/o, 1/l/i: easy to read out or retype
KEY = re.compile(rf"^[{ALPHABET}]{{8}}$")


# ---- the conversation, from its transcript

def transcript(claude_home: Path, session_id: str) -> Path | None:
    """Claude Code's transcript of a chat (<claude_home>/projects/<folder>/<session>.jsonl)."""
    if not re.fullmatch(r"[\w-]+", session_id or ""):
        return None
    return next(claude_home.glob(f"projects/*/{session_id}.jsonl"), None)


def thread(claude_home: Path, session_id: str) -> list[dict]:
    """The chat's answered questions in order: [{question, answer, deeper (or None), read (the
    passages both read, as node IDs), time (when it was asked), turn (its place among the
    transcript's turns, for conversation.settings_used)}]."""
    path = transcript(claude_home, session_id)
    if not path:
        return []
    out: list[dict] = []
    for n, t in enumerate(parse(path)[1]):
        answer = "\n\n".join(t["answer"]).strip()
        if not answer:
            continue                                  # stopped, or failed
        if t["q"].startswith(DEEPER) and out:
            out[-1]["deeper"] = answer
            out[-1]["read"] += [r for r in t["read"] if r not in out[-1]["read"]]
        else:
            out.append({"question": t["q"].strip(), "answer": answer, "deeper": None, "read": list(t["read"]),
                        "time": t["time"], "turn": n})
    return out


def find(turns: list[dict], question: str) -> int | None:
    """Where the answer to `question` is in thread()'s turns: its latest asking."""
    return next((i for i in range(len(turns) - 1, -1, -1) if turns[i]["question"] == question.strip()), None)


def version(turn: dict, extended: bool = False) -> str:
    """The answer as shown: Go deeper's version if `extended` and it has one, else the Regular
    (a Terse summary is shown, but the Regular answer is what goes out)."""
    return turn["deeper"] if extended and turn["deeper"] else turn["answer"]


def choose(claude_home: Path, session_id: str, question: str, earlier: bool = True,
           extended: bool = False) -> list[dict] | None:
    """The turns to publish for the answer to `question` (its latest asking): those before it too,
    unless not `earlier`; Go deeper's version of that answer if `extended`. None if not found."""
    turns = thread(claude_home, session_id)
    i = find(turns, question)
    if i is None:
        return None
    chosen = [{"question": t["question"], "answer": t["answer"]} for t in (turns[:i] if earlier else [])]
    chosen.append({"question": turns[i]["question"], "answer": version(turns[i], extended)})
    return chosen


def _new_key(db: sqlite3.Connection) -> str:
    while True:
        k = "".join(secrets.choice(ALPHABET) for _ in range(8))
        sql = "SELECT 1 FROM public_pages WHERE key=?"
        if not db.execute(sql, (k,)).fetchone():
            return k


def publish(app: AppDb, turns: list[dict], user_id: int | None, conversation: str | None) -> str:
    """The key of the public page for these turns: the one this reader already made for the same,
    or a new one. Its title is the first question."""
    data = json.dumps(turns, ensure_ascii=False)
    with app.connect() as db:
        same_page = "SELECT key FROM public_pages WHERE turns=? AND user_id IS ?"
        row = db.execute(same_page, (data, user_id)).fetchone()
        if row:
            return row["key"]
        k = _new_key(db)
        insert_public_pages = ("INSERT INTO public_pages (key, question, answer, created, user_id, conversation, turns) "
                               "VALUES (?,?,?,?,?,?,?)")
        db.execute(insert_public_pages, (k, turns[0]["question"], turns[-1]["answer"],
                    datetime.now(timezone.utc).isoformat(timespec="seconds"), user_id, conversation, data))
    return k


def turns_of(p: dict) -> list[dict]:
    return json.loads(p["turns"]) if p.get("turns") else [{"question": p["question"], "answer": p["answer"]}]


def get(app: AppDb, key: str, count: bool = False) -> dict | None:
    if not KEY.match(key):
        return None
    with app.connect() as db:
        page = "SELECT * FROM public_pages WHERE key=?"
        row = db.execute(page, (key,)).fetchone()
        if row and count:
            count_view = "UPDATE public_pages SET views = views + 1 WHERE key=?"
            db.execute(count_view, (key,))
    return dict(row) if row else None


def mark_deleted(app: AppDb, conversation: str) -> int:
    """The conversation these pages came from was deleted: keep each link working, but empty it
    (it says so instead) and take it off the front page. Returns how many."""
    with app.connect() as db:
        sql = ("UPDATE public_pages SET question='', answer='', turns=NULL, featured=NULL, deleted=? "
               "WHERE conversation=? AND deleted IS NULL")
        return db.execute(sql, (datetime.now(timezone.utc).isoformat(timespec="seconds"), conversation)).rowcount


def unpublish(app: AppDb, key: str) -> bool:
    with app.connect() as db:
        sql = "DELETE FROM public_pages WHERE key=?"
        return db.execute(sql, (key,)).rowcount > 0


def everyone(app: AppDb, user_id: int | None = None, conversation: str | None = None) -> list[dict]:
    """Every public page (or this reader's, or one conversation's), newest first, with who made it,
    how many questions it holds and the last of them (the answer it was made under)."""
    where: list[str] = []
    args: list = []
    if user_id is not None:
        where.append("p.user_id = ?")
        args.append(user_id)
    if conversation is not None:
        where.append("p.conversation = ?")
        args.append(conversation)
    with app.connect() as db:
        sql = (f"""SELECT p.key, p.question, p.created, p.views, p.user_id, p.conversation,
               p.turns, p.answer, p.featured, p.deleted, u.name
               FROM public_pages p LEFT JOIN users u ON u.id = p.user_id
               {"WHERE " + " AND ".join(where) if where else ""}
               ORDER BY p.created DESC, p.rowid DESC""")
        rows = db.execute(sql, args).fetchall()
    out = []
    for r in rows:
        d = dict(r)
        turns = turns_of(d)
        d.pop("turns"), d.pop("answer")
        d["questions"], d["last"] = len(turns), turns[-1]["question"]
        out.append(d)
    return out


def set_featured(app: AppDb, key: str, on: bool) -> bool:
    """Show this page among the front page's examples (last, after those already chosen), or not."""
    with app.connect() as db:
        if on:
            next_place = "SELECT COALESCE(MAX(featured), 0) + 1 FROM public_pages"
            n = db.execute(next_place).fetchone()[0]
            feature = ("UPDATE public_pages SET featured = COALESCE(featured, ?) "
                                   "WHERE key=? AND deleted IS NULL")
            return db.execute(feature, (n, key)).rowcount > 0
        unfeature = "UPDATE public_pages SET featured = NULL WHERE key=?"
        return db.execute(unfeature, (key,)).rowcount > 0


def featured(app: AppDb) -> list[dict]:
    """The front page's examples, in the order they were chosen: each page's key, its question and
    how many questions it holds (a conversation, not just one answer, when more than one)."""
    with app.connect() as db:
        sql = ("SELECT key, question, answer, turns FROM public_pages WHERE featured IS NOT NULL "
               "ORDER BY featured")
        rows = db.execute(sql).fetchall()
    return [{"key": r["key"], "question": r["question"], "questions": len(turns_of(dict(r)))} for r in rows]


# ---- the page

_md = MarkdownIt("commonmark", {"html": False}).enable("table")   # the model's HTML is shown as text
_INNER_LINK = re.compile(r"\[((?:\\.|[^\]\\])*)\]\(#[^)]*\)")      # [Hodge …](#node:…): app-only


def _plain_links(markdown: str) -> str:
    """Links into the app's side panel become their text: a visitor can't open the library."""
    return _INNER_LINK.sub(lambda m: re.sub(r"\\(.)", r"\1", m.group(1)), markdown)


_MAP_BLOCK = re.compile(r"^```map[ \t]*\n(.*?)^```[ \t]*$", re.S | re.M)


def _place_name(place_id: str) -> str:
    """'antioch-1' -> 'Antioch', 'red-sea' -> 'Red Sea': OpenBible's IDs are its names."""
    return " ".join(w.capitalize() for w in re.sub(r"-\d+$", "", place_id.strip()).split("-"))


def _map_as_text(m: re.Match) -> str:
    """A ```map block, which the app draws, as a line naming its places: a public page has no map."""
    title, lines = "", []
    for line in m.group(1).splitlines():
        key, _, value = line.partition(":")
        key = key.strip().lower()
        if key == "title":
            title = value.strip()
        elif key in ("route", "places", "place") or re.match(r"(star|square|triangle|diamond)s?\b", key):
            names = [_place_name(x) for x in re.split(r",|→|->", value) if x.strip()]
            lines.append((" → " if key == "route" else ", ").join(names))
        elif key == "passage":
            lines.append(f"places named in {value.strip()}")
    what = "; ".join(x for x in lines if x)
    return f"*Map{': ' + title if title else ''}{' (' + what + ')' if what else ''}. Shown as a map in Theo.*\n"


_FAMILY_BLOCK = re.compile(r"^```family[ \t]*\n(.*?)^```[ \t]*$", re.S | re.M)


def _family_as_text(m: re.Match) -> str:
    """A ```family block, which the app draws, as a line naming whose family it is."""
    keys = {}
    for line in m.group(1).splitlines():
        key, _, value = line.partition(":")
        keys[key.strip().lower()] = value.strip()
    root = keys.get("root") or m.group(1).strip()
    who = re.sub(r"_\d+$", "", root).replace("_", " ").replace("-", " ").title()
    title = keys.get("title") or f"{who}'s family"
    return f"*Family tree: {title}. Shown as a family tree in Theo.*\n"


_TIMELINE_BLOCK = re.compile(r"^```timeline[ \t]*\n(.*?)^```[ \t]*$", re.S | re.M)
_TIMELINE_KEY = re.compile(r"^(title|events?|periods?|range|years|passage)\s*:\s*(.*)$", re.I)


def _timeline_as_text(m: re.Match, db: sqlite3.Connection | None) -> str:
    """A ```timeline block (web/src/timelineSpec.ts), which the app draws, as a line naming it and,
    when the index is at hand, a list of its events with their dates."""
    keys: dict[str, str] = {}
    for line in m.group(1).splitlines():
        k = _TIMELINE_KEY.match(line.strip())
        if k:
            keys[k.group(1).lower().rstrip("s")] = k.group(2).strip()
    passage = keys.get("passage") or ("" if keys else m.group(1).strip())   # no keys: a passage
    title = keys.get("title") or (f"Events in {passage}" if passage else "")
    found: list[dict] = []
    if db is not None and E.has_events(db):
        if passage:
            found = E.for_refs(db, parse_refs(passage)) if parse_refs(passage) else []
        else:
            found = E.by_ids(db, [x.strip() for x in keys.get("event", "").split(",") if x.strip()])[0]
    head = f"*Timeline{': ' + title if title else ''}. Shown as a timeline in Theo.*\n"
    if not found:
        return head
    dated = sorted((e for e in found if e["year"] is not None), key=lambda e: (e["year"], e["seq"]))   # as drawn
    return head + "\n" + "".join(f"- {e['title']}, {E.date_text(e)}\n" for e in dated)


def pictures_as_text(markdown: str, db: sqlite3.Connection | None = None) -> str:
    """The maps, family trees and timelines the app draws, each as a line saying what it shows (a
    timeline also lists its events and their dates, given the index, db)."""
    markdown = _TIMELINE_BLOCK.sub(lambda m: _timeline_as_text(m, db), markdown)
    return _FAMILY_BLOCK.sub(_family_as_text, _MAP_BLOCK.sub(_map_as_text, markdown))


def has_map(markdown: str) -> bool:
    return bool(_MAP_BLOCK.search(markdown))


def has_family(markdown: str) -> bool:
    return bool(_FAMILY_BLOCK.search(markdown))


def _for_visitors(markdown: str, db: sqlite3.Connection | None = None) -> str:
    return pictures_as_text(_plain_links(markdown), db)


def _description(answer: str, n: int = 200) -> str:
    text = re.sub(r"[#*_`>\[\]]|\(#[^)]*\)", "", _for_visitors(answer))
    text = " ".join(text.split())
    return text if len(text) <= n else text[:n].rsplit(" ", 1)[0] + "…"


def long_date(iso: str) -> str:
    d = datetime.fromisoformat(iso)
    return f"{d.day} {d:%B %Y}"


_HELD = re.compile(r"<p>THEOPICTURE(\d+)</p>")
_PICTURE_HEIGHT = {"map": 460, "family": 420, "timeline": 380}       # until the frame says its own


def _answer_html(markdown: str, key: str, start: int, db: sqlite3.Connection | None, draw: bool) -> str:
    """An answer as HTML. With `draw`, each picture is a frame that draws it (/pub/<key>/picture/<n>,
    numbered from `start` across the page: theo.pictures.blocks), its text kept for a visitor
    without JavaScript; without, each is its line of text."""
    markdown = _plain_links(markdown)
    if not draw:
        return _md.render(pictures_as_text(markdown, db))
    held: list[tuple[str, str]] = []

    def hold(m: re.Match) -> str:
        held.append((m.group(1), pictures_as_text(m.group(0), db)))
        return f"\n\nTHEOPICTURE{len(held) - 1}\n\n"
    out = _md.render(re.sub(r"^```(map|family|timeline)[ \t]*\n.*?^```[ \t]*$", hold, markdown, flags=re.S | re.M))

    def frame(m: re.Match) -> str:
        i = int(m.group(1))
        kind, text = held[i]
        label = {"map": "Map", "family": "Family tree", "timeline": "Timeline"}[kind]
        return (f'<figure class="picture {kind}"><iframe src="/pub/{html.escape(key)}/picture/{start + i}" '
                f'title="{label}" loading="lazy" style="height:{_PICTURE_HEIGHT[kind]}px"></iframe>'
                f'<noscript>{_md.render(text)}</noscript></figure>')
    return _HELD.sub(frame, out)


# The frames tell the page how tall they are (web/src/pictures.tsx), so none has a scroll bar.
_FRAME_SCRIPT = """<script>
addEventListener("message", (e) => {
  if (e.origin !== location.origin || !e.data || e.data.theoPicture === undefined) return;
  for (const f of document.querySelectorAll("figure.picture iframe"))
    if (f.contentWindow === e.source) f.style.height = Math.ceil(e.data.height) + "px";
});
</script>"""


def page(p: dict, site: str, db: sqlite3.Connection | None = None, draw: bool = False) -> str:
    """The public page for a snapshot: standalone HTML, styled to match Theo. A page whose
    conversation was deleted says so, and nothing more. db: the index (as a visitor sees it), for
    the events a timeline lists. draw: draw the maps, family trees and timelines (in frames; the
    web client must be built), else each is a line of text."""
    e = html.escape
    url = f"{site}/pub/{p['key']}" if site else f"/pub/{p['key']}"
    home = site or "/"
    if p.get("deleted"):
        q = "This conversation was deleted"
        body = ('<p>The person who asked these questions has deleted the conversation, so its answers '
                'are no longer shown here.</p>')
        description, when = "A conversation on Theo that has since been deleted.", f"Deleted on {long_date(p['deleted'])}."
    else:
        q = p["question"]
        turns = turns_of(p)
        parts = []
        n = 0                                         # pictures so far, numbered across the page
        for i, t in enumerate(turns):
            if i:                                     # a follow-up: its question, then its answer
                parts.append(f'<h2 class="q">{e(t["question"])}</h2>')
            parts.append(f'<div class="answer">\n{_answer_html(t["answer"], p["key"], n, db, draw)}</div>')
            n += len(pictures.blocks([t["answer"]]))
        body = "\n".join(parts) + (_FRAME_SCRIPT if draw and n else "")
        description, when = _description(turns[0]["answer"]), f"Answered by Theo on {long_date(p['created'])}."
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<meta name="color-scheme" content="light dark">
<title>{e(q)} · Theo</title>
<meta name="description" content="{e(description)}">
<meta property="og:type" content="article">
<meta property="og:site_name" content="Theo">
<meta property="og:title" content="{e(q)}">
<meta property="og:description" content="{e(description)}">
<meta property="og:url" content="{e(url)}">
<meta name="twitter:card" content="summary">
<style>
:root {{ --bg: #fbfaf7; --text: #22201c; --muted: #6b665d; --accent: #7a2e2e; --border: #e3dfd6; }}  /* the app's (web/src/styles.css) */
@media (prefers-color-scheme: dark) {{
  :root {{ --bg: #232427; --text: #e2dfd8; --muted: #aaa59b; --accent: #c2705f; --border: #404146; }}
}}
* {{ box-sizing: border-box; }}
body {{ margin: 0; background: var(--bg); color: var(--text);
  font: 18px/1.65 Georgia, "Iowan Old Style", "Times New Roman", serif; }}
main {{ max-width: 44rem; margin: 0 auto; padding: 2rem 1.25rem 3rem; }}
header {{ margin-bottom: 2rem; }}
.brand {{ display: inline-flex; align-items: center; gap: 8px; color: var(--accent); text-decoration: none;
  font-weight: 600; font-size: 1.5rem; line-height: 1; }}
.brand-mark {{ width: 2.27em; height: 1.14em; background: var(--accent);
  -webkit-mask: url("/book-mark.png") center / contain no-repeat; mask: url("/book-mark.png") center / contain no-repeat; }}
h1 {{ font-size: 1.6rem; line-height: 1.3; margin: 0 0 1.5rem; }}
h2.q {{ font-size: 1.4rem; line-height: 1.3; margin: 2.5rem 0 1.25rem; padding-top: 1.75rem;
  border-top: 1px solid var(--border); }}
.answer h1, .answer h2, .answer h3 {{ font-size: 1.15rem; margin: 1.6rem 0 .5rem; }}
a {{ color: var(--accent); }}
blockquote {{ margin: 1rem 0; padding: 0 1rem; border-left: 3px solid var(--border); color: var(--muted); }}
table {{ border-collapse: collapse; font-size: .9rem; }} td, th {{ border: 1px solid var(--border); padding: .3rem .5rem; }}
.note {{ font: 14px/1.5 system-ui, sans-serif; color: var(--muted); }}
footer {{ margin-top: 2.5rem; padding-top: 1rem; border-top: 1px solid var(--border); }}
footer p {{ margin: .4rem 0; }}
footer .about {{ margin-top: 1.5rem; color: var(--accent); font-size: 16px; }}
footer .visit {{ font-size: 19px; margin-top: .9rem; }}
figure.picture {{ margin: 1.25rem 0; }}
figure.picture iframe {{ display: block; width: 100%; border: 0; }}
</style>
</head>
<body>
<main>
<header><a class="brand" href="{e(home)}" aria-label="Theo"><span class="brand-mark" aria-hidden="true"></span>Theo</a></header>
<h1>{e(q)}</h1>
{body}
<footer class="note">
<p>{when}</p>
<p class="about">Theo is a study tool that answers questions from a library of Scripture, the Reformed
confessions and catechisms, and historic Christian writers. Its answers are written by AI from that
library: check the sources.</p>
<p class="visit"><a href="{e(home)}">Visit Theo</a></p>
<p>{OWNER_LINE}</p>
</footer>
</main>
</body>
</html>
"""
