"""Theo's HTTP API. The browser only renders; everything it does maps to one of these calls.

  POST /api/sessions                       {"resume"?, "prefs"?} new chat, or continue a saved one
  GET  /api/shelves                        the shelves a reader can favour (theo.reader.prefs)
  GET  /api/bible?ref=&version=            the chapter a reference falls in, for the Bible reader
  GET  /api/bible/books                    book names and abbreviations, for linking references
  GET  /api/commentary?ref=                commentary sections and sermons on a passage
  GET  /api/intro?book=                    a book's introduction, if one is written (theo.scripture.intros)
  GET  /api/library                        every work by shelf, with coverage, and the Bibles
  POST /api/feedback                       {"kind", "text", "context"?} -> improvements/feedback.md
  POST /api/sessions/{id}/messages         {"text"} -> streamed NDJSON events (see theo.chat.session)
  POST /api/sessions/{id}/interrupt        stop the reply in progress
  POST /api/sessions/{id}/deeper           {"question"} -> a thorough answer, as a follow-up
  POST /api/summarize                      {"text", "conversation", "question"} -> a terse version (kept)
  POST /api/sessions/{id}/refresh          {"turn", "question"} -> that turn again, without the cache
  GET  /api/node/{node_id}?chunk=          a passage for the side panel (from a search hit's chunk)
  GET  /api/search?q=&shelf=&author=&work=&within=   the Sources page's library search (theo.search)
  GET  /api/person/{id}/page?version=      a person's page (st.index.people.page)
  GET  /api/place/{id}/page?version=       a place's page (st.index.places.page)
  GET  /api/events?ids=|ref=|from=&to=|q=   events and periods for a timeline (st.index.events)
  GET  /api/event/{id}                     one event in full
  GET  /api/chapter-names?ref=             the people and places a passage names, for the reader
  GET  /api/names?q=                       people and places by name, for the side panel's search
  GET  /api/conversations                  saved conversations, newest first
  GET  /api/conversations/{name}           one saved conversation: Markdown, and its turns (theo.chat.saved)

The routes are in theo.routes (chat, library, feedback). The built front end (web/dist) is
served at /.
"""

from __future__ import annotations

import asyncio
import contextlib
import logging

from fastapi import FastAPI, HTTPException
from fastapi.responses import FileResponse
from fastapi.staticfiles import StaticFiles

from st import licence
from st.index.database import IndexDb
from theo.paths import WEB_DIST
from theo.llm import llmproxy
from theo import lookups
from theo import state as theo_state
from theo import log as theo_log
from theo import settings as theo_settings
from theo.routes import admin, auth, chat, export, feedback, library, public, summaries
from theo.settings import Settings

log = logging.getLogger("theo.api")


async def _reaper(sessions) -> None:
    while True:
        await asyncio.sleep(60)
        await sessions.reap()


def _warm_library(index_db: IndexDb, cache: dict) -> None:
    """Work out the Sources page for the owner and for friends now, while nobody is waiting, so the
    first visitor doesn't (it reads through the index, slowly until the index is in memory)."""
    try:
        for owner in (True, False):
            library.library_data(index_db, cache, frozenset(licence.hidden(owner)))
    except Exception as e:                       # no index yet, etc.: the page works it out later
        log.warning("library warm-up skipped: %r", e)


@contextlib.asynccontextmanager
async def lifespan(app: FastAPI):
    state = theo_state.of(app)
    task = asyncio.create_task(_reaper(state.sessions))
    settings = theo_settings.of(app)
    service = asyncio.create_task(lookups.supervise()) if settings.lookups else None
    asyncio.get_running_loop().run_in_executor(None, _warm_library, IndexDb(settings.index_db), state.library_cache)
    try:
        yield
    finally:
        task.cancel()
        if service:
            service.cancel()
            with contextlib.suppress(asyncio.CancelledError):
                await service
        await state.sessions.close_all()
        await state.proxy.close()


class _HashedAssets(StaticFiles):
    """web/dist/assets: Vite puts a content hash in each name, so they never change."""
    async def get_response(self, path, scope):
        r = await super().get_response(path, scope)
        if r.status_code == 200:
            r.headers["cache-control"] = "public, max-age=31536000, immutable"
        return r


# Everything else (index.html, icons, logos) keeps its name across builds, so the browser must
# re-check it each time (a cheap 304 when unchanged); otherwise it can keep an old index.html
# that points at the previous build's CSS and JS.
REVALIDATE = {"cache-control": "no-cache"}


def _serve_web(app: FastAPI) -> None:
    """Serve the built front end (web/dist) at /, when it has been built."""
    if not WEB_DIST.exists():
        return
    app.mount("/assets", _HashedAssets(directory=WEB_DIST / "assets"), name="assets")

    @app.get("/{rest:path}", include_in_schema=False)
    def spa(rest: str):
        if rest.startswith("api/"):
            raise HTTPException(404)
        f = WEB_DIST / rest
        if rest and f.is_file() and WEB_DIST in f.resolve().parents:
            return FileResponse(f, headers=REVALIDATE)
        return FileResponse(WEB_DIST / "index.html", headers=REVALIDATE)


def create_app(settings: Settings | None = None) -> FastAPI:
    """Theo, run as `settings` say. Without them they are loaded from the environment: that is
    how `theo serve --reload` starts the app, in a process uvicorn makes (theo.cli)."""
    settings = settings or theo_settings.load()
    theo_log.setup(settings.log_level)
    # No /docs, /redoc or /openapi.json: the list of every route, the admin's included, isn't for visitors.
    app = FastAPI(title="Theo", lifespan=lifespan, docs_url=None, redoc_url=None, openapi_url=None)
    app.state.settings = settings
    app.state.theo = theo_state.create(settings)
    for routes in (llmproxy, auth, admin, summaries, public, export, chat, library, feedback):
        app.include_router(routes.router)
    _serve_web(app)
    return app
