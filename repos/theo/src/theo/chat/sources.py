"""The library as an answer needs it: the index a chat may see, citations for the lookups shown,
and an answer's Sources linked to the passages."""

from __future__ import annotations

import sqlite3
from collections.abc import Callable, Sequence


from st import conversation
from st.index.database import IndexDb
from st.errors import NotFound, NotReady
from st.index import query as Q
from theo.chat.links import cited_ids, link_sources


def open_index(index_db: IndexDb, hidden: frozenset[str] = frozenset()) -> Q.Connection | None:
    """The library's index without the hidden works, or None if it isn't built."""
    try:
        return index_db.connect(hidden)
    except NotReady:
        return None


def citer(db: sqlite3.Connection | None) -> Callable[[str], str] | None:
    """node ID -> its short citation, for the lookups' labels (None without an index)."""
    return (lambda nid: Q.cite(db, nid)) if db else None


def tool_detail(tool_input: dict) -> str:
    """What a tool call did, for the details view: the command, file or skill."""
    return (tool_input.get("command") or tool_input.get("file_path") or tool_input.get("skill")
            or str(tool_input))


def finish(answer: str, commands: list[str], db: sqlite3.Connection | None, outputs: Sequence[tuple[str, str]] = ()) -> dict:
    """Link the Sources bullets, and list the passages read (conversation.passages_read: the
    rule the saved conversation uses too), each with its source line. outputs: (command, output)."""
    if not db:
        return {"answer": answer, "read": []}
    return link_answer(answer, commands, conversation.passages_read(commands, list(outputs)), db)


def link_answer(answer: str, commands: list[str], read: list[str], db: sqlite3.Connection) -> dict:
    """{"answer": with its Sources bullets linked, "read": [{id, line}]}, for an answer whose
    commands and passages read (node IDs) are known (finish; theo.chat.saved)."""
    lines: dict[str, str] = {}
    for nid in cited_ids(commands) + read:
        if nid in lines:
            continue
        try:
            lines[nid] = Q.source_line(db, nid)
        except NotFound:               # unknown node ID: nothing to link
            pass
    return {"answer": link_sources(answer, lines), "read": [{"id": n, "line": lines[n]} for n in read if n in lines]}
