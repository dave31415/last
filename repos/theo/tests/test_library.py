"""Tests for the `st` library on the fixture library (tests/fixtures): the master copy, chunking,
citations, search, Bible references and the CLI commands."""

from __future__ import annotations

import pytest
from typer.testing import CliRunner

from st.bible import book_name, parse
from st.index.database import IndexDb
from st.books import read_work, write_work
from st.cli import app as st_app
from st.index import query as Q
from st.index.build import chunk_text
from st.settings import load


@pytest.fixture(scope="module")
def db():
    return IndexDb(load().index_db).connect()


# ------------------------------------------------------------------ the master copy

def test_write_then_read_gives_the_same_tree(tmp_path):
    work = read_work("hodge", load().books_dir)
    write_work(work, tmp_path)
    again = read_work("hodge", tmp_path)
    flat = lambda w: [(n.id, n.level, n.number, n.title, n.text, n.page_start, n.page_end) for n in w.root.walk()]
    assert flat(again) == flat(work)
    assert (again.author, again.category, again.short) == (work.author, work.category, work.short)


def test_chunks_carry_their_page():
    text = "<!-- p.10 -->\n\none two\n\nthree <!-- p.11 --> four\n\nfive six"
    assert chunk_text(text, "9") == [("one two\n\nthree  four\n\nfive six", "10")]
    long = "\n\n".join(f"para {i} " + "w " * 200 for i in range(5))
    chunks = chunk_text(long, "1")                  # two paragraphs a chunk, overlapping by one
    assert [c.split()[1] for c, _ in chunks] == ["0", "1", "2", "3"]


# ------------------------------------------------------------------ citations

CITES = {
    "hodge.vol3.part3.ch17.s2": "Hodge, ST III Pt III ch. XVII § 2, p. 118",       # classic style
    "hc.ld1.q1": "HC Q. 1 (LD 1)",                                                 # confessional
    "hc.ld1": "HC Lord’s Day 1",
    "creeds.nicene": "The Nicene Creed (381)",
    "calvin_romans.ch8.x9.v28": "Calvin on Romans 8:28",                          # commentary passage
    "calvin_romans.ch8.x9": "Calvin on Romans 8:28–30",
    "calvin_romans.ch8": "Calvin, Romans ch. 8",
    "henry_nt.x4.ch8.v26-28": "Henry on Romans 8:26–28, p. 363",
    "henry_nt.x4.ch8": 'Henry, Commentary "Romans" ch. VIII, p. 363',
    "spurgeon_mtp.v3.s159": "Spurgeon, NPSP 3, No. 159, pdf p. 1",                # sermon
    "spurgeon_mtp.v3.s159.i": "Spurgeon, NPSP 3, No. 159 I, pdf p. 1",
}


@pytest.mark.parametrize("node,expected", CITES.items())
def test_cite(db, node, expected):
    assert Q.cite(db, node) == expected


def test_cite_with_a_page(db):
    assert Q.cite(db, "hodge.vol3.part3.ch17.s2", "121") == "Hodge, ST III Pt III ch. XVII § 2, p. 121"


def test_source_lines(db):
    assert Q.source_line(db, "hodge.vol3.part3.ch17.s2") == (
        "Charles Hodge, *Systematic Theology* — Volume III › Part III. Soteriology (continued) › "
        "Chapter XVII. Justification › § 2. Justification is a Forensic Act (pp. 118–134)")
    assert Q.source_line(db, "hc.ld1.q1") == (
        "*The Heidelberg Catechism* — Lord’s Day 1 › Q. 1. What is thy only comfort in life and death? "
        "(HC Q. 1 (LD 1))")
    assert Q.source_line(db, "spurgeon_mtp.v3.s159") == (
        "C. H. Spurgeon, *New Park Street Pulpit* 3, No. 159, “The True Christian’s Blessedness” "
        "(Romans 8:28) (pdf pp. 1–9)")


# ------------------------------------------------------------------ search

def test_keyword_search(db):
    hits = Q.search(db, "justification")
    assert hits[0].node_id == "hodge.vol3.part3.ch17.s2"
    assert [h.node_id for h in Q.search(db, "only comfort", categories=["standards"])][:1] == ["hc.ld1.q1"]
    assert all(h.work_id == "hc" for h in Q.search(db, "comfort", works=["hc"]))
    assert all(h.node_id.startswith("hc.ld2") for h in Q.search(db, "misery", within="hc.ld2"))


def test_search_per_work_limit(db):
    hits = Q.search(db, "Romans", k_per_work=1)
    works = [h.work_id for h in hits]
    assert len(works) == len(set(works))


def test_reference_search_lists_what_is_on_the_passage_first(db):
    hits = Q.search(db, "Rom 8:28")
    assert [h.node_id for h in hits[:3]] == [
        "calvin_romans.ch8.x9.v28", "henry_nt.x4.ch8.v26-28", "spurgeon_mtp.v3.s159"]
    assert hits[2].snippet == "on this text: Romans 8:28"


def test_find(db):
    total, rows = Q.find(db, '"faithful Saviour"', "hc")
    assert total == 1 and rows[0][0] == "hc.ld1.q1"
    assert Q.find(db, "faithful", "all")[0] >= 1
    assert Q.find(db, "faith", "hc", whole_words=True)[0] < Q.find(db, "faith", "hc")[0]


# ------------------------------------------------------------------ Bible references

@pytest.mark.parametrize("ref,expected", [
    ("Rom. 5:12-21", ["Romans 5:12–21"]),
    ("1 Cor 13", ["1 Corinthians 13"]),
    ("John 3:16, 18; 4:24", ["John 3:16", "John 3:18", "John 4:24"]),
    ("Gen 1:1-2:3", ["Genesis 1:1–2:3"]),
    ("Ps. 23.1", ["Psalm 23:1"]),
    ("Isa 52-53", ["Isaiah 52–53"]),
    # a list that changes book (study mode writes these)
    ("John 15:5; 1 Cor. 6:17; Gal. 2:20", ["John 15:5", "1 Corinthians 6:17", "Galatians 2:20"]),
    ("Isa 52-53; Phil 2:5-11, 9", ["Isaiah 52–53", "Philippians 2:5–11", "Philippians 2:9"]),
    ("Rom 8:28, 1 Pet 1:2", ["Romans 8:28", "1 Peter 1:2"]),
    ("1 John 1:9; 2:1", ["1 John 1:9", "1 John 2:1"]),
])
def test_parse(ref, expected):
    assert [str(r) for r in parse(ref)] == expected


def test_parse_rejects():
    for bad in ["Hezekiah 3:1", "justification", "Rom x:y"]:
        with pytest.raises(ValueError):
            parse(bad)
    assert book_name("First Peter") == "I Peter" and book_name("Philipp") == "Philippians"
    assert book_name("Jude") == "Jude" and book_name("jud") == "Judges"


def test_verses(db):
    rows = Q.verses(db, parse("Rom 8:28-30")[0], "kjv")
    assert [r["verse"] for r in rows] == [28, 29, 30]
    assert "work together for good" in rows[0]["text"]
    assert Q.bible_search(db, "shepherd", ["kjv"])[0]["book"] == "Psalms"


# ------------------------------------------------------------------ the CLI

runner = CliRunner()


@pytest.mark.parametrize("args,expect", [
    (["search", "justification"], "hodge.vol3.part3.ch17.s2"),
    (["read", "hc.ld1.q1"], "faithful Saviour"),
    (["toc", "hc"], "hc.ld1"),
    (["cite", "calvin_romans.ch8.x9.v28"], "Calvin on Romans 8:28"),
    (["sources", "hc.ld1.q1"], "Heidelberg Catechism"),
    (["verse", "Rom 8:28", "-v", "kjv"], "work together for good"),
    (["commentary", "Rom 8:28"], "calvin_romans.ch8.x9.v28"),
    (["find", "faithful", "--within", "hc"], "hc.ld1.q1"),
    (["near", "hc.ld1.q1"], "hc.ld1.q2"),
    (["works"], "hodge"),
])
def test_cli(args, expect):
    r = runner.invoke(st_app, args, obj=load())
    assert r.exit_code == 0, r.output
    assert expect in r.output


def test_cli_unknown_node():
    r = runner.invoke(st_app, ["read", "no.such.node"], obj=load())
    assert r.exit_code != 0 and "No such node" in r.output


def test_citation_style_comes_from_the_work_then_its_shelf(db):
    from st.cite import style
    work = lambda wid: db.execute("SELECT * FROM works WHERE id=?", (wid,)).fetchone()
    assert [style(work(w)) for w in ("hodge", "hc", "creeds", "spurgeon_mtp", "henry_nt")] == \
        ["classic", "confessional", "confessional", "sermon", "divisions"]


def test_hidden_works_disappear_everywhere(monkeypatch):
    db = IndexDb(load().index_db).connect({"hc"})
    assert db.execute("SELECT count(*) FROM nodes WHERE work_id='hc'").fetchone()[0] == 0
    assert db.execute("SELECT count(*) FROM main.nodes WHERE work_id='hc'").fetchone()[0] > 0
    assert "hc" not in [w["id"] for w in Q.works(db)]
    with pytest.raises(Exception, match="No such node"):
        Q.get(db, "hc.ld1.q1")
    monkeypatch.setenv("ST_HIDE", "hc,calvin_romans")              # what Theo sets for a chat
    settings = load()
    assert settings.hidden == {"hc", "calvin_romans"}
    db = IndexDb(settings.index_db).connect(settings.hidden)
    assert not {h.work_id for h in Q.search(db, "comfort")} & {"hc"}
    assert [h.node_id for h in Q.search(db, "Rom 8:28")][:2] == ["henry_nt.x4.ch8.v26-28", "spurgeon_mtp.v3.s159"]
    r = runner.invoke(st_app, ["read", "hc.ld1.q1"], obj=settings)
    assert r.exit_code == 1 and "No such node" in r.output
    with pytest.raises(ValueError):
        IndexDb(load().index_db).connect({"x'; DROP TABLE nodes; --"})


def test_a_reference_nothing_is_written_on_falls_back_to_its_words(db):
    assert Q.search(db, "Obadiah 1:3") == []                  # no source cites it: searched as words, none found


def test_a_work_and_the_figures_for_the_sources_page(db):
    w = Q.works(db)[0]
    assert Q.work(db, w["id"])["title"] == w["title"]
    assert Q.work(db, "no-such-work") is None
    stats = Q.work_stats(db)
    assert stats.words[w["id"]] > 0
    assert set(stats.words) <= {x["id"] for x in Q.works(db)}
    assert isinstance(Q.build_id(db), str)


def test_a_hidden_work_has_no_row_and_no_figures():
    index = load().index_db
    wid = Q.works(IndexDb(index).connect())[0]["id"]
    hidden = IndexDb(index).connect(frozenset({wid}))
    assert Q.work(hidden, wid) is None
    assert wid not in Q.work_stats(hidden).words


def test_the_names_a_reference_may_use():
    from st.bible import book_names
    names = book_names()
    assert "1 cor" in names["aliases"] and "romans" in names["full"]
    assert "i corinthians" in names["full"]               # as the books are named in the data
