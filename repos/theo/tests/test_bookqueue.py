"""The book queue (theo.bookqueue): sections found, works merged, matched and ranked, the model
asked once per section."""

from theo import bookqueue as bq

CONV = """# Hell

---

## Is hell forever?

The answer.

**Sources**
- Strong

**Beyond your library** (from memory)
- C. S. Lewis, *The Great Divorce* (1945). Christopher Morgan and Robert Peterson, eds., *Hell
  Under Fire* (2004), would be a good addition.

<details><summary>Passages read</summary>
</details>

## And annihilationism?

**Beyond your library:** Morgan and Peterson, *Hell Under Fire: Modern Scholarship Reinvents
Eternal Punishment*, again. Owen's *Doctrine of Justification* is in your library.
"""

ANSWERS = {
    "Great Divorce": [{"author": "C. S. Lewis", "title": "The Great Divorce", "year": 1945, "topic": "hell"},
                      {"author": "Christopher Morgan and Robert Peterson, eds.", "title": "Hell Under Fire",
                       "year": 2004, "topic": "hell"}],
    "again": [{"author": "Christopher Morgan", "title": "Hell Under Fire: Modern Scholarship Reinvents",
               "year": None, "topic": "annihilationism"},
              {"author": "John Owen", "title": "The Doctrine of Justification by Faith", "year": 1677,
               "topic": "justification"}],
}


def _setup(tmp_path, monkeypatch, decisions=""):
    (tmp_path / "conv").mkdir()
    (tmp_path / "conv" / "2026-12-05-is-hell-forever.md").write_text(CONV)
    monkeypatch.setattr(bq, "IMPROVEMENTS", tmp_path)
    monkeypatch.setattr(bq, "QUEUE", tmp_path / "book-queue.md")
    monkeypatch.setattr(bq, "CACHE", tmp_path / ".cache.json")
    monkeypatch.setattr(bq, "DECISIONS", tmp_path / "decisions.yaml")
    (tmp_path / "decisions.yaml").write_text(decisions)
    asked = []

    def ask(text):
        asked.append(text)
        return next(v for k, v in ANSWERS.items() if k in text)
    return ask, asked


def test_sections_found():
    import tempfile
    from pathlib import Path
    with tempfile.TemporaryDirectory() as d:
        (Path(d) / "2026-12-05-x.md").write_text(CONV)
        found = bq.sections(Path(d))
    assert [day for day, _ in found] == ["2026-12-05", "2026-12-05"]
    assert "Great Divorce" in found[0][1] and "Passages read" not in found[0][1]


def test_queue_merges_ranks_and_asks_once(tmp_path, monkeypatch):
    ask, asked = _setup(tmp_path, monkeypatch)
    path, n, new, todo = bq.run(tmp_path, tmp_path / "conv", ask)
    assert (n, new) == (2, 2)
    text = path.read_text()
    # the two wordings of Hell Under Fire are one work, suggested twice, so it comes first
    first = text.split("## To consider")[1].split("\n")[4]
    assert "Hell Under Fire" in first and first.startswith("| 2 |") and "in copyright" in first
    assert "The Great Divorce" in text and "Suggested once (1)" in text
    # Owen is in the catalog, so it isn't queued
    assert "→ `owen_justification`" in text and todo == 2
    # a second run asks the model nothing
    bq.run(tmp_path, tmp_path / "conv", ask)
    assert len(asked) == 2


def test_decisions_take_works_off_the_list(tmp_path, monkeypatch):
    ask, _ = _setup(tmp_path, monkeypatch, decisions='"C. S. Lewis: The Great Divorce":\n  status: rejected\n'
                                                     '  note: In copyright, and fiction.\n')
    _, _, _, todo = bq.run(tmp_path, tmp_path / "conv", ask)
    text = (tmp_path / "book-queue.md").read_text()
    assert todo == 1 and "**rejected:** C. S. Lewis, *The Great Divorce*" in text


def test_key_and_status():
    assert bq.same_work(("Christopher Morgan and Robert Peterson, eds.", "Hell Under Fire"),
                        ("Christopher Morgan", "Hell Under Fire: Modern Scholarship Reinvents Eternal Punishment"))
    assert not bq.same_work(("John Owen", "Of Temptation"), ("John Owen", "Of the Mortification of Sin"))
    assert bq.Work("x", "y", 1794).status.startswith("public domain")
    assert bq.Work("x", "y", 2004).status == "in copyright"
    assert bq._parse('Here: {"books": [{"author": "A", "title": "T"}]}') == [{"author": "A", "title": "T"}]
    assert bq._parse("no json") == []


def test_ccel_match():
    titles = [{"ccel": "fisher_e/marrow", "title": "Marrow of Modern Divinity", "author": "Edward Fisher"},
              {"ccel": "x/y", "title": "Marrow of Modern Divinity", "author": "Edward Fisher", "language": "Dutch"}]
    assert bq.ccel_match("Edward Fisher", "The Marrow of Modern Divinity", titles) == "fisher_e/marrow"
    assert bq.ccel_match("Thomas Boston", "The Marrow of Modern Divinity", titles) is None
