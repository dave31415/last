"""Build data/theology.db from data/books/ (the master copy).

The database is derived and disposable: it is written to a temporary file
and renamed into place, so readers never see a half-built index.
"""

from __future__ import annotations

from st.index.database import IndexDb
from st.index import schema

import json
import os
import re
import sqlite3
import uuid
from pathlib import Path

from st import bible
from st.books import read_work, work_ids
from st.index import events, glossary, passages, people, places
from st.model import PAGE_MARKER, Node, strip_markers

CHUNK_WORDS = 500


def chunk_text(text: str, start_page: str | None) -> list[tuple[str, str | None]]:
    """Split a node's own text into ~CHUNK_WORDS-word chunks at paragraph
    boundaries, overlapping by one paragraph. Returns [(text, page)]."""
    paras: list[tuple[str, str | None]] = []
    page = start_page
    for p in re.split(r"\n\s*\n", text):
        p = p.strip()
        if not p:
            continue
        m = PAGE_MARKER.fullmatch(p)
        if m:
            page = m.group(1)
            continue
        # markers inside a paragraph: the paragraph starts on the earlier page
        inner = PAGE_MARKER.findall(p)
        paras.append((strip_markers(p).strip(), page))
        if inner:
            page = inner[-1]
    chunks: list[tuple[str, str | None]] = []
    i = 0
    while i < len(paras):
        words, j = 0, i
        while j < len(paras) and (words == 0 or words + len(paras[j][0].split()) <= CHUNK_WORDS):
            words += len(paras[j][0].split())
            j += 1
        chunks.append(("\n\n".join(p for p, _ in paras[i:j]), paras[i][1]))
        if j >= len(paras):
            break
        i = j - 1 if j - 1 > i else j     # one-paragraph overlap
    return chunks


def build(index_db: IndexDb, books_dir: Path, texts: Path, glossary_file: Path = glossary.GLOSSARY) -> dict:
    """Write the index from the works in books_dir and, from texts, the Bibles, the places, the
    people and the events (st.settings: index_db, books_dir, texts), and the glossary, whose
    quotations are checked against the works (glossary_file: data/glossary.yaml, or the tests'
    own): into a new file, put in place of the old one when it is complete."""
    tmp = index_db.path.with_suffix(".db.tmp")
    if tmp.exists():
        tmp.unlink()
    db = sqlite3.connect(tmp)
    db.executescript(schema.load("index"))
    stats = {}
    for wid in work_ids(books_dir):
        work = read_work(wid, books_dir)
        insert_works = "INSERT INTO works VALUES (?,?,?,?,?,?,?,?,?,?)"
        db.execute(insert_works, (work.id, work.author, work.title, work.year, work.tradition,
                    json.dumps(work.levels), work.page_note, work.category, work.short,
                    ",".join(work.tags)))
        seq = 0
        n_chunks = 0

        def add(node: Node, parent: Node | None, depth: int, ord_: int, titles: list[str]):
            nonlocal seq, n_chunks
            path_titles = titles + ([node.heading] if parent is not None else [])
            if parent is not None:
                seq += 1
                insert_nodes = "INSERT INTO nodes VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)"
                db.execute(
                    insert_nodes, (node.id, wid, parent.id, ord_, seq, depth, node.level, node.number, node.title,
                     node.heading, node.text, node.own_words, node.total_words,
                     node.page_start, node.page_end, None, node.kind, getattr(node, "file", None)))
                for k, (ct, pg) in enumerate(chunk_text(node.text, node.page_start)):
                    if not ct.strip():
                        continue
                    insert_chunks = "INSERT INTO chunks (node_id, ord, text, page) VALUES (?,?,?,?)"
                    cur = db.execute(insert_chunks, (node.id, k, ct, pg))
                    insert_chunks_fts = "INSERT INTO chunks_fts (rowid, path_titles, text) VALUES (?,?,?)"
                    db.execute(insert_chunks_fts, (cur.lastrowid, " › ".join(path_titles), ct))
                    n_chunks += 1
            for i, c in enumerate(node.children, 1):
                add(c, node, depth + 1, i, path_titles)

        add(work.root, None, 0, 0, [])
        stats[wid] = {"nodes": seq, "chunks": n_chunks, "words": work.root.total_words}
    insert_verses = "INSERT INTO verses (version, book_ord, book, chapter, verse, text) VALUES (?,?,?,?,?,?)"
    db.executemany(insert_verses, bible.verse_rows(texts))
    insert_verses_fts = "INSERT INTO verses_fts(verses_fts) VALUES ('rebuild')"
    db.execute(insert_verses_fts)
    select_verses = "SELECT count(*) FROM verses"
    stats["bibles"] = {"verses": db.execute(select_verses).fetchone()[0]}
    stats["passages"] = {"rows": passages.build(db)}      # which passage each commentary/sermon is on
    stats["places"] = {"rows": places.build(db, texts / "geo")}          # places in the Bible, for maps
    stats["people"] = {"rows": people.build(db, texts / "people")}          # people in the Bible, for family trees
    stats["events"] = {"rows": events.build(db, texts / "people", texts / "geo")}   # events and periods, for timelines
    stats["glossary"] = {"rows": glossary.build(db, glossary_file)}         # terms defined in the authors' words
    db.commit()
    insert_chunks_fts = "INSERT INTO chunks_fts(chunks_fts) VALUES ('optimize')"
    db.execute(insert_chunks_fts)
    sql = "ANALYZE"
    db.execute(sql)                 # statistics, so the query planner picks the indexes
    db.commit()
    db.close()
    db = sqlite3.connect(tmp)
    insert_meta = "INSERT INTO meta VALUES ('build_id', ?)"
    db.execute(insert_meta, (uuid.uuid4().hex,))
    db.commit()
    db.close()
    os.replace(tmp, index_db.path)
    return stats
