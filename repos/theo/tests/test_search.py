"""The library search on the Sources page (theo.search, GET /api/search) and its excerpts
(st.excerpt), on the fixture library (no vectors: plain words are searched by keywords)."""

from __future__ import annotations

from fastapi.testclient import TestClient

from st import excerpt as X
from st import licence
from st.index.database import IndexDb
from st.index import vectors as V
from st.render import node_markdown
from st.settings import load
from theo import accounts
from theo import search as S
from theo.routes.auth import LOCAL_OWNER
from tests.theo_app import app, app_db, configure, state

OWEN = ("Do you *mortify*; do you make it your daily work; be always at it whilst you live; cease not "
        "a day from this work; be killing sin or it will be killing you.[^3] Your being dead with Christ "
        "virtually, your being quickened with him, will not excuse you from this work. And our Saviour "
        "tells us how his Father deals with every branch in him that beareth fruit, every true and "
        "living branch.")


def marked(e: X.Excerpt) -> list[str]:
    return [e.text[a:b] for a, b in e.marks]


# ------------------------------------------------------------------ excerpts

def test_an_excerpt_is_cut_round_the_best_sentence_with_the_matches_marked():
    e = X.excerpt(OWEN, X.parse("the fruit of every branch"), words=30)
    assert e.text == ("… And our Saviour tells us how his Father deals with every branch in him that "
                      "beareth fruit, every true and living branch.")
    assert marked(e) == ["every", "branch", "fruit", "every", "branch"]
    assert e.anchor == "And our Saviour tells us how his Father"


def test_an_excerpt_matches_other_forms_of_a_word_and_leaves_out_markup():
    e = X.excerpt(OWEN, X.parse("mortification as a daily duty"))
    assert e.text.startswith("Do you mortify; do you make it your daily work;")   # no *emphasis* or [^3]
    assert "[^3]" not in e.text and e.text.endswith(" …")
    assert marked(e) == ["mortify", "daily"]                       # 'as' and 'a' are never marked


def test_a_quoted_phrase_is_marked_as_a_phrase():
    e = X.excerpt(OWEN, X.parse('"daily work"'))
    assert marked(e) == ["daily work"]
    assert X.parse('"daily work').phrases == [["daily", "work"]]  # a quotation mark left open
    assert X.fts(X.parse('"daily work" (mortify) OR')) == '"daily work" AND "mortify"'


def test_an_excerpt_without_a_match_is_the_start():
    e = X.excerpt(OWEN, X.parse("zzz"), words=5)
    assert (e.text, e.marks) == ("Do you mortify; do you …", [])


# ------------------------------------------------------------------ the route

def test_plain_words_find_passages_grouped_by_work_best_first():
    r = TestClient(app).get("/api/search", params={"q": "justification"}).json()
    assert r["kind"] == "library" and not r["exact"]
    hits = r["hits"]
    assert hits and {"work_id", "author", "title", "year", "node_id", "path", "page", "snippet",
                     "chunk_id", "anchor", "cite"} <= set(hits[0])
    first = [h["work_id"] for h in hits]
    assert first == sorted(first, key=first.index)             # each work's hits together
    h = next(h for h in hits if h["node_id"] == "hodge.vol3.part3.ch17.s2")
    assert h["path"][-1] == "§ 2. Justification is a Forensic Act" and h["page"]
    assert "justification" in [h["snippet"]["text"][a:b].lower() for a, b in h["snippet"]["marks"]]


def test_shelf_author_and_work_narrow_the_search():
    c = TestClient(app)
    works = lambda **p: {h["work_id"] for h in c.get("/api/search", params={"q": "comfort", **p}).json()["hits"]}  # noqa: E731
    assert works(shelf="standards") <= {"hc", "creeds", "wsc1647"}
    assert works(author="Zacharias Ursinus and Caspar Olevianus") == {"hc"}
    assert works(work="hc", k=10) == {"hc"}
    assert works(within="hc.ld1") == {"hc"}


def test_quoted_words_are_searched_by_keywords_without_the_embeddings(monkeypatch):
    monkeypatch.setattr(V, "available", lambda path: True)
    monkeypatch.setattr(V, "hybrid_search", lambda *a, **k: (_ for _ in ()).throw(AssertionError("embedded")))
    r = TestClient(app).get("/api/search", params={"q": '"faithful Saviour"'}).json()
    assert r["exact"] and [h["node_id"] for h in r["hits"]] == ["hc.ld1.q1"]
    inside = TestClient(app).get("/api/search", params={"q": '"faithful Saviour"', "within": "hc"}).json()
    assert inside["hits"][0]["node_id"] == "hc.ld1.q1" and inside["hits"][0]["chunk_id"]
    left_open = TestClient(app).get("/api/search", params={"q": '"faithful Saviour', "within": "hc"}).json()
    assert [marked(X.Excerpt(h["snippet"]["text"], h["snippet"]["marks"], "")) for h in left_open["hits"]] \
        == [["faithful Saviour"]]


def test_a_bible_reference_alone_goes_to_the_reader_unless_searched_for():
    c = TestClient(app)
    assert c.get("/api/search", params={"q": "rom 8 28"}).json() == {"kind": "reference", "query": "rom 8 28",
                                                                    "ref": "Romans 8:28"}
    r = c.get("/api/search", params={"q": "Rom 8:28", "text": True}).json()
    assert r["kind"] == "library"
    assert {"henry_nt.x4.ch8.v26-28", "calvin_romans.ch8.x9.v28"} <= {h["node_id"] for h in r["hits"]}
    assert S.reference("Ruth") is None and S.reference("1689 confession") is None


def test_the_bible_shelf_searches_the_readers_bible():
    r = TestClient(app).get("/api/search", params={"q": "shepherd", "shelf": "bible", "version": "kjv"}).json()
    assert r["kind"] == "bible" and r["verses"]
    assert all("shepherd" in v["snippet"]["text"].lower() for v in r["verses"])
    assert TestClient(app).get("/api/search", params={"q": "x", "shelf": "bible", "version": "niv"}).status_code == 400


def test_hidden_works_are_left_out_for_a_friend(monkeypatch, tmp_path):
    configure(monkeypatch, auth=True, data=tmp_path)
    real = licence.hidden
    monkeypatch.setattr(licence, "hidden", lambda owner: real(owner) | (set() if owner else {"hc"}))
    for name, role in (("owner", "owner"), ("anna", "friend")):
        accounts.create_user(app_db(), name, name.title(), "correct horse battery", role)
    def found(name):
        c = TestClient(app)
        c.post("/api/login", json={"username": name, "password": "correct horse battery"})
        return {h["work_id"] for h in c.get("/api/search", params={"q": "comfort", "shelf": "standards"}).json()["hits"]}
    assert "hc" in found("owner") and "wsc1647" not in found("owner")      # the PCA text stands in for it
    assert "hc" not in found("anna")


def test_searches_are_counted_and_limited_but_use_up_no_questions(monkeypatch, tmp_path):
    configure(monkeypatch, data=tmp_path)
    state.searches_made.clear()
    c = TestClient(app)
    assert c.get("/api/search", params={"q": "grace"}).status_code == 200
    assert accounts.questions_today(app_db(), LOCAL_OWNER) == 0
    assert S.counts(app_db()) == {LOCAL_OWNER.id or 0: 1}
    made: dict = {}
    assert all(S.allowed(made, 7, now=100.0) for _ in range(S.PER_MINUTE))
    assert not S.allowed(made, 7, now=100.0)
    assert S.allowed(made, 7, now=161.0)                        # a minute later
    state.searches_made.clear()


def test_a_long_passage_opens_where_the_search_found_it():
    db = IndexDb(load().index_db).connect()
    node = "hodge.vol3.part3.ch17.s2"
    late = "In opposition to this doctrine"
    md = node_markdown(db, node, max_words=40, header=False, at=late)
    assert md.startswith("[starts partway through,") and late in md
    assert late not in node_markdown(db, node, max_words=40, header=False)
    chunk = S.library(db, "Romanists confound", within=node)["hits"][0]["chunk_id"]
    r = TestClient(app).get(f"/api/node/{node}", params={"chunk": chunk}).json()
    assert "Romanists confound" in r["markdown"]
