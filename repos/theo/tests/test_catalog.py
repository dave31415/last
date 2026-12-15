"""The catalog: licences (st.licence: where a work's text may be sent) and the shelves."""

from __future__ import annotations

import pytest

from st import catalog, licence


def test_owner_supplied_copyrighted_works_go_to_the_answering_model_only():
    for wid in ("grudem", "bavinck"):
        assert licence.may_send(wid, "answering_model")
        assert not licence.may_send(wid, "judges")


def test_public_domain_works_go_everywhere():
    assert all(licence.may_send("hodge", d) for d in licence.DESTINATIONS)


def test_unknown_work_or_destination():
    assert not licence.may_send("no_such_work", "answering_model")
    with pytest.raises(ValueError):
        licence.may_send("hodge", "anywhere")


def test_every_catalog_licence_is_complete():
    bad = {e.id: licence.problems(e) for e in [*catalog.entries().values(), *catalog.bibles()]
           if licence.problems(e)}
    assert bad == {}


def test_problems():
    e = catalog.Entry(id="x", kind="work", display="X", licence={"send_to": ["judges", "everyone"]})
    assert licence.problems(e) == ["no licence status", "unknown send_to destination 'everyone'"]


def test_shelves_cover_every_category_in_the_catalog():
    cats = set(catalog.category_order())
    assert {e.category for e in catalog.entries().values()} <= cats
    assert catalog.category_name("standards/church_order") == "Church order (historical)"
    assert [s.id for s in catalog.shelves()][:2] == ["standards", "theology"]


def test_who_sees_what():
    friend, owner = licence.hidden(owner=False), licence.hidden(owner=True)
    assert {"grudem", "bavinck", "wcf", "wsc", "wlc"} <= friend
    assert not {"wcf1647", "wsc1647", "wlc1647", "hodge"} & friend         # the 1647 texts stand in
    assert owner == {"wcf1647", "wsc1647", "wlc1647"}                       # the owner sees the PCA text
    assert not licence.may_serve("grudem") and licence.may_serve("hodge")
