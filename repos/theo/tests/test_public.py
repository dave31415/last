"""Public links (theo.public): a conversation up to one answer, at /pub/<key>, readable without
signing in, built from the chat's transcript."""

import json

import pytest
from fastapi.testclient import TestClient

from st.paths import ROOT
from theo import accounts, public
from tests.theo_app import app, app_db, configure

SID = "11111111-2222-3333-4444-555555555555"
FIRST = """Justification is God's act of declaring a sinner righteous. <script>alert(1)</script>

## Sources

- [Westminster Confession 11.1](#node:wcf.11.1)
"""


def line(kind, content):
    return json.dumps({"type": kind, "message": {"content": content}, "timestamp": "2026-12-02T20:00:00Z"})


def transcript(path, turns):
    """A Claude Code transcript: each (question, answer) as a user and an assistant message."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(line("user", q) + "\n" + line("assistant", [{"type": "text", "text": a}])
                              for q, a in turns) + "\n")


@pytest.fixture(autouse=True)
def setup(monkeypatch, tmp_path):
    configure(monkeypatch, data=tmp_path)
    configure(monkeypatch, claude_home=tmp_path / "claude")
    transcript(tmp_path / "claude" / "projects" / "study" / f"{SID}.jsonl", [
        ("What is justification?", FIRST),
        ("And sanctification?", "Sanctification is God's work of making us holy."),
        ("Go deeper on my question: \"And sanctification?\". Give it a thorough look…", "The thorough version."),
        ("Is it ever finished?", "Not in this life (WCF 13.2)."),
    ])


def share(c, question, **kw):
    return c.post("/api/public", json={"conversation": SID, "question": question, **kw})


def test_the_conversation_up_to_an_answer():
    c = TestClient(app)                                         # the local owner (no sign-in)
    assert c.get("/api/public/preview", params={"conversation": SID, "question": "Is it ever finished?"}).json() == \
        {"questions": ["What is justification?", "And sanctification?", "Is it ever finished?"]}
    r = share(c, "And sanctification?").json()
    assert public.KEY.match(r["key"]) and r["url"].endswith(f"/pub/{r['key']}")
    assert share(c, "And sanctification?").json()["key"] == r["key"]          # the same: the same link
    page = TestClient(app).get(r["path"])
    assert page.status_code == 200 and page.headers["x-robots-tag"] == "noindex"
    t = page.text
    footer = (ROOT / "web/src/components/OwnerFooter.tsx").read_text()
    assert public.OWNER_LINE in t and f'"{public.OWNER_LINE}"' in footer      # the same line as the app's
    assert "<h1>What is justification?</h1>" in t and '<h2 class="q">And sanctification?</h2>' in t
    assert "making us holy" in t and "Is it ever finished" not in t            # nothing after it
    assert "<li>Westminster Confession 11.1</li>" in t and "#node:" not in t   # app links: plain text
    assert "<script>alert" not in t and "&lt;script&gt;" in t                    # the model's HTML: text
    assert 'property="og:title" content="What is justification?"' in t


def test_just_the_one_answer_or_its_go_deeper_version():
    c = TestClient(app)
    t = TestClient(app).get(share(c, "And sanctification?", earlier=False, extended=True).json()["path"]).text
    assert "<h1>And sanctification?</h1>" in t and "The thorough version." in t
    assert "declaring a sinner" not in t and "Go deeper on my question" not in t
    assert share(c, "Never asked").status_code == 409


def test_only_its_reader_publishes_and_unpublishes(monkeypatch):
    configure(monkeypatch, auth=True)
    accounts.create_user(app_db(), "owner", "Owner", "correct horse battery", role="owner")
    anna = accounts.create_user(app_db(), "anna", "Anna", "a long password")
    accounts.create_user(app_db(), "ruth", "Ruth", "a threshing floor")
    accounts.record_chat(app_db(), SID, anna)
    clients = {}
    for name, pw in (("owner", "correct horse battery"), ("anna", "a long password"), ("ruth", "a threshing floor")):
        clients[name] = TestClient(app)
        clients[name].post("/api/login", json={"username": name, "password": pw})
    assert share(clients["ruth"], "What is justification?").status_code == 404     # not her chat
    key = share(clients["anna"], "Is it ever finished?").json()["key"]
    assert TestClient(app).get(f"/pub/{key}").status_code == 200                    # no sign-in needed
    mine = clients["anna"].get("/api/public/mine").json()["pages"]
    assert [(p["key"], p["questions"], p["last"]) for p in mine] == [(key, 3, "Is it ever finished?")]
    assert mine[0]["url"].endswith(key)
    assert clients["anna"].get("/api/public/mine", params={"conversation": SID}).json()["pages"][0]["key"] == key
    assert clients["anna"].get("/api/public/mine", params={"conversation": "other"}).json()["pages"] == []
    assert clients["ruth"].get("/api/public/mine").json()["pages"] == []
    assert [p["name"] for p in clients["owner"].get("/api/admin/public").json()["pages"]] == ["Anna"]
    assert clients["ruth"].delete(f"/api/public/{key}").status_code == 404
    assert clients["anna"].delete(f"/api/public/{key}").status_code == 200
    assert TestClient(app).get(f"/pub/{key}").status_code == 404
    key = share(clients["anna"], "What is justification?").json()["key"]
    assert clients["owner"].delete(f"/api/public/{key}").status_code == 200        # the owner may
    assert TestClient(app).get("/pub/NOT-A-KEY").status_code == 404


def test_the_owner_chooses_the_front_pages_examples(monkeypatch):
    configure(monkeypatch, auth=True)
    accounts.create_user(app_db(), "owner", "Owner", "correct horse battery", role="owner")
    anna = accounts.create_user(app_db(), "anna", "Anna", "a long password")
    accounts.record_chat(app_db(), SID, anna)
    owner, a = TestClient(app), TestClient(app)
    owner.post("/api/login", json={"username": "owner", "password": "correct horse battery"})
    a.post("/api/login", json={"username": "anna", "password": "a long password"})
    k1 = share(a, "Is it ever finished?").json()["key"]
    k2 = share(a, "What is justification?", earlier=False).json()["key"]
    visitor = TestClient(app)                                                   # signed out
    assert visitor.get("/api/public/featured").json() == {"pages": []}
    assert a.put(f"/api/admin/public/{k2}/featured", json={"on": True}).status_code == 403   # owner only
    for k in (k2, k1, k2):                                                       # choosing again keeps its place
        assert owner.put(f"/api/admin/public/{k}/featured", json={"on": True}).status_code == 200
    assert visitor.get("/api/public/featured").json()["pages"] == [
        {"key": k2, "question": "What is justification?", "questions": 1},
        {"key": k1, "question": "What is justification?", "questions": 3}]
    assert [p["featured"] for p in owner.get("/api/admin/public").json()["pages"]] == [1, 2]   # k2 newest; chosen first
    owner.put(f"/api/admin/public/{k2}/featured", json={"on": False})
    assert [p["key"] for p in visitor.get("/api/public/featured").json()["pages"]] == [k1]
    assert owner.put("/api/admin/public/zzzzzzzz/featured", json={"on": True}).status_code == 404


def test_a_map_in_an_answer_is_a_line_of_text_on_the_public_page():
    md = "Paul went on.\n\n```map\ntitle: The second journey\nroute: antioch-1, derbe\nplaces: red-sea\n```\n"
    t = public._for_visitors(md)
    assert "```" not in t
    assert "*Map: The second journey (Antioch → Derbe; Red Sea). Shown as a map in Theo.*" in t


def test_a_timeline_is_a_line_and_its_events_with_their_dates():
    from tests.theo_app import index_db
    md = ("The kingdom split.\n\n```timeline\ntitle: The kings\nevents: kingdom-divided, fall-of-samaria, "
          "nonesuch\nrange: -1000..-700\n```\n")
    t = public._for_visitors(md, index_db().connect())
    assert "```" not in t and "events:" not in t
    assert "*Timeline: The kings. Shown as a timeline in Theo.*" in t
    assert "- The kingdom divided, 975 BC\n- Fall of Samaria, 721 BC\n" in t
    assert public._for_visitors(md).count("Timeline: The kings") == 1          # no index: named only
    t = public._for_visitors("```timeline\n1 Kings 12\n```\n", index_db().connect())   # a passage
    assert "*Timeline: Events in 1 Kings 12." in t and "- The kingdom divided, 975 BC" in t


PICTURES = """Paul went on.

```map
title: The journey
route: antioch-1, lystra
```

Abraham's family:

```family
root: abraham_58
```

And the kings:

```timeline
events: kingdom-divided
```
"""


def _picture_page(monkeypatch, tmp_path):
    """A public page with a map, a family tree and a timeline, and the web client 'built'."""
    from theo.routes import public as routes
    monkeypatch.setattr(routes, "_assets", lambda: ("/assets/pictures.js", ["/assets/styles.css"]))
    return public.publish(app_db(), [{"question": "Show me", "answer": PICTURES}], None, None)


def test_a_public_page_draws_its_pictures_in_frames(monkeypatch, tmp_path):
    key = _picture_page(monkeypatch, tmp_path)
    c = TestClient(app)
    t = c.get(f"/pub/{key}").text
    for n, kind in enumerate(("map", "family", "timeline")):
        assert f'<figure class="picture {kind}"><iframe src="/pub/{key}/picture/{n}"' in t
    assert "<noscript><p><em>Map: The journey (Antioch → Lystra)" in t           # the text, without JavaScript
    assert "THEOPICTURE" not in t and "```" not in t
    f = c.get(f"/pub/{key}/picture/1").text
    assert 'data-kind="family"' in f and 'src="/assets/pictures.js"' in f and 'href="/assets/styles.css"' in f
    assert c.get(f"/pub/{key}/picture/3").status_code == 404


def test_without_the_web_client_a_picture_is_its_text(monkeypatch, tmp_path):
    from theo.routes import public as routes
    monkeypatch.setattr(routes, "_assets", lambda: None)
    key = public.publish(app_db(), [{"question": "Show me", "answer": PICTURES}], None, None)
    t = TestClient(app).get(f"/pub/{key}").text
    assert "<iframe" not in t and "<em>Map: The journey (Antioch → Lystra). Shown as a map in Theo.</em>" in t


def test_a_picture_sees_only_what_its_page_shows(monkeypatch, tmp_path):
    key = _picture_page(monkeypatch, tmp_path)
    c = TestClient(app)                      # signed out: no other part of the library answers
    api = f"/api/public/{key}"
    r = c.get(f"{api}/places", params={"ids": "antioch-1,lystra"}).json()
    assert [p["id"] for p in r["places"]] == ["antioch-1", "lystra"]
    assert c.get(f"{api}/places", params={"ids": "jerusalem"}).status_code == 403
    assert c.get(f"{api}/places", params={"ref": "Acts 16"}).status_code == 403
    assert c.get(f"{api}/place/lystra").json()["id"] == "lystra"
    assert c.get(f"{api}/place/egypt").status_code == 403
    assert c.get(f"{api}/person/abraham_58").json()["id"] == "abraham_58"
    assert c.get(f"{api}/person/isaac_616").status_code == 200                # one step out
    assert c.get(f"{api}/person/jacob_683").status_code == 403                # two
    assert [e["id"] for e in c.get(f"{api}/events", params={"ids": "kingdom-divided"}).json()["events"]] == ["kingdom-divided"]
    assert c.get(f"{api}/events", params={"ids": "exodus-from-egypt"}).status_code == 403
    assert c.get(f"{api}/event/kingdom-divided").status_code == 200
    assert c.get(f"{api}/place/shechem").status_code == 200                   # the event's place
    assert c.get("/api/public/zzzzzzzz/places", params={"ids": "lystra"}).status_code == 404
