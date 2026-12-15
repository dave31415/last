"""Export (theo.chat.export): an answer or a whole conversation as Markdown to download, or as the
print page's document (the page itself, /export/<conversation>, is the web app's: it draws the
maps and family trees, then opens the browser's print dialog to save a PDF)."""

from __future__ import annotations

from datetime import date
from typing import Literal
from urllib.parse import quote

from fastapi import APIRouter, Depends, HTTPException, Query
from fastapi.responses import Response

from st import conversation as saved_conversation
from st.index.database import IndexDb
from theo import accounts, public
from theo.accounts import User
from theo.chat import export as exporter
from theo.chat.sources import open_index
from theo.routes.auth import app_db, app_index_db, app_settings, current_user, hidden_for
from theo.routes.chat import _mine
from theo.settings import Settings
from theo.store import AppDb

router = APIRouter()


@router.get("/api/export/{conversation}")
def export(conversation: str, question: str | None = Query(None, max_length=5000),
           extended: bool = False, whole: bool = False, format: Literal["md", "print"] = "md",
           user: User = Depends(current_user), settings: Settings = Depends(app_settings),
           app: AppDb = Depends(app_db), index_db: IndexDb = Depends(app_index_db)):
    """The answer to `question` (its latest asking; the last answer if none), or the whole
    conversation: as a Markdown file (format=md), or as {title, filename, markdown} for the print
    page, which keeps the maps and family trees to draw them. Only the chat's own reader may."""
    if not _mine(conversation, user, accounts.chat_users(app)):
        raise HTTPException(404, "No such conversation.")
    turns = public.thread(settings.claude_home, conversation)
    path = public.transcript(settings.claude_home, conversation)
    title = saved_conversation.parse(path)[0] if path and whole else None
    db = open_index(index_db, hidden_for(user))
    try:
        made = exporter.export(turns, question, conversation_title=title, extended=extended, whole=whole,
                               pictures=format == "print", settings=saved_conversation.settings_used(conversation),
                               db=db, site=accounts.site_url(app), today=date.today())
    finally:
        if db:
            db.close()
    if not made:
        raise HTTPException(404, "This answer can't be found in the conversation.")
    name, text = made
    if format == "print":
        return {"filename": name.removesuffix(".md"), "markdown": text}
    fallback = name.encode("ascii", "replace").decode().replace("?", "_")
    return Response(text, media_type="text/markdown; charset=utf-8", headers={
        "Content-Disposition": f"attachment; filename=\"{fallback}\"; filename*=UTF-8''{quote(name)}"})
