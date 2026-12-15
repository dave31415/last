"""What readers have sent, as kept in data/app.db (table feedback): the queries. The dialog and the
row under each answer are in theo.routes.feedback."""

from __future__ import annotations

from datetime import datetime, timedelta, timezone

from theo.store import AppDb


MINE = "id, at, kind, rating, text, question"          # what a reader sees of their own feedback


def add(app: AppDb, user_id: int, kind: str, text: str, rating: str | None = None,
        question: str | None = None, answer: str | None = None, conversation: str | None = None) -> dict:
    now = datetime.now(timezone.utc).isoformat()
    sql = ("INSERT INTO feedback (at, user_id, kind, rating, text, question, answer, conversation) "
           "VALUES (?,?,?,?,?,?,?,?)")
    with app.connect() as db:
        cur = db.execute(sql, (now, user_id, kind, rating, text, question, answer, conversation))
    return {"id": cur.lastrowid, "at": now, "kind": kind, "rating": rating, "text": text, "question": question}


def on_answer(app: AppDb, user_id: int, question: str, conversation: str | None = None) -> list[dict]:
    """What this reader has said about one answer (a question in a conversation), oldest first."""
    sql = f"SELECT {MINE} FROM feedback WHERE user_id=? AND kind='answer' AND question=?"
    args: list = [user_id, question]
    if conversation:
        sql += " AND conversation=?"
        args.append(conversation)
    sql += " ORDER BY at"
    with app.connect() as db:
        return [dict(r) for r in db.execute(sql, args)]


def by_reader(app: AppDb, user_id: int) -> list[dict]:
    """Everything this reader has sent, newest first."""
    sql = f"SELECT {MINE} FROM feedback WHERE user_id=? ORDER BY at DESC LIMIT 500"
    with app.connect() as db:
        return [dict(r) for r in db.execute(sql, (user_id,))]


def everyone(app: AppDb, days: int = 365, include_done: bool = True) -> list[dict]:
    """All readers' feedback for the admin page, newest first, with who sent it."""
    since = (datetime.now(timezone.utc) - timedelta(days=days)).isoformat()
    sql = ("SELECT f.id, f.at, f.kind, f.rating, f.text, f.question, f.answer, f.conversation, f.done, "
           "u.name, u.username FROM feedback f LEFT JOIN users u ON u.id = f.user_id "
           f"WHERE f.at > ? {'' if include_done else 'AND f.done = 0'} ORDER BY f.at DESC LIMIT 1000")
    with app.connect() as db:
        rows = db.execute(sql, (since,)).fetchall()
    return [dict(r) | {"done": bool(r["done"])} for r in rows]


def set_done(app: AppDb, feedback_id: int, done: bool) -> bool:
    """Mark one entry dealt with (or not). False if there is no such entry."""
    sql = "UPDATE feedback SET done=? WHERE id=?"
    with app.connect() as db:
        return bool(db.execute(sql, (int(done), feedback_id)).rowcount)
