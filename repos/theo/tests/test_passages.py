"""Which passage a commentary heading is on (st.index.passages._refs)."""

from st.index.passages import _refs


def refs(heading: str, book: str | None = None) -> list[str]:
    return [str(r) for r in _refs(heading, None, book, False)]


def test_a_passage_in_brackets_wins_over_the_chapter_number():
    # George Adam Smith's chapters are essays on the passage he names, not Isaiah's chapters
    assert refs("Chapter II. The Three Jerusalems (Isaiah 2–4)", "Isaiah") == ["Isaiah 2–4"]
    assert refs("Chapter XI. Drifting to Egypt (Isaiah 20; Isaiah 21:1–10; Isaiah 38–39)") == [
        "Isaiah 20", "Isaiah 21:1–10", "Isaiah 38–39"]


def test_a_chapter_heading_without_a_book_is_on_nothing():
    assert refs("Chapter VII. The Messiah") == []


def test_headings_already_understood_are_unchanged():
    assert refs("Romans 8:28-30") == ["Romans 8:28–30"]
    assert refs("Matthew 5:1–12; Luke 6:20–26") == ["Matthew 5:1–12", "Luke 6:20–26"]
    assert refs("Chapter VIII", "Romans") == ["Romans 8"]
    assert refs("The Sacred Oblations (Lev. 24:5-9)") == ["Leviticus 24:5–9"]


# ---- a book's introductions (st.index.passages.book_intros, dictionary_entries, sections)

from st.index import passages  # noqa: E402
from st.index.database import IndexDb  # noqa: E402
from st.settings import load  # noqa: E402


def _db(hidden=frozenset()):
    return IndexDb(load().index_db).connect(hidden)


def test_a_book_s_introductions_are_what_comes_before_its_first_chapter(tmp_path):
    none = tmp_path / "none.yaml"
    # Calvin's Argument, not his translator's preface; Henry's and JFB's Introduction under "Romans"
    assert passages.book_intros(_db(), "Romans", none) == ["calvin_romans.x4", "henry_nt.x4.x1", "jfb.x11.x6.x1"]
    assert passages.book_intros(_db({"calvin_romans"}), "Romans", none) == ["henry_nt.x4.x1", "jfb.x11.x6.x1"]
    assert passages.book_intros(_db(), "Genesis", none) == []


def test_introductions_the_rule_misses_are_listed_by_hand(tmp_path):
    listed = tmp_path / "book_intros.yaml"
    listed.write_text("Romans:\n  add: [calvin_romans.x2, no_such.node]\n")
    assert passages.book_intros(_db(), "Romans", listed)[-1] == "calvin_romans.x2"   # unknown IDs dropped
    assert "no_such.node" not in passages.book_intros(_db(), "Romans", listed)


def test_a_preface_by_another_hand_is_not_the_author_s():
    assert passages._anothers("Gallars' Preface to the Reader")
    assert passages._anothers("Arthur Golding's Epistle Dedicatory")
    assert not passages._anothers("Calvin's Preface")
    assert not passages._anothers("The Author's Preface")
    assert not passages._anothers("The Argument")


def test_dictionary_entries_on_a_book():
    assert passages.dictionary_entries(_db(), "Romans") == ["easton.r.romans_epistle_to_the"]
    assert passages.dictionary_entries(_db({"easton"}), "Romans") == []


def test_a_commentator_s_sections_of_a_book():
    assert passages.sections(_db(), "Romans")[0] == ("Romans 1:1–17", "Introduction.")
    assert passages.sections(_db({"jfb"}), "Romans") == []
    assert passages._abbreviates("Mt", "Matthew") and passages._abbreviates("Php", "Philippians")
    assert not passages._abbreviates("Ge", "Exodus") and not passages._abbreviates("Mk", "Matthew")
