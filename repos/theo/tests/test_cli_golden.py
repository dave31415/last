"""The exact output of the `st` commands on the fixture library, kept in tests/golden/.

Study mode's agent reads this output, so a change to it is a change in behaviour. These tests
fail on any difference. When a change is intended, record the new output and review the diff:

    uv run pytest tests/test_cli_golden.py --update-golden

Left out: `topic` and `catalog` (they read the real data/loci.yaml and catalog.yaml, which change
as books are added), `bibles`, and the commands that write or serve.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from typer.testing import CliRunner

from st.cli import app
from st.settings import load

GOLDEN = Path(__file__).resolve().parent / "golden"

CASES: dict[str, list[str]] = {
    "works": ["works"],
    # search (keyword ranking: the fixture library has no vectors)
    "search": ["search", "justification"],
    "search-all-shelves": ["search", "comfort", "-c", "all"],
    "search-one-shelf": ["search", "comfort", "-c", "standards/catechisms", "-k", "2"],
    "search-works": ["search", "faith", "-w", "hc,wsc1647", "-k", "1"],
    "search-within": ["search", "sins", "--within", "hc.ld1", "-c", "all"],
    "search-keyword": ["search", "justification", "--keyword"],
    "search-reference": ["search", "Rom 8:28", "-c", "all"],
    "search-tag": ["search", "comfort", "-t", "three-forms-of-unity"],
    "search-apparatus": ["search", "justification", "--all"],
    "search-rerank-without-vectors": ["search", "what is justification", "--rerank"],
    "search-none": ["search", "zzzzqqq"],
    # outline and reading
    "toc-work": ["toc", "hc"],
    "toc-depth": ["toc", "hodge", "-d", "4"],
    "toc-node": ["toc", "hodge.vol3.part3.ch17"],
    "toc-commentary": ["toc", "calvin_romans", "-d", "3"],
    "toc-sermons": ["toc", "spurgeon_mtp", "-d", "2"],
    "read": ["read", "hc.ld1.q1"],
    "read-parent": ["read", "hc.ld1"],
    "read-too-long": ["read", "hodge.vol3.part3.ch17", "-m", "50"],
    "read-pages": ["read", "hodge.vol3.part3.ch17.s2", "--pages"],
    "read-sermon": ["read", "spurgeon_mtp.v3.s159", "-m", "200"],
    "read-work": ["read", "creeds"],
    "read-unknown": ["read", "no.such.node"],
    "find": ["find", "faithful", "--within", "hc"],
    "find-phrase": ["find", '"faithful Saviour"', "--within", "all"],
    "find-word": ["find", "faith", "--within", "hc", "--word"],
    "find-limit": ["find", "sins", "--within", "hc", "-n", "1"],
    "find-none": ["find", "zzzzqqq", "--within", "hc"],
    "near": ["near", "hc.ld1.q1"],
    "near-middle": ["near", "hc.ld1.q2"],
    "near-top": ["near", "hodge.vol3"],
    "near-unknown": ["near", "no.such.node"],
    # citations
    "cite-classic": ["cite", "hodge.vol3.part3.ch17.s2"],
    "cite-confessional": ["cite", "hc.ld1.q1"],
    "cite-creed": ["cite", "creeds.nicene"],
    "cite-commentary": ["cite", "calvin_romans.ch8.x9.v28"],
    "cite-divisions": ["cite", "henry_nt.x4.ch8.v26-28"],
    "cite-sermon": ["cite", "spurgeon_mtp.v3.s159"],
    "cite-unknown": ["cite", "no.such.node"],
    "sources": ["sources", "hc.ld1.q1", "hodge.vol3.part3.ch17.s2", "calvin_romans.ch8.x9.v28",
                "henry_nt.x4.ch8.v29-30", "spurgeon_mtp.v3.s159", "wsc1647.q33", "creeds.apostles"],
    # the glossary (tests/fixtures/glossary.yaml)
    "term": ["term", "infralapsarianism"],
    "term-alias": ["term", "Infralapsarian"],
    "term-ephod": ["term", "ephod"],
    "term-list": ["term"],
    "term-close": ["term", "lapsar"],
    "term-unknown": ["term", "zzzzqqq"],
    # the Bible
    "verse": ["verse", "Rom 8:28", "-v", "kjv"],
    "verse-default-versions": ["verse", "John 3:16"],
    "verse-list": ["verse", "John 3:16, 18; Ps 23", "-v", "kjv"],
    "verse-range-across-chapters": ["verse", "Rom 7:24-8:2", "-v", "kjv"],
    "verse-max": ["verse", "Romans 8", "-v", "kjv", "-m", "2"],
    "verse-all-versions": ["verse", "Ps 23:1", "-v", "all"],
    "verse-missing-chapter": ["verse", "Rom 1:1", "-v", "kjv"],
    "verse-bad-reference": ["verse", "Hezekiah 3:1"],
    "verse-bad-version": ["verse", "Rom 8:28", "-v", "niv"],
    "bible-search": ["bible-search", "shepherd"],
    "bible-search-k": ["bible-search", "love", "-k", "3", "-v", "kjv"],
    "bible-search-none": ["bible-search", "zzzzqqq"],
    "commentary": ["commentary", "Rom 8:28"],
    "commentary-chapter": ["commentary", "Romans 8", "-k", "1"],
    "commentary-no-sermons": ["commentary", "Rom 8:28", "--no-sermons"],
    "commentary-none": ["commentary", "Gen 1:1"],
    "commentary-bad-reference": ["commentary", "Hezekiah 3:1"],
    "intros": ["intros", "Rom"],
    "intros-none": ["intros", "Genesis"],
    "intros-not-a-book": ["intros", "Hezekiah"],
    # places and people
    "places": ["places", "Luke 24"],
    "places-verses": ["places", "Acts 16:6-12"],
    "places-none": ["places", "Psalm 23"],
    "places-bad-reference": ["places", "Hezekiah 3:1"],
    "place-name": ["place", "Emmaus"],
    "place-id": ["place", "jerusalem"],
    "place-lower-case": ["place", "philippi"],
    "place-unknown": ["place", "Atlantis"],
    "place-page": ["place", "philippi", "--page"],
    "people": ["people", "Genesis 25"],
    "people-verses": ["people", "Matt 1:1-16"],
    "people-none": ["people", "Psalm 23"],
    "people-bad-reference": ["people", "Hezekiah 3:1"],
    "person": ["person", "Abraham"],
    "person-id": ["person", "isaac_616"],
    "person-several": ["person", "Joseph"],
    "person-disputed": ["person", "Jesus"],
    "person-unknown": ["person", "Zaphod"],
    "person-page": ["person", "barnabas", "--page"],
    "person-page-divine": ["person", "jesus_905", "--page"],
    # events, for timelines
    "events-passage": ["events", "1 Kings 12"],
    "events-church-range": ["events", "1500..1650", "--kind", "church"],
    "events-bc-range": ["events", "1500 BC..1400 BC"],
    "events-person": ["events", "Moses"],
    "events-none": ["events", "Zaphod"],
    "event": ["event", "exodus-from-egypt"],
    "event-church": ["event", "heidelberg-catechism"],
    "event-not-in-library": ["event", "pca-founded"],
    "event-unknown": ["event", "exodus"],
}


def _run(args: list[str]) -> str:
    r = CliRunner().invoke(app, args, obj=load())
    crash = "" if r.exception is None or isinstance(r.exception, SystemExit) else f"crashed: {r.exception!r}\n"
    return f"$ st {' '.join(args)}\nexit status: {r.exit_code}\n{crash}{r.output}"


@pytest.mark.parametrize("name", CASES)
def test_output_is_unchanged(name: str, request: pytest.FixtureRequest):
    got = _run(CASES[name])
    file = GOLDEN / f"{name}.txt"
    if request.config.getoption("--update-golden"):
        file.write_text(got, encoding="utf-8")
        return
    assert file.exists(), f"no recorded output for {name!r}: run with --update-golden"
    assert got == file.read_text(encoding="utf-8")


def test_every_recorded_output_has_a_case():
    assert {p.stem for p in GOLDEN.glob("*.txt")} == set(CASES)
