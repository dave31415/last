"""Accounts: invitations, sign-in, sessions belonging to their user, conversations, quotas."""

from __future__ import annotations

import pytest
from fastapi.testclient import TestClient

from theo import accounts
from theo.accounts import AccountError
from tests.theo_app import app, app_db, cache_db, configure, dbs, index_db, state, usage_db


@pytest.fixture(autouse=True)
def sign_in_on(monkeypatch, tmp_path):
    configure(monkeypatch, auth=True)
    configure(monkeypatch, data=tmp_path)         # a fresh app.db per test
    state.sign_in_failures.clear()


def client_for(username, role="friend", password="correct horse battery"):
    accounts.create_user(app_db(), username, username.title(), password, role)
    c = TestClient(app)
    assert c.post("/api/login", json={"username": username, "password": password}).status_code == 200
    return c


def test_everything_needs_sign_in():
    c = TestClient(app)
    for path in ("/api/library", "/api/conversations", "/api/shelves", "/api/node/hc.ld1"):
        assert c.get(path).status_code == 401
    assert c.post("/api/sessions", json={}).status_code == 401
    assert c.post("/api/feedback", json={"text": "hi"}).status_code == 401


def test_login_logout_and_me():
    c = client_for("anna")
    me = c.get("/api/me").json()
    assert (me["username"], me["role"], me["quota"]) == ("anna", "friend", {"kind": "daily", "used": 0, "limit": 10})
    assert c.get("/api/library").status_code == 200
    c.post("/api/logout")
    assert c.get("/api/me").status_code == 401
    bad = TestClient(app).post("/api/login", json={"username": "anna", "password": "wrong password!"})
    assert bad.status_code == 401
    assert TestClient(app).post("/api/login", json={"username": "nobody", "password": "x" * 12}).status_code == 401


def test_too_many_failed_logins():
    from theo.routes import auth
    state.sign_in_failures.clear()
    c = TestClient(app)
    for _ in range(auth.MAX_FAILURES):
        c.post("/api/login", json={"username": "x", "password": "y" * 12})
    assert c.post("/api/login", json={"username": "x", "password": "y" * 12}).status_code == 429
    state.sign_in_failures.clear()


def wrong_tries(c, username, n):
    return [c.post("/api/login", json={"username": username, "password": f"wrong guess {i}"}).status_code
            for i in range(n)]


def test_signing_in_gives_no_more_guesses_at_someone_else():
    from theo.routes import auth
    client_for("owner", "owner")
    bob = client_for("bob")
    assert wrong_tries(bob, "owner", auth.MAX_FAILURES - 1) == [401] * (auth.MAX_FAILURES - 1)
    assert bob.post("/api/login", json={"username": "bob", "password": "correct horse battery"}).status_code == 200
    assert wrong_tries(bob, "owner", 2) == [401, 429]
    assert [e["kind"] for e in accounts.events(app_db())].count("blocked") == 1


def test_signing_in_forgets_ones_own_mistakes():
    from theo.routes import auth
    bob = client_for("bob")
    for _ in range(2):
        assert 429 not in wrong_tries(bob, " Bob", auth.MAX_FAILURES - 1)
        assert bob.post("/api/login", json={"username": "bob", "password": "correct horse battery"}).status_code == 200
    assert not state.sign_in_failures


def test_guesses_sent_together_are_all_counted():
    from concurrent.futures import ThreadPoolExecutor
    from theo.routes import auth
    with TestClient(app) as c, ThreadPoolExecutor(30) as at_once:
        got = list(at_once.map(lambda i: wrong_tries(c, "owner", 1)[0], range(30)))
    assert got.count(401) == auth.MAX_FAILURES and got.count(429) == 30 - auth.MAX_FAILURES


@pytest.mark.parametrize("password", [
    "1234567890", "password12", "Password2026!", "aaaaaaaaaa", "abcabcabcabc", "qwertyuiop", "asdfghjkl1", "9876543210",
    "1q2w3e4r5t", "abcd123456", "ruth@example.com", "Ruth-Miller-1", "short"])
def test_weak_passwords_are_refused(password):
    with pytest.raises(AccountError):
        accounts.create_user(app_db(), "ruth@example.com", "Ruth Miller", password)
    accounts.create_user(app_db(), "ruth@example.com", "Ruth Miller", "correct horse battery")
    with pytest.raises(AccountError):
        accounts.set_password(app_db(), "ruth@example.com", password)
    assert accounts.authenticate(app_db(), "ruth@example.com", "correct horse battery")


def test_good_passwords_pass():
    for i, password in enumerate(("a long password", "k9#Vt2!xQz", "Ruth walked to Bethlehem", "grace and peace 1742",
                                  "\u05d1\u05e8\u05d0\u05e9\u05d9\u05ea \u05d1\u05e8\u05d0", accounts.new_password())):
        accounts.create_user(app_db(), f"ruth{i}", "Ruth Miller", password)


def test_an_invitation_accepted_twice_at_once_makes_one_account():
    from concurrent.futures import ThreadPoolExecutor
    code = accounts.invite(app_db())

    def accept(i):
        try:
            return accounts.accept(app_db(), code, f"ben{i}", "Ben", "correct horse battery").username
        except AccountError:
            return None
    with ThreadPoolExecutor(8) as at_once:
        made = [u for u in at_once.map(accept, range(8)) if u]
    assert len(made) == 1 and [u["username"] for u in accounts.users(app_db())] == made


def test_an_invitation_survives_a_taken_username():
    client_for("ben")
    code = accounts.invite(app_db())
    with pytest.raises(AccountError, match="taken"):
        accounts.accept(app_db(), code, "ben", "Ben", "correct horse battery")
    assert accounts.accept(app_db(), code, "ben2", "Ben", "correct horse battery").status == "approved"


def sign_up(i, answer="Mulberry"):
    return TestClient(app).post("/api/signup", json={"email": f"new{i}@example.com", "name": "New", "answer": answer,
                                                     "password": "correct horse battery"})


def test_sign_ups_a_day_are_limited():
    accounts.set_setting(app_db(), "signup_answer", "Mulberry Street")
    assert [sign_up(i).status_code for i in range(5)] == [200, 200, 200, 429, 429]
    assert "from this address" in accounts.events(app_db())[0]["detail"]
    accounts.set_limits(app_db(), {"signups_per_address": 100, "signups_per_day": 4})
    assert [sign_up(i).status_code for i in range(5, 7)] == [200, 429]
    assert "in all" in accounts.events(app_db())[0]["detail"]
    assert "isn't the answer" in sign_up(8, "Elm").json()["detail"]          # says nothing of the limit
    assert len(accounts.users(app_db())) == 4


def test_sign_ups_sent_together_are_all_counted():
    from concurrent.futures import ThreadPoolExecutor
    accounts.set_setting(app_db(), "signup_answer", "Mulberry Street")
    with ThreadPoolExecutor(10) as at_once:
        got = list(at_once.map(lambda i: sign_up(i).status_code, range(10)))
    assert got.count(200) == 3 and got.count(429) == 7


def test_a_list_of_guesses_is_not_an_answer():
    from theo.routes import auth
    accounts.set_setting(app_db(), "signup_answer", "Mulberry Street")
    guesses = "main oak elm maple pine cedar park lake hill mulberry walnut spring"
    r = sign_up(0, guesses)
    assert r.status_code == 400 and "just the answer" in r.json()["detail"]
    assert len(next(iter(state.sign_in_failures.values()))) == 1             # and it counts as a guess
    assert not accounts.answer_matches("xxmulberryxx", "Mulberry street")
    assert not accounts.answer_matches("main,oak,elm,maple,pine,cedar,park,lake,hill,mulberry,walnut", "Mulberry street")
    assert [sign_up(0, "Elm").status_code for _ in range(auth.MAX_FAILURES)][-1] == 429


def test_no_sign_in_only_on_this_machine(monkeypatch, tmp_path):
    from dataclasses import replace
    from typer.testing import CliRunner
    from theo import cli, settings
    ran = []
    monkeypatch.setattr(cli.uvicorn, "run", lambda *a, **k: ran.append(k["host"]))
    off = replace(settings.load(), auth=False, data=tmp_path)
    refused = CliRunner().invoke(cli.app, ["serve", "--host", "0.0.0.0"], obj=off)
    assert refused.exit_code != 0 and "THEO_AUTH" in refused.output and not ran
    assert CliRunner().invoke(cli.app, ["serve"], obj=off).exit_code == 0 and ran == ["127.0.0.1"]
    assert CliRunner().invoke(cli.app, ["serve", "--host", "0.0.0.0"], obj=replace(off, auth=True)).exit_code == 0


def test_invitations():
    owner = client_for("owner", "owner")
    inv = owner.post("/api/invitations", json={"note": "for Ben"}).json()
    assert inv["days"] == 14 and inv["daily_questions"] == 10
    link = inv["link"]
    token = link.rsplit("/", 1)[1]
    c = TestClient(app)
    assert c.get(f"/api/invitations/{token}").status_code == 200
    r = c.post(f"/api/invitations/{token}", json={"username": "ben", "name": "Ben", "password": "short"})
    assert r.status_code == 400 and "10 characters" in r.json()["detail"]
    r = c.post(f"/api/invitations/{token}", json={"username": "ben", "name": "Ben", "password": "a long password"})
    assert r.status_code == 200 and r.json()["role"] == "friend"
    assert c.get("/api/me").json()["username"] == "ben"               # signed in by accepting
    assert TestClient(app).get(f"/api/invitations/{token}").status_code == 404     # used up
    assert c.post("/api/invitations", json={}).status_code == 403     # friends can't invite


def test_usernames_and_passwords():
    accounts.create_user(app_db(), "Carol", "Carol", "a long password")
    with pytest.raises(AccountError, match="taken"):
        accounts.create_user(app_db(), "carol", "Carol 2", "a long password")   # case-insensitive
    with pytest.raises(AccountError):
        accounts.create_user(app_db(), "has space", "X", "a long password")
    assert accounts.authenticate(app_db(), "CAROL", "a long password").username == "Carol"
    accounts.set_disabled(app_db(), "Carol", True)
    assert accounts.authenticate(app_db(), "carol", "a long password") is None


def test_chats_belong_to_their_user(monkeypatch):
    import theo.chat.session as agent
    from tests.test_session import FakeClient, turn
    monkeypatch.setattr(agent, "ClaudeSDKClient", FakeClient)
    FakeClient.turns = [turn("An answer.", 0.1)]
    anna, ben = client_for("anna"), client_for("ben")
    sid = anna.post("/api/sessions", json={}).json()["id"]
    assert ben.post(f"/api/sessions/{sid}/messages", json={"text": "Q?"}).status_code == 404
    assert ben.post(f"/api/sessions/{sid}/interrupt").status_code == 404
    r = anna.post(f"/api/sessions/{sid}/messages", json={"text": "Q?"})
    assert r.status_code == 200 and '"conversation": "conv-1"' in r.text
    assert accounts.chat_users(app_db()) == {"conv-1": accounts.authenticate(app_db(), "anna", "correct horse battery").id}
    assert anna.get("/api/me").json()["quota"]["used"] == 1
    rest = anna.get(f"/api/sessions/{sid}/events?after=1")          # reconnecting after one event
    assert rest.status_code == 200 and rest.text == r.text.split("\n", 1)[1]
    assert ben.get(f"/api/sessions/{sid}/events").status_code == 404
    other = anna.post("/api/sessions", json={}).json()["id"]
    assert anna.get(f"/api/sessions/{other}/events").status_code == 404          # nothing asked yet


def test_saved_conversations_are_private(monkeypatch, tmp_path):
    from theo.routes import chat
    conv = tmp_path / "conversations"
    conv.mkdir()
    for name in ("2026-11-30-annas.md", "2026-11-30-old.md"):
        (conv / name).write_text(f"# {name}\n")
    monkeypatch.setattr(chat, "conversations_dir", lambda: conv)
    monkeypatch.setattr(chat, "saved_sessions", lambda: {"s-anna": "2026-11-30-annas.md", "s-old": "2026-11-30-old.md"})
    monkeypatch.setattr(chat, "resumable", lambda sid: True)
    anna, owner = client_for("anna"), client_for("owner", "owner")
    accounts.record_chat(app_db(), "s-anna", accounts.authenticate(app_db(), "anna", "correct horse battery"))
    assert [c["name"] for c in anna.get("/api/conversations").json()] == ["2026-11-30-annas.md"]
    assert {c["name"] for c in owner.get("/api/conversations").json()} == {"2026-11-30-old.md"}   # pre-accounts ones
    assert anna.get("/api/conversations/2026-11-30-old.md").status_code == 404
    assert anna.post("/api/sessions", json={"resume": "s-old"}).status_code == 404


def test_daily_quota(monkeypatch):
    accounts.set_limits(app_db(), {"daily_questions": 1})
    anna = client_for("anna")
    user = accounts.authenticate(app_db(), "anna", "correct horse battery")
    accounts.use_question(app_db(), user, "answer")
    sid = anna.post("/api/sessions", json={}).json()["id"]
    r = anna.post(f"/api/sessions/{sid}/messages", json={"text": "Q?"})
    assert r.status_code == 429 and "limit of 1" in r.json()["detail"]
    owner = accounts.create_user(app_db(), "boss", "Boss", "a long password", "owner")
    assert accounts.daily_limit(app_db(), owner) is None


def test_signup_answer_is_forgiving():
    m = accounts.answer_matches
    assert m("Mulberry", "Mulberry street") and m("MULBERRY ST.", "Mulberry street")
    assert m("  mulberry   Street ", "Mulberry street") and m("mulberry", "Mulberry St")
    assert m("99 Mulberry St", "Mulberry street")                # a full address is right too
    assert m("99 Mulberry Street, Springfield, MA 01100", "Mulberry street") and m("mulberrystreet", "Mulberry St")
    assert not m("Mulber", "Mulberry street") and not m("street", "Mulberry street")
    assert not m("anything", "")                                  # no answer set: nothing passes


def test_signup_trial_then_approval(monkeypatch):
    accounts.set_limits(app_db(), {"trial_questions": 2})
    c = TestClient(app)
    new = {"email": "Ruth@Example.com", "name": "Ruth", "password": "a long password", "answer": "mulberry st"}
    assert c.get("/api/signup").json()["open"] is False
    assert c.post("/api/signup", json=new).status_code == 400            # closed until an answer is set
    accounts.set_setting(app_db(), "signup_answer", "Mulberry Street")
    signup = c.get("/api/signup").json()
    assert signup["open"] and "street" in signup["question"] and "answer" not in signup
    assert "isn't the answer" in c.post("/api/signup", json=new | {"answer": "Elm"}).json()["detail"]
    assert c.post("/api/signup", json=new | {"email": "ruth"}).status_code == 400
    me = c.post("/api/signup", json=new).json()
    assert me["username"] == "ruth@example.com" and me["quota"] == {"kind": "trial", "used": 0, "limit": 2}
    assert c.post("/api/signup", json=new).status_code == 400            # the address is taken
    c.post("/api/login", json={"username": "nobody", "password": "x" * 12})
    kinds = [(e["kind"], e["detail"]) for e in accounts.events(app_db())]
    assert ("signup_failed", "wrong answer: \u201cElm\u201d") in kinds and ("signup", "") in kinds
    assert ("signup_failed", "email already has an account") in kinds
    assert ("signup_failed", "sign-up closed") in kinds and ("login_failed", "no such account") in kinds
    assert all("password" not in e["detail"] or e["detail"] == "wrong password" for e in accounts.events(app_db()))

    owner = client_for("owner", "owner")
    ruth = accounts.authenticate(app_db(), "ruth@example.com", "a long password")
    for _ in range(2):
        accounts.use_question(app_db(), ruth, "answer")
    sid = c.post("/api/sessions", json={}).json()["id"]
    r = c.post(f"/api/sessions/{sid}/messages", json={"text": "Q?"})
    assert r.status_code == 429 and "2 free questions" in r.json()["detail"] and "Owner has been asked" in r.json()["detail"]
    people = owner.get("/api/admin/people").json()["people"]
    row = next(p for p in people if p["username"] == "ruth@example.com")
    assert row["waiting"] and row["status"] == "trial" and row["total"] == 2
    assert owner.get("/api/me").json()["waiting"] == 1
    assert c.get("/api/admin/people").status_code == 403                 # the owner's only

    assert owner.post(f"/api/admin/people/{row['id']}", json={"approved": True, "limit": 3}).status_code == 200
    assert c.get("/api/me").json()["quota"] == {"kind": "daily", "used": 0, "limit": 3}   # a fresh day
    assert owner.post(f"/api/admin/people/{row['id']}", json={"default_limit": True}).status_code == 200
    assert c.get("/api/me").json()["quota"]["limit"] == 10
    assert owner.get("/api/me").json()["waiting"] == 0


def test_admin_password_disable_and_signup_settings():
    owner = client_for("owner", "owner")
    anna = client_for("anna")
    aid = next(p["id"] for p in owner.get("/api/admin/people").json()["people"] if p["username"] == "anna")
    pw = owner.post(f"/api/admin/people/{aid}/password").json()["password"]
    assert anna.get("/api/me").status_code == 401                        # signed out everywhere
    assert accounts.authenticate(app_db(), "anna", pw)
    assert owner.post(f"/api/admin/people/{aid}", json={"disabled": True}).status_code == 200
    assert not accounts.authenticate(app_db(), "anna", pw)
    oid = next(p["id"] for p in owner.get("/api/admin/people").json()["people"] if p["username"] == "owner")
    assert owner.post(f"/api/admin/people/{oid}", json={"disabled": True}).status_code == 400
    s = owner.put("/api/admin/signup", json={"question": "Which street?", "answer": " Mulberry  Street "}).json()
    assert s == {"question": "Which street?", "answer": "Mulberry Street", "open": True}
    assert owner.put("/api/admin/signup", json={"question": "Which street?", "answer": ""}).json()["open"] is False


def test_invited_people_skip_the_trial():
    owner = client_for("owner", "owner")
    code = owner.post("/api/invitations", json={"note": "Tom"}).json()["link"].rsplit("/", 1)[1]
    c = TestClient(app)
    me = c.post(f"/api/invitations/{code}", json={"username": "tom", "name": "Tom", "password": "a long password"}).json()
    assert me["quota"]["kind"] == "daily"


def test_feedback_says_who_sent_it(monkeypatch, tmp_path):
    client_for("anna").post("/api/feedback", json={"text": "Lovely."})
    assert "**From:** Anna (anna)" in (tmp_path / "feedback.md").read_text()


def test_too_many_answers_at_once(monkeypatch):
    accounts.set_limits(app_db(), {"max_active": 1})
    anna = client_for("anna")
    busy = anna.post("/api/sessions", json={}).json()["id"]
    state.sessions.get(busy).busy = True                       # one answer already running
    sid = anna.post("/api/sessions", json={}).json()["id"]
    r = anna.post(f"/api/sessions/{sid}/messages", json={"text": "Q?"})
    assert r.status_code == 503 and "busy" in r.json()["detail"]
    assert anna.get("/api/me").json()["quota"]["used"] == 0   # not counted against the quota
    state.sessions.get(busy).busy = False


def test_invitation_codes_are_short_and_forgiving():
    import re
    code = accounts.invite(app_db())
    assert re.fullmatch(r"[2-9A-HJKMNP-Z]{4}-[2-9A-HJKMNP-Z]{4}", code)        # no 0/O, 1/I/L
    for typed in (code, code.lower(), code.replace("-", ""), f" {code[:4]} {code[5:]} "):
        assert accounts.invitation(app_db(), typed), typed
    owner = client_for("owner", "owner")
    link = owner.post("/api/invitations", json={}).json()["link"]
    assert re.fullmatch(r"https?://[^/]+/join/\w{4}-\w{4}", link)


def test_links_sent_before_the_change_still_work():
    import secrets
    old = secrets.token_urlsafe(24)                     # the old, long, case-sensitive token
    with app_db().connect() as db:
        db.execute("INSERT INTO invites (token, role, note, created, expires) VALUES (?,?,?,?,?)",
                   (accounts._hash(old), "friend", "", "2026-11-30", "2099-01-01"))
    assert accounts.invitation(app_db(), old)
    assert accounts.accept(app_db(), old, "ben", "Ben", "a long password").role == "friend"


def test_guessing_invitation_codes_is_cut_off():
    from theo.routes import auth
    c = TestClient(app)
    for _ in range(auth.MAX_FAILURES):
        assert c.get("/api/invitations/AAAA-AAAA").status_code == 404
    good = accounts.invite(app_db())
    assert c.get(f"/api/invitations/{good}").status_code == 429        # even a right one, for a while
    r = c.post(f"/api/invitations/{good}", json={"username": "x", "name": "X", "password": "a long password"})
    assert r.status_code == 429


def test_a_new_password_signs_out_every_device():
    phone, laptop = client_for("anna"), TestClient(app)
    laptop.post("/api/login", json={"username": "anna", "password": "correct horse battery"})
    assert phone.get("/api/me").status_code == laptop.get("/api/me").status_code == 200
    accounts.set_password(app_db(), "anna", "a brand new password")
    assert phone.get("/api/me").status_code == laptop.get("/api/me").status_code == 401


def test_one_conversation_is_answered_on_one_device_at_a_time(monkeypatch):
    import asyncio
    from theo.routes import chat
    anna = client_for("anna")
    user = accounts.authenticate(app_db(), "anna", "correct horse battery")
    accounts.record_chat(app_db(), "conv-x", user)
    monkeypatch.setattr(chat, "resumable", lambda sid: True)
    phone = state.sessions.new(*dbs(), index_db(), resume="conv-x", user=user)          # open on the phone
    phone.connected = True

    async def no_disconnect():
        pass
    phone.client.disconnect = no_disconnect
    phone.busy = True                                              # answering there right now
    r = anna.post("/api/sessions", json={"resume": "conv-x"})
    assert r.status_code == 409 and "another device" in r.json()["detail"]
    phone.busy = False                                             # done; idle on the phone
    assert anna.post("/api/sessions", json={"resume": "conv-x"}).status_code == 200
    assert phone.suspended and not phone.connected                 # put to sleep, resumes later
    asyncio.run(state.sessions.drop(phone.id))


def test_feedback_on_an_answer_is_kept_and_shown_back(monkeypatch, tmp_path):
    anna, ben = client_for("anna"), client_for("ben")
    q = {"question": "What is justification?", "conversation": "conv-1", "answer": "Justification is…"}
    assert anna.post("/api/answer-feedback", json=q).status_code == 400          # neither rating nor comment
    assert anna.post("/api/answer-feedback", json=q | {"rating": "2", "text": "Missed Berkhof."}).status_code == 200
    anna.post("/api/answer-feedback", json=q | {"text": "Also no Spurgeon."})                      # adding more
    mine = anna.get("/api/answer-feedback", params={"question": q["question"], "conversation": "conv-1"}).json()
    assert [(f["rating"], f["text"]) for f in mine] == [("2", "Missed Berkhof."), (None, "Also no Spurgeon.")]
    assert anna.post("/api/answer-feedback", json=q | {"rating": "9"}).status_code == 400          # not on the scale
    assert ben.get("/api/answer-feedback", params={"question": q["question"], "conversation": "conv-1"}).json() == []
    anna.post("/api/feedback", json={"text": "Love it."})
    assert [f["kind"] for f in anna.get("/api/my-feedback").json()] == ["suggestion", "answer", "answer"]
    text = (tmp_path / "feedback.md").read_text()
    assert "· answer · open" in text and "**Rating:** 2/5, a little useful" in text and "**Comment:** Missed Berkhof." in text


def test_right_now_shows_who_is_using_theo():
    boss = client_for("boss", "owner")
    anna = client_for("anna")
    assert anna.get("/api/admin/now").status_code == 403                    # the owner's view only
    anna.get("/api/me")                                                       # seen
    user = accounts.authenticate(app_db(), "anna", "correct horse battery")
    s = state.sessions.new(*dbs(), index_db(), user=user)
    s.questions.append("What is union with Christ?")
    s.busy = True
    now = boss.get("/api/admin/now").json()
    assert [(a["name"], a["question"]) for a in now["answering"]] == [("Anna", "What is union with Christ?")]
    assert {r["username"] for r in now["recent"]} >= {"anna", "boss"}
    s.busy = False
    assert boss.get("/api/admin/now").json()["open"][0]["name"] == "Anna"
    state.sessions.by_id.pop(s.id)


def test_admin_sees_feedback_and_marks_it_handled():
    owner = client_for("owner", "owner")
    anna = client_for("anna")
    assert anna.post("/api/feedback", json={"kind": "problem", "text": "It broke"}).status_code == 200
    assert anna.get("/api/admin/feedback").status_code == 403
    got = owner.get("/api/admin/feedback").json()
    item = next(i for i in got["items"] if i["text"] == "It broke")
    assert item["username"] == "anna" and item["kind"] == "problem" and not item["done"] and got["open"] == 1
    assert owner.post(f"/api/admin/feedback/{item['id']}", json={"done": True}).status_code == 200
    got = owner.get("/api/admin/feedback").json()
    assert got["items"][0]["done"] and got["open"] == 0
    assert owner.post("/api/admin/feedback/99999", json={"done": True}).status_code == 404


def test_answer_settings_belong_to_the_account():
    anna, owner = client_for("anna"), client_for("owner", "owner")
    accounts.set_setting(app_db(), "prefs_since", "9999-01-01")                 # these accounts predate the move
    me = anna.get("/api/me").json()
    assert me["prefs"] is None and me["adopt_browser"] is True      # an account from before: adopts
    mine = {"answer": {"shelves": ["sermons"], "bible": "bsb"}, "profile": {"audience": "pastor", "tradition": "", "lens": "own"}}
    assert anna.put("/api/prefs", json=mine).status_code == 200
    assert anna.get("/api/me").json()["prefs"] == mine
    assert "adopt_browser" not in anna.get("/api/me").json()
    assert owner.get("/api/me").json()["prefs"] is None              # someone else's are their own
    big = {"answer": {"shelves": ["x" * 5000]}, "profile": {}}
    assert anna.put("/api/prefs", json=big).status_code == 400


def test_a_new_account_starts_from_the_defaults():
    accounts.set_setting(app_db(), "signup_answer", "Mulberry Street")
    c = TestClient(app)
    new = {"email": "new@example.com", "name": "New", "password": "a long password", "answer": "mulberry"}
    me = c.post("/api/signup", json=new).json()
    assert me["prefs"] is None and me["adopt_browser"] is False      # not the browser's last reader's


def test_admin_settings():
    owner, anna = client_for("owner", "owner"), client_for("anna")
    got = owner.get("/api/admin/settings").json()
    assert {x["key"]: x["value"] for x in got["limits"]} == {
        "daily_questions": 10, "trial_questions": 10, "lookups_per_day": 50, "explains_per_day": 20, "summaries_per_day": 10,
        "signups_per_address": 3, "signups_per_day": 20, "max_active": 5}
    assert got["site_url"] == "" and anna.get("/api/admin/settings").status_code == 403
    got = owner.put("/api/admin/settings", json={"limits": {"daily_questions": 7},
                                                 "site_url": "https://theo.example.org/"}).json()
    assert got["site_url"] == "https://theo.example.org"
    assert anna.get("/api/me").json()["quota"]["limit"] == 7
    assert owner.put("/api/admin/settings", json={"limits": {"max_active": 0}}).status_code == 400
    assert owner.put("/api/admin/settings", json={"limits": {"nonsense": 3}}).status_code == 400
    assert owner.put("/api/admin/settings", json={"site_url": "theo.example.org"}).status_code == 400
    link = owner.post("/api/invitations", json={"note": "x"}).json()
    assert link["link"].startswith("https://theo.example.org/join/") and link["path"].startswith("/join/")


def test_each_question_counts_until_the_limit():
    """The check every answer, Go deeper and refresh goes through (chat._spend), run directly:
    it counts each question, then refuses, on the trial and once approved."""
    from fastapi import HTTPException
    from theo.routes.chat import _spend
    accounts.create_user(app_db(), "owner", "David", "a long password", "owner")
    accounts.set_limits(app_db(), {"trial_questions": 3, "daily_questions": 2})
    ruth = accounts.create_user(app_db(), "ruth@example.com", "Ruth", "a long password", status="trial")
    for kind in ("answer", "deeper", "refresh"):
        _spend(app_db(), ruth, kind)
    assert accounts.allowance(app_db(), ruth) == {"kind": "trial", "used": 3, "limit": 3}
    with pytest.raises(HTTPException) as refused:
        _spend(app_db(), ruth, "answer")
    assert refused.value.status_code == 429 and "3 free questions" in refused.value.detail
    assert accounts.allowance(app_db(), ruth)["used"] == 3                     # a refusal isn't counted
    accounts.set_status(app_db(), ruth.id, "approved")
    ruth = accounts.authenticate(app_db(), "ruth@example.com", "a long password")
    assert accounts.allowance(app_db(), ruth) == {"kind": "daily", "used": 0, "limit": 2}   # approval starts afresh
    _spend(app_db(), ruth, "answer")
    _spend(app_db(), ruth, "answer")
    with pytest.raises(HTTPException) as refused:
        _spend(app_db(), ruth, "answer")
    assert "today's limit of 2" in refused.value.detail
    assert accounts.questions_in(app_db(), ruth, 1) == 5                       # all still on record


def test_the_front_pages_sources_list_needs_no_sign_in_and_is_a_readers():
    """/api/library/public: what any reader who isn't the owner sees, without signing in."""
    def ids(d):
        return sorted(w["id"] for s in d["shelves"] for w in s["works"] + [x for g in s["groups"] for x in g["works"]])
    public = TestClient(app).get("/api/library/public")
    assert public.status_code == 200
    assert ids(public.json()) == ids(client_for("anna").get("/api/library").json())


def test_deleting_a_conversation_removes_it_everywhere(monkeypatch, tmp_path):
    """theo.chat.forget: the file and its session entries, Claude Code's files, its owner record, the
    answer log, the response cache, the search over past conversations; its public links stay but say it was deleted. The question
    still counts against the reader's limit."""
    import json

    from theo.llm import llmcache
    from theo import public
    from theo.chat import usage
    from theo.routes import chat
    conv = tmp_path / "conversations"
    conv.mkdir()
    for name in ("2026-12-08-union.md", "2026-12-08-other.md"):
        (conv / name).write_text(f"# {name}\n")
    (conv / ".sessions.json").write_text(json.dumps({"s-union": "2026-12-08-union.md", "s-other": "2026-12-08-other.md"}))
    (conv / ".settings.json").write_text(json.dumps({"s-union": [], "s-other": []}))
    home = tmp_path / "claude"
    (home / "projects" / "-app-study").mkdir(parents=True)
    (home / "projects" / "-app-study" / "s-union.jsonl").write_text("{}\n")
    (home / "projects" / "-app-study" / "s-other.jsonl").write_text("{}\n")
    (home / "session-env" / "s-union").mkdir(parents=True)
    configure(monkeypatch, claude_home=home)
    monkeypatch.setattr(chat, "conversations_dir", lambda: conv)
    monkeypatch.setattr(chat, "saved_sessions", lambda: json.loads((conv / ".sessions.json").read_text()))
    monkeypatch.setattr(chat, "resumable", lambda sid: True)

    anna, ben = client_for("anna"), client_for("ben")
    user = accounts.authenticate(app_db(), "anna", "correct horse battery")
    for sid in ("s-union", "s-other"):
        accounts.record_chat(app_db(), sid, user)
        usage.record(usage_db(), conversation=sid, question="What is union with Christ?", prefs=None, cost=0.1,
                     answer="It is…", report=None, calls=[("st read wcf.26.1", "…")], commands=[])
        llmcache.put(cache_db(), f"k-{sid}", "m", "application/json", b"{}", chat=f"chat-{sid}")
        llmcache.tag(cache_db(), f"chat-{sid}", sid)
    accounts.use_question(app_db(), user, "answer")
    key = public.publish(app_db(), [{"question": "What is union with Christ?", "answer": "It is…"}], user.id, "s-union")
    public.set_featured(app_db(), key, True)

    found = lambda c: [h["name"] for h in c.get("/api/conversations/search", params={"q": "union"}).json()]
    state.conversations_searched.clear()
    assert found(anna) == ["2026-12-08-union.md"] and found(ben) == []
    assert ben.delete("/api/conversations/2026-12-08-union.md").status_code == 404     # not his
    assert anna.delete("/api/conversations/.sessions.json").status_code == 404
    live = state.sessions.new(*dbs(), index_db(), "s-union", user=user)
    live.busy = True                                                                    # answering right now
    assert anna.delete("/api/conversations/2026-12-08-union.md").status_code == 409
    live.busy = False
    assert anna.delete("/api/conversations/2026-12-08-union.md").status_code == 200
    assert state.sessions.get(live.id) is None                                           # closed, so it can't save again

    assert sorted(p.name for p in conv.glob("*.md")) == ["2026-12-08-other.md"]
    assert list(json.loads((conv / ".sessions.json").read_text())) == ["s-other"]
    assert list(json.loads((conv / ".settings.json").read_text())) == ["s-other"]
    assert [p.name for p in home.rglob("*s-union*")] == []
    assert (home / "projects" / "-app-study" / "s-other.jsonl").exists()
    assert accounts.chat_users(app_db()) == {"s-other": user.id}
    with usage_db().connect() as db:
        assert [r[0] for r in db.execute("SELECT conversation FROM answers")] == ["s-other"]
        assert db.execute("SELECT COUNT(*) FROM calls").fetchone()[0] == 1
    assert llmcache.get(cache_db(), "k-s-union") is None and llmcache.get(cache_db(), "k-s-other") is not None
    assert anna.get("/api/me").json()["quota"]["used"] == 1                             # no question given back

    page = TestClient(app).get(f"/pub/{key}")
    assert page.status_code == 410 and "deleted the conversation" in page.text and "union" not in page.text.lower()
    assert public.featured(app_db()) == [] and not public.set_featured(app_db(), key, True)
    assert [c["name"] for c in anna.get("/api/conversations").json()] == ["2026-12-08-other.md"]
    assert found(anna) == []                                                            # nor in the search
    assert anna.delete("/api/conversations/2026-12-08-union.md").status_code == 404    # already gone
