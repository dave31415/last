"""What the importers make of small made-up sources, kept in tests/golden/importers/.

These pin today's behaviour of the parsing code in st.ingest (ThML books and commentaries, the
PDF text functions, Spurgeon's sermon headers) so that it can be reorganised safely. Record again
after an intended change, and review the diff:

    uv run pytest tests/test_importers.py --update-golden

They cover the code paths, not the real books: for those, re-ingest the library and compare
data/books/ before and after.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from st.books import write_work
from st.ingest import pdf, spurgeon, thml

GOLDEN = Path(__file__).resolve().parent / "golden" / "importers"


@pytest.fixture
def unchanged(request: pytest.FixtureRequest):
    """unchanged(name, text): `text` is what was recorded under that name."""
    def check(name: str, text: str) -> None:
        file = GOLDEN / f"{name}.txt"
        if request.config.getoption("--update-golden"):
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(text, encoding="utf-8")
            return
        assert file.exists(), f"nothing recorded for {name!r}: run with --update-golden"
        assert text == file.read_text(encoding="utf-8")
    return check


def _written(work, tmp_path: Path) -> str:
    """The work as `st ingest` writes it: every file, with its path."""
    write_work(work, tmp_path)
    files = sorted(p for p in tmp_path.rglob("*") if p.is_file())
    return "".join(f"════ {p.relative_to(tmp_path)}\n{p.read_text(encoding='utf-8')}\n" for p in files)


def _json(value) -> str:
    return json.dumps(value, indent=1, ensure_ascii=False, default=str) + "\n"


# ------------------------------------------------------------------ ThML (CCEL)

BOOK = """<ThML><ThML.head><title>A Book</title></ThML.head><ThML.body>
<div1 title="Title Page"><p>A BOOK <pb n="i"/> by An Author</p></div1>
<div1 title="Preface" id="ii"><p>Why I wrote it.<note>For my <i>students</i>.</note></p></div1>
<div1 title="BOOK FIRST. OF THE KNOWLEDGE OF GOD" id="iii">
  <pb n="1"/>
  <h2>Book First. Of the Knowledge of God</h2>
  <p>An opening <span class="italic">word</span> before the chapters.</p>
  <div2 title="Chapter 1. The Connection" id="iii.i">
    <p>Our wisdom consists of two parts.<note>Calvin, <em>Inst.</em> 1.1.1.</note> They are joined<br/>by many ties.</p>
    <pb n="2"/>
    <blockquote><p>Know thyself.</p><p>And know God.</p></blockquote>
    <ul><li>first</li><li>second <i>thing</i></li></ul>
    <h3>A Lesser Heading</h3>
    <p>Text <pb n="3"/> across a page.<note>A second note.</note></p>
    <div3 title="I. THE FIRST POINT"><p>Point one.</p></div3>
    <div3 title="II. The second point."><p>Point two.</p></div3>
    <div3 title="An unnumbered aside"><p>Aside.</p></div3>
  </div2>
  <div2 title="Chapter 2. What it is to Know God" id="iii.ii">
    <p>Lead text of the chapter.</p>
    <p>I. FIRST HEAD.</p>
    <p>Under the first head.<note>Note under a head.</note></p>
    <p>II. SECOND HEAD.</p>
    <p>Under the second head.</p>
  </div2>
  <div2 title="Chapter 2. A repeated number"><p>Same number again.</p></div2>
  <div2 title="Wrongly Titled" id="iii.iv"><p>Retitled by its id.</p></div2>
  <div2 title="Advertisements of other books"><p>Skipped by the catalog entry.</p><pb n="9"/></div2>
</div1>
<div1 title="Lecture IV. On Prayer"><div class="wrap"><p>Inside a plain wrapper.</p><pb n="10"/><p>Next page.</p></div></div1>
<div1 title="first things"><p>A bare ordinal word is not a number.</p></div1>
<div1 title="A">
  <glossary>
    <term>Aaron</term><def><p>Brother of Moses.<note>Exod. 4:14.</note></p><p>The first high priest.</p></def>
    <term>Aaron</term><def>A second entry of the same name.</def>
    <term>1 Chronicles</term><def><p>A book.</p></def>
  </glossary>
</div1>
<div1 title="Indexes"><p>Index of Scripture.</p></div1>
</ThML.body></ThML>
"""

COMMENTARY = """<ThML><ThML.body>
<div1 title="Commentary on Romans">
 <div2 title="Translator's Preface"><p>Of the translation.</p></div2>
 <div2 title="Chapter 8">
  <p>An introduction to the chapter.</p>
  <div3 title="Romans 8:28-30">
   <p>28. And we know that all things work together.</p>
   <scripCom type="Commentary" passage="Ro 8:28" osisRef="Bible:Rom.8.28"/>
   <div class="Commentary" id="Bible:Rom.8.28"><p>On verse 28.<note>A note on it.</note></p></div>
   <div class="Commentary" id="Bible:Rom.8.29-Rom.8.30"><p>On verses 29 and 30.</p></div>
   <div class="Commentary" id="Bible:Rom.8.28"><p>On verse 28 again.</p></div>
   <p><scripCom type="Commentary" osisRef="Bible:Rom.8.31-Rom.9.2"/></p>
   <div class="Commentary"><p>Filed under the marker before it.</p></div>
   <div class="Commentary" id="Bible:Rom.9"><p>On a whole chapter.</p></div>
  </div3>
  <div3 title="No passage">
   <div class="Commentary" id="x.y"><p>No reference: stays with the division.</p></div>
  </div3>
 </div2>
</div1>
</ThML.body></ThML>
"""

TABLE = """<ThML><ThML.body>
<div1 title="The Creeds"><p>Introduction.</p></div1>
<div1 title="The Formula">
 <p>Before the table.</p>
 <table>
  <tr><td>Latin lead</td><td>English lead.</td></tr>
  <tr><td>ARTICULUS I.</td><td>ARTICLE I.</td></tr>
  <tr><td>Latine</td><td><p>First paragraph.</p><p>Second paragraph.</p></td></tr>
  <pb n="94"/>
  <tr><td>ARTICULUS II.</td><td>ARTICLE II,</td></tr>
  <tr><td>Latine</td><td>Plain <i>cell</i> text.</td></tr>
  <tr><td></td><td> </td></tr>
 </table>
</div1>
</ThML.body></ThML>
"""


def _thml(tmp_path: Path, source: str, **spec) -> str:
    src = tmp_path / "book.xml"
    src.write_text(source, encoding="utf-8")
    work = thml.build(thml.Spec(src, "book", "An Author", "A Book", 1850, "Reformed", "theology/systematic",
                                short="Book", **spec))
    return _written(work, tmp_path / "out")


def test_thml_book(tmp_path, unchanged):
    unchanged("thml-book", _thml(tmp_path, BOOK, levels=["Book", "Chapter", "Section"],
                                 retitle={"iii.iv": "Chapter 4. Rightly Titled"}, skip=["^advertisements"],
                                 sections=r"([IVX]+)\.\s+([A-Z][A-Z ]+)\."))


def test_thml_commentary(tmp_path, unchanged):
    unchanged("thml-commentary", _thml(tmp_path, COMMENTARY, levels=["Chapter", "Section"], commentary=True))


def test_thml_commentary_markup_in_an_ordinary_book(tmp_path, unchanged):
    unchanged("thml-commentary-off", _thml(tmp_path, COMMENTARY, levels=["Chapter", "Section"]))


def test_thml_parallel_column_table(tmp_path, unchanged):
    unchanged("thml-table", _thml(tmp_path, TABLE, levels=["Part", "Article"],
                                  split_table={"The Formula": r"ARTICLE [IVX]+[.,]"}))


def test_thml_numbers_in_titles(unchanged):
    titles = ["BOOK FIRST. OF THE KNOWLEDGE OF GOD", "Chapter 3.", "Lecture IV. On Prayer", "IX. The Ninth",
              "Question. 2 - The existence of God", "chap. xii: Of Faith", "first things", "Part Tenth",
              "12", "C", "Introduction", "Sermon 7—The Seventh", "Section iiii. Bad Roman"]
    unchanged("thml-numbers", _json({t: thml._number(t) for t in titles}))


def test_thml_osis_references(unchanged):
    refs = ["Bible:Acts.1.1-Acts.1.5 Bible:Luke.6.20-Luke.6.26", "Bible:Acts.1", "Bible:Rom.1.1-5",
            "Bible:Rom.8.31-Rom.9.2", "Bible:Phlm.1.1", "Bible:Song.2", "Bible:Rev.22.20", "Bible:1Cor.13.1",
            "Bible:Nope.1.1", "x.y", ""]
    unchanged("thml-osis", _json({r: [str(x) for x in thml.osis_refs(r)] for r in refs}))


# ------------------------------------------------------------------ PDF text

PAGE_1 = """Chapter 1
The Doctrine of the Word
of God
What are the different forms of the Word of God?
The phrase "the Word of God" has several mean-
ings in the Bible. It is helpful to distin-
guish them at the start of this study.1 The
Son of God is sometimes called the Word.
A short line.
A. The Word as a Person
Sometimes the Bible refers to the Son of God as “the Word
of God.”2 This usage is not common.

1
1. See also chapter 2. It continues on
a second line. 12
2. John 1:1.
"""

PAGE_2 = """B. The Word as Speech
God's decrees are powerful words that cause things to hap-
pen. For example, "Let there be light."

God also speaks to people directly.
"""

PAGE_3 = """Chapter 2
The Canon
What belongs in the Bible?
"""


def test_pdf_lines_and_footnotes(unchanged):
    body, notes = pdf.split_footnotes(pdf.normalize(PAGE_1))
    unchanged("pdf-text", _json({
        "normalize": pdf.normalize("ofﬁce re­ﬂects café"),
        "body": body, "notes": notes,
        "join_lines": pdf.join_lines(body),
        "no footnotes": pdf.split_footnotes(PAGE_2),
        "norm_key": [pdf.norm_key(s) for s in ("A. The Word — as a Person", "Défense  2", "")],
        "keys": {t: pdf._keys(t) for t in ("Chapter 1 The Doctrine of the Word of God", "G. Hell", "Hell",
                                          "B. The Word as Speech 3", "Part IV. Sin")},
    }))


def test_pdf_assemble(unchanged):
    pages = [pdf.split_footnotes(p)[0] for p in (PAGE_1, PAGE_2, PAGE_3)]
    heads = [pdf.Head(1, "Chapter 1 The Doctrine of the Word of God"), pdf.Head(1, "A. The Word as a Person"),
             pdf.Head(2, "B. The Word as Speech"), pdf.Head(2, "C. A Heading That Is Not There"),
             pdf.Head(3, "Chapter 2 The Canon", find=False)]
    texts, missing = pdf.assemble(pages, heads, 4, label=lambda p: str(p + 40))
    finished = [pdf.finish(t) for t in texts]
    notes = pdf.split_footnotes(PAGE_1)[1]
    unchanged("pdf-assemble", _json({"texts": texts, "missing": missing, "finished": finished,
                                     "with footnotes": pdf.attach_footnotes(finished[0] + "\n\n" + finished[1], notes)}))


# ------------------------------------------------------------------ Spurgeon's sermons

SERMON = """Sermon #159

The New Park Street Pulpit

1

THE TRUE CHRISTIAN’S BLESSEDNESS
NO. 159
A SERMON
DELIVERED ON SABBATH MORNING, OCTOBER 18, 1857,
BY THE REV. C. H. SPURGEON,
AT THE MUSIC HALL, ROYAL SURREY GARDENS.

“We know that all things work together for good to them that love God,
to them who are the called according to His purpose.”
Romans 8:28.
(Another sermon on this text is No. 2, Volume 1.)

WE have here the description of a true Christian.

I. First, let us consider THE CHARACTER OF THE CHRISTIAN. He loves God.
Volume 3

1

"""

SECOND_PAGE = """2

The True Christian’s Blessedness

Sermon #159

Romans—we are obliged, as long as we use terms and words—to say so.
Volume 3
"""

LETTER = """THE METROPOLITAN TABERNACLE PULPIT VOL. 30
A LETTER FROM MR. SPURGEON
NO. 1800
MENTONE, JANUARY 1885

Dear friends, I am still unwell.
"""

BY_ANOTHER = """A WORD IN SEASON
NO. 3001
AN ADDRESS
DELIVERED BY THE REV. J. A. SMITH,
AT THE METROPOLITAN TABERNACLE, NEWINGTON.
“Be of good cheer.”
John 16:33.
"""


def _header(page: str) -> dict:
    try:
        meta, rest = spurgeon._header(spurgeon._strip_page(page))
    except ValueError as e:
        return {"error": f"{type(e).__name__}: {e}"}
    return {"meta": meta, "rest": rest}


def test_spurgeon_header(unchanged):
    unchanged("spurgeon-header", _json({
        "stripped": spurgeon._strip_page(SERMON), "second page": spurgeon._strip_page(SECOND_PAGE),
        "sermon": _header(SERMON), "letter": _header(LETTER), "by another": _header(BY_ANOTHER),
        "no number": _header("JUST A TITLE\nSome text.\n"),
        "numbers": {s: bool(spurgeon.NUMBER.match(s)) and spurgeon.NUMBER.match(s).groups()
                    for s in ("NO. 1000", "NO 1406", "N0. 165", "NOS. 141-142", "NO. 1451A", "NO. 388-A",
                              "SERMON NO. 2001-A", "NOTE 1")},
        "references": {s: spurgeon._is_ref(s) for s in ("Romans 8:28.", "“Romans 8:28”", "Not a reference", "")},
    }))


def test_spurgeon_division_titles(unchanged):
    paras = ["I. First, let us consider THE CHARACTER OF THE CHRISTIAN. He loves God.",
             "II. THE CAUSES OF THIS UNBELIEF.",
             "III. Now, in the third place, and this is a very long sentence indeed which runs on and on past "
             "eighteen words before it reaches THE PRIVILEGE OF THE SAINTS at last.",
             "IV. A short opening sentence. Then more.",
             "V. " + " ".join(f"word{i}" for i in range(20)) + "."]
    unchanged("spurgeon-divisions", _json({
        "titles": {p: spurgeon._division_title(p) for p in paras},
        "delivery": [spurgeon._delivery_sentence(d) for d in (
            "Delivered on Sabbath Morning, October 18, 1857, By C. H. Spurgeon, at the Music Hall,",
            "delivered on Lord’s-Day Evening")],
    }))
