"""Public links (theo.public): what one would hold, making one, a reader's own, unpublishing, and
the public page."""

from __future__ import annotations

from fastapi import APIRouter, Depends, HTTPException, Request
from fastapi.responses import HTMLResponse
import html
import json
import sqlite3
from collections.abc import Iterator
from contextlib import contextmanager
from pydantic import BaseModel, Field

from st import licence
from st.index.database import IndexDb
from theo.paths import WEB_DIST
from st.errors import NotReady
from theo import accounts, pictures, public
from theo.accounts import User
from theo.routes.auth import app_db, app_index_db, app_settings, app_state, current_user
from theo.settings import Settings
from theo.state import AppState
from theo.routes.chat import _mine
from theo.routes import library
from theo.routes.library import library_data
from theo.store import AppDb

router = APIRouter()


def _site(app: AppDb, request: Request) -> str:
    return accounts.site_url(app) or str(request.base_url).rstrip("/")


def _conversation(app: AppDb, conversation: str, user: User) -> None:
    """Only a chat's own reader may publish from it."""
    if not conversation or not _mine(conversation, user, accounts.chat_users(app)):
        raise HTTPException(404, "No such conversation.")


NOT_YET = "This answer can't be found in the conversation yet. Try again in a moment."


@router.get("/api/public/preview")
def preview(conversation: str, question: str, user: User = Depends(current_user),
            settings: Settings = Depends(app_settings), app: AppDb = Depends(app_db)):
    """The questions a link to this answer would hold, the earlier ones first."""
    _conversation(app, conversation, user)
    turns = public.choose(settings.claude_home, conversation, question)
    if not turns:
        raise HTTPException(409, NOT_YET)
    return {"questions": [t["question"] for t in turns]}


class Share(BaseModel):
    conversation: str = Field(max_length=100)    # the chat's Claude Code session ID
    question: str = Field(max_length=5000)       # which answer: the latest asking of this question
    earlier: bool = True                         # include the conversation's questions before it
    extended: bool = False                       # its Go deeper version, if it has one


@router.post("/api/public")
def share(req: Share, request: Request, user: User = Depends(current_user),
          settings: Settings = Depends(app_settings), app: AppDb = Depends(app_db)):
    """Publish the conversation up to this answer, as the server's transcript has it."""
    _conversation(app, req.conversation, user)
    turns = public.choose(settings.claude_home, req.conversation, req.question, req.earlier, req.extended)
    if not turns:
        raise HTTPException(409, NOT_YET)
    key = public.publish(app, turns, user.id or None, req.conversation)
    path = f"/pub/{key}"
    return {"key": key, "path": path, "url": _site(app, request) + path}


@router.get("/api/public/mine")
def mine(request: Request, conversation: str | None = None, user: User = Depends(current_user),
         app: AppDb = Depends(app_db)):
    """The reader's own public links, newest first (those from one conversation, if given: each
    answer shows the link made under it)."""
    site = _site(app, request)
    return {"pages": [p | {"url": f"{site}/pub/{p['key']}"}
                      for p in public.everyone(app, user.id or None, conversation)]}


@router.delete("/api/public/{key}")
def unpublish(key: str, user: User = Depends(current_user), app: AppDb = Depends(app_db)):
    """Take a public page down: its maker's, or any of them for the owner."""
    p = public.get(app, key)
    if not p or not (user.is_owner or (user.id and p["user_id"] == user.id)):
        raise HTTPException(404, "No such public link.")
    public.unpublish(app, key)
    return {"ok": True}


NOT_FOUND = """<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="robots" content="noindex">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>Not found · Theo</title></head>
<body style="font: 18px/1.6 Georgia, serif; max-width: 40rem; margin: 3rem auto; padding: 0 1.25rem">
<p>This page isn't here: the link may be mistyped, or it was taken down.</p><p><a href="/">Visit Theo</a></p>
</body></html>"""


@router.get("/api/library/public")
def library_public(state: AppState = Depends(app_state), index_db: IndexDb = Depends(app_index_db)):
    """The Sources page's data for the front page (no sign-in): what any reader who isn't the
    owner sees, so the owner's own copies of copyrighted works aren't listed."""
    try:
        return library_data(index_db, state.library_cache, frozenset(licence.hidden(False)))
    except NotReady as e:
        raise HTTPException(503, str(e))


@router.get("/api/public/featured")
def featured(app: AppDb = Depends(app_db)):
    """The front page's examples (no sign-in): public pages the owner chose in Admin."""
    return {"pages": public.featured(app)}


@router.get("/pub/{key}", include_in_schema=False)
def page(key: str, request: Request, app: AppDb = Depends(app_db),
         index_db: IndexDb = Depends(app_index_db)):
    """The public page: no sign-in. Rendered from the snapshot, so it never changes (but for the
    events a timeline lists, read from the index as a visitor sees it, when it is there)."""
    p = public.get(app, key, count=True)
    if not p:
        return HTMLResponse(NOT_FOUND, status_code=404, headers={"X-Robots-Tag": "noindex"})
    try:
        db = index_db.connect(frozenset(licence.hidden(False)))
    except (NotReady, OSError):
        db = None                                   # no index: a timeline is named, not listed
    try:
        text = public.page(p, _site(app, request), db, draw=_assets() is not None)
    finally:
        if db is not None:
            db.close()
    return HTMLResponse(text, status_code=410 if p.get("deleted") else 200,
                        headers={"X-Robots-Tag": "noindex", "Cache-Control": "public, max-age=300"})


# ---- the pictures on a public page (theo.pictures): drawn in frames by web/src/pictures.tsx

VISITOR = User(-1, "visitor", "Visitor", "visitor")      # sees what a signed-in friend sees


def _assets() -> tuple[str, list[str]] | None:
    """The built pictures script and its styles (web/dist/.vite/manifest.json); None if the web
    client isn't built, and then a public page shows each picture as text."""
    try:
        manifest = json.loads((WEB_DIST / ".vite" / "manifest.json").read_text(encoding="utf-8"))
        entry = manifest["src/pictures.tsx"]
    except (OSError, KeyError, ValueError):
        return None
    css: list[str] = []
    seen: set[str] = set()

    def styles(name: str) -> None:                  # an entry's styles and those of what it imports
        if name in seen or name not in manifest:
            return
        seen.add(name)
        for i in manifest[name].get("imports", []):
            styles(i)
        css.extend("/" + c for c in manifest[name].get("css", []) if "/" + c not in css)
    styles("src/pictures.tsx")
    return "/" + entry["file"], css


def _page_pictures(app: AppDb, key: str) -> list[tuple[str, str]]:
    p = public.get(app, key)
    if not p or p.get("deleted"):
        raise HTTPException(404, "No such page.")
    return pictures.blocks([t["answer"] for t in public.turns_of(p)])


@contextmanager
def _visitor_db(index_db: IndexDb) -> Iterator[sqlite3.Connection]:
    try:
        db = index_db.connect(frozenset(licence.hidden(False)))
    except NotReady as e:
        raise HTTPException(503, str(e))
    try:
        yield db
    finally:
        db.close()


@router.get("/pub/{key}/picture/{n}", include_in_schema=False)
def picture(key: str, n: int, app: AppDb = Depends(app_db)):
    """One picture of a public page, drawn by the app's own component, to show in a frame."""
    found = _page_pictures(app, key)
    assets = _assets()
    if not 0 <= n < len(found) or not assets:
        raise HTTPException(404, "No such picture.")
    kind, text = found[n]
    js, css = assets
    e = html.escape
    links = "".join(f'<link rel="stylesheet" href="{e(c)}">' for c in css)
    return HTMLResponse(f"""<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex"><meta name="color-scheme" content="light dark">{links}
<script type="module" src="{e(js)}"></script></head>
<body class="picture-frame"><div id="picture" data-key="{e(key)}" data-kind="{e(kind)}" data-source="{e(text)}"></div></body></html>
""", headers={"X-Robots-Tag": "noindex", "Cache-Control": "public, max-age=300"})


def _refuse() -> HTTPException:
    return HTTPException(403, "Not shown on this page.")


@router.get("/api/public/{key}/places")
def picture_places(key: str, ref: str = "", ids: str = "", app: AppDb = Depends(app_db),
                   index_db: IndexDb = Depends(app_index_db)):
    """A public page's map: only the places its maps name, and the passages they name."""
    with _visitor_db(index_db) as db:
        ok = pictures.allowed(db, _page_pictures(app, key))
    if any(i.lower() not in ok.places for i in pictures.ids(ids)) or (ref.strip() and ref.strip() not in ok.place_passages):
        raise _refuse()
    return library.places_in(ref=ref, ids=ids, index_db=index_db)


@router.get("/api/public/{key}/place/{place_id}")
def picture_place(key: str, place_id: str, app: AppDb = Depends(app_db), index_db: IndexDb = Depends(app_index_db)):
    with _visitor_db(index_db) as db:
        ok = pictures.allowed(db, _page_pictures(app, key))
    if place_id.lower() not in ok.places:
        raise _refuse()
    return library.place(place_id, VISITOR, index_db)


@router.get("/api/public/{key}/person/{want}")
def picture_person(key: str, want: str, app: AppDb = Depends(app_db), index_db: IndexDb = Depends(app_index_db)):
    """A public page's family tree: the person it is about and their relatives, one step out."""
    with _visitor_db(index_db) as db:
        ok = pictures.allowed(db, _page_pictures(app, key))
    if want.lower() not in ok.people:
        raise _refuse()
    return library.person(want, index_db)


@router.get("/api/public/{key}/events")
def picture_events(key: str, ids: str = "", periods: str = "", ref: str = "", app: AppDb = Depends(app_db),
                   index_db: IndexDb = Depends(app_index_db)):
    """A public page's timeline: the events and periods its timelines name, and their passages
    (no search, no years: those would look up anything)."""
    with _visitor_db(index_db) as db:
        ok = pictures.allowed(db, _page_pictures(app, key))
    if (any(i.lower() not in ok.events for i in pictures.ids(ids) + pictures.ids(periods))
            or (ref.strip() and ref.strip() not in ok.event_passages)):
        raise _refuse()
    return library.events_for(ids=ids, periods=periods, ref=ref, q="", kind="", from_=None, to=None, index_db=index_db)


@router.get("/api/public/{key}/event/{event_id}")
def picture_event(key: str, event_id: str, app: AppDb = Depends(app_db), index_db: IndexDb = Depends(app_index_db)):
    with _visitor_db(index_db) as db:
        ok = pictures.allowed(db, _page_pictures(app, key))
    if event_id.lower() not in ok.events:
        raise _refuse()
    return library.event(event_id, VISITOR, index_db)
