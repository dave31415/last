"""The importer for a single essay saved from a web page (st.ingest.web_essay)."""

from email.message import EmailMessage

from st.ingest.web_essay import build

PAGE = """<html><body><nav><p><strong>Menu</strong></p></nav>
<article><div class="entry-content">
<p><strong>Originally published in&nbsp;<em>Some Journal,</em>&nbsp;2002, 1–20.&nbsp; Reproduced by permission of the author.</strong></p>
<p><strong>Introduction</strong></p>
<p>Two named individuals in 2 Timothy 2.18 say otherwise, as many held.1</p>
<p><strong>Life after Death</strong></p>
<p><strong><em>Paganism</em></strong></p>
<p>Homer is bleak, as <em>the Odyssey</em> shows.2 So is Seneca.3</p>
<p><em><strong>The Later Hope</strong></em></p>
<p>A later hope.4</p>
<p><strong>Footnotes</strong></p>
<p>*&nbsp;A lecture, given in 2002.</p>
<p>1&nbsp;Details elsewhere.</p>
<p>2&nbsp;Homer,&nbsp;<em>Od.</em>&nbsp;11.</p>
<p>3&nbsp;Seneca.</p>
<p>4&nbsp;Later still.</p>
</div><footer><p><strong>Filed Under</strong></p></footer></article></body></html>"""


def _build(path, top=("The Later Hope",)):
    return build(path, "essay", "A. Author", "An Essay", 2002, "Anglican", "theology/monographs", "Essay",
                 top=list(top))


def test_sections_notes_and_about(tmp_path):
    f = tmp_path / "essay.html"
    f.write_text(PAGE)
    w = _build(f)
    tops = w.root.children
    assert [(n.id, n.title) for n in tops] == [
        ("essay.about", "About this essay"), ("essay.s1", "Introduction"), ("essay.s2", "Life after Death"),
        ("essay.s3", "The Later Hope")]                        # listed under `top`, so not a subsection
    assert [(n.id, n.level) for n in tops[2].children] == [("essay.s2.s1", "Subsection")]
    assert "Originally published in *Some Journal,*" in tops[0].text
    assert "*A lecture, given in 2002.*" in tops[0].text
    # the verse reference '2.18' isn't taken for a note; note 1 is the marker after it
    intro = tops[1].text
    assert "2 Timothy 2.18 say" in intro and "as many held.[^1]" in intro
    assert intro.endswith("[^1]: Details elsewhere.")
    pagan = tops[2].children[0].text
    assert "shows.[^2] So is Seneca.[^3]" in pagan and "[^2]: Homer, *Od.* 11." in pagan
    assert "Filed Under" not in "".join(n.text for n in w.root.walk())


def test_nested_italic_heading_without_top(tmp_path):
    f = tmp_path / "essay.html"
    f.write_text(PAGE)
    w = _build(f, top=())
    assert [n.title for n in w.root.children[2].children] == ["Paganism", "The Later Hope"]
    assert w.levels == ["Section", "Subsection"]


def test_reads_a_browser_mhtml(tmp_path):
    msg = EmailMessage()
    msg["Subject"] = "An Essay"
    msg.set_content(PAGE, subtype="html", charset="utf-8", cte="quoted-printable")
    f = tmp_path / "essay.mhtml"
    f.write_bytes(msg.as_bytes())
    assert [n.title for n in _build(f).root.children][1] == "Introduction"


def test_reads_a_wordpress_rest_post(tmp_path):
    """The REST API's post (a list of one, as `?slug=` returns it): its content is the body."""
    import json
    import re
    body = re.search(r'<div class="entry-content">(.*?)</div><footer>', PAGE, re.S).group(1)
    f = tmp_path / "essay.json"
    f.write_text(json.dumps([{"id": 30, "content": {"rendered": body}}]), encoding="utf-8")
    assert [n.title for n in _build(f).root.children] == [n.title for n in _build_page(tmp_path).root.children]


def _build_page(tmp_path):
    f = tmp_path / "essay.html"
    f.write_text(PAGE, encoding="utf-8")
    return _build(f)
