"""sources/ccel_titles.yaml: CCEL's title index parsed, and the works the library has marked."""

from st import ccel_titles

PAGE = """
<p class="List2"><a href="/ccel/owen/temptation.html">Of Temptation
</a><span class="authorName">(<a href="/ccel/owen">John Owen</a>)</span> <b>(classic)</b></p>
<p class="List2"><a href="/ccel/alphonsus/volonta.html">Uniformità alla Volontà di Dio </a>
<span class="authorName"> (<a href="/ccel/alphonsus">St. Alphonsus</a>) </span> (Italian) <b>(classic)</b></p>
<p class="List2"><a href="/creeds/helvetic.htm">Second Helvetic Confession </a></p>
"""


def test_parse():
    a, b, c = ccel_titles.parse(PAGE)
    assert a == {"ccel": "owen/temptation", "title": "Of Temptation", "author": "John Owen", "classic": True}
    assert b["language"] == "Italian" and b["classic"]
    assert c == {"ccel": "creeds/helvetic.htm", "title": "Second Helvetic Confession"}


def test_held_reads_catalog_urls_and_the_extra_map():
    have = ccel_titles.held()
    assert have.get("creeds/helvetic.htm") == "helvetic2"
    assert "spurgeon/sermons01" in have
