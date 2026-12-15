"""The Bible reader's AI writing: summaries of the commentaries on a chapter
(theo.scripture.summaries), quick explanations of verses (explain), and the books' introductions
(intros), which are only read here: the owner writes them ahead of time."""

from __future__ import annotations

import json

from fastapi import APIRouter, Depends, HTTPException
from fastapi.responses import StreamingResponse
from pydantic import BaseModel, Field

from st.bible import parse
from st.index.database import IndexDb
from st.errors import NotReady
from theo import accounts
from theo.scripture import explain, intros, summaries
from theo.accounts import User
from theo.reader.prefs import Prefs
from theo.routes.auth import app_db, app_index_db, app_state, current_user, hidden_for
from theo.state import AppState
from theo.store import AppDb

router = APIRouter(dependencies=[Depends(current_user)])


def _chapter(ref: str) -> tuple[str, int]:
    """'Isaiah 53', 'isa 53:4-6' -> ('Isaiah', 53): a summary is of a whole chapter."""
    try:
        r = parse(ref)[0]
    except (ValueError, IndexError):
        raise HTTPException(400, f"Not a Bible chapter: {ref!r}")
    return r.book, r.ch1


@router.get("/api/summary")
def summary(ref: str, state: AppState = Depends(app_state), app: AppDb = Depends(app_db)):
    """Whether this chapter has a summary: saved (with it), writing, hidden, or none yet."""
    book, chapter = _chapter(ref)
    s = summaries.saved(app, book, chapter)
    if s and s["hidden"]:
        return {"status": "hidden", "book": book, "chapter": chapter}
    if s:
        return {"status": "saved", **s}
    return {"status": "writing" if ("summary", book, chapter) in state.jobs.by_key else "none", "book": book,
            "chapter": chapter}


@router.get("/api/intro")
def intro(book: str, app: AppDb = Depends(app_db)):
    """The book's introduction ('Romans', '1 Cor', 'Psalm'), or 404 if none is written (or it was
    withdrawn): readers never have one written."""
    name = intros.book_of(book)
    if not name:
        raise HTTPException(400, f"Not a book of the Bible: {book!r}")
    r = intros.saved(app, name)
    if not r:
        raise HTTPException(404, f"No introduction to {intros.title(name)} yet.")
    return {k: r[k] for k in ("book", "title", "text", "sources", "model", "created")}


class Ask(BaseModel):
    ref: str = Field(max_length=100)


@router.post("/api/summary")
async def write(req: Ask, user: User = Depends(current_user), state: AppState = Depends(app_state),
                app: AppDb = Depends(app_db), index_db: IndexDb = Depends(app_index_db)):
    """The chapter's summary as NDJSON: the saved one at once, or one being written as it grows
    (a new one counts against the reader's summaries a day). Leaving doesn't stop it being saved."""
    book, chapter = _chapter(req.ref)
    s = summaries.saved(app, book, chapter)
    if s and s["hidden"]:
        raise HTTPException(403, "The summary of this chapter has been withdrawn.")
    if s:
        events = _once(s)
    else:
        job = state.jobs.by_key.get(("summary", book, chapter))
        if not job:
            per_day = accounts.limit(app, "summaries_per_day")
            if not user.is_owner and user.id and summaries.written_today(app, state.jobs, user.id) >= per_day:
                raise HTTPException(429, f"You've asked for {per_day} new summaries today. Ones already "
                                         "written are still there to read; try a new one tomorrow.")
            try:
                job = summaries.start(app, state.jobs, index_db.connect(hidden_for(user)), book, chapter, user.id or None)
            except NotReady as e:
                raise HTTPException(503, str(e))
        events = summaries.follow(job)

    async def stream():
        async for ev in events:
            yield json.dumps(ev) + "\n"
    return StreamingResponse(stream(), media_type="application/x-ndjson")


class Explain(BaseModel):
    ref: str = Field(max_length=100)
    question: str = Field("", max_length=500)
    prefs: Prefs | None = None


@router.post("/api/explain")
async def explain_verses(req: Explain, user: User = Depends(current_user), state: AppState = Depends(app_state),
                         app: AppDb = Depends(app_db), index_db: IndexDb = Depends(app_index_db)):
    """A quick explanation of verses chosen in the reader, as NDJSON (text as it's written, then
    done with the commentaries it drew on). "What do they mean?" is kept and shared; a new one
    counts against the reader's quick explanations a day, not their questions."""
    p = req.prefs or Prefs()
    ref, question = req.ref.strip(), req.question.strip()
    s = None if question else explain.saved(app, ref, p)
    if s:
        events = _once(s)
    else:
        per_day = accounts.limit(app, "explains_per_day")
        if not user.is_owner and user.id and explain.written_today(app, user.id) >= per_day:
            raise HTTPException(429, f"You've had {per_day} quick explanations today. You can still ask Theo "
                                     "in depth, or try again tomorrow.")
        try:
            job = explain.start(app, state.jobs, index_db.connect(hidden_for(user)), ref, question, p, user.id or None)
        except ValueError:
            raise HTTPException(400, f"Not a Bible reference: {ref!r}")
        except NotReady as e:
            raise HTTPException(503, str(e))
        events = summaries.follow(job)

    async def stream():
        async for ev in events:
            yield json.dumps(ev) + "\n"
    return StreamingResponse(stream(), media_type="application/x-ndjson")


async def _once(s: dict):
    yield {"type": "text", "text": s["text"]}
    yield {"type": "done", "error": None, "sources": s["sources"]}
