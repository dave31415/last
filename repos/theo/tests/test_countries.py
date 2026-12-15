"""Signing in and signing up are kept to the US (theo.countries, theo.routes.auth)."""

from __future__ import annotations

import gzip
import os
from datetime import date

import httpx
import pytest
from fastapi.testclient import TestClient

from theo import accounts, countries
from theo.routes.auth import REFUSED_ABROAD
from tests.theo_app import app, app_db, configure, data_dir, state

US, GUAM, BELGIUM, NOWHERE, PRIVATE = "8.8.8.8", "20.0.0.1", "178.51.49.253", "200.1.1.1", "172.18.0.1"
LINES = """0.0.0.0,7.255.255.255,ZZ
8.0.0.0,19.255.255.255,US
20.0.0.0,20.255.255.255,GU
21.0.0.0,177.255.255.255,US
178.0.0.0,199.255.255.255,BE
200.0.0.0,255.255.255.255,ZZ
::,25ff:ffff:ffff:ffff:ffff:ffff:ffff:ffff,ZZ
2600::,2600:ffff:ffff:ffff:ffff:ffff:ffff:ffff,US
2601::,ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff,BE
"""
PASSWORD = "correct horse battery"
NEW = {"email": "ruth@example.com", "name": "Ruth", "password": PASSWORD, "answer": "Mulberry"}


@pytest.fixture(autouse=True)
def sign_in_on(monkeypatch, tmp_path):
    configure(monkeypatch, auth=True, data=tmp_path)
    state.sign_in_failures.clear()
    (tmp_path / countries.FILE).write_bytes(gzip.compress(LINES.encode()))


def at(address: str) -> TestClient:
    return TestClient(app, client=(address, 50000))


def sign_in(address: str, username: str, password: str = PASSWORD) -> httpx.Response:
    return at(address).post("/api/login", json={"username": username, "password": password})


def last_event() -> dict:
    return accounts.events(app_db())[0]


def test_the_country_of_an_address():
    of = lambda a: state.countries.of(data_dir(), a)
    assert [of(a) for a in (US, "19.255.255.255", "20.0.0.0", BELGIUM)] == ["US", "US", "GU", "BE"]
    assert of("2600:1::5") == "US" and of("2a02::1") == "BE" and of("::ffff:" + BELGIUM) == "BE"
    assert [of(a) for a in (NOWHERE, PRIVATE, "127.0.0.1", "testclient", "?")] == [""] * 5
    abroad = lambda a: state.countries.abroad(data_dir(), a)
    assert abroad(BELGIUM) and not any(abroad(a) for a in (US, GUAM, NOWHERE, PRIVATE))


def test_signing_in_from_abroad():
    anna = accounts.create_user(app_db(), "anna", "Anna", PASSWORD)
    accounts.create_user(app_db(), "boss", "Boss", PASSWORD, "owner")
    assert sign_in(US, "anna").status_code == 200 and sign_in(PRIVATE, "anna").status_code == 200
    right = sign_in(BELGIUM, "anna")
    assert right.status_code == 401 and last_event()["detail"] == "right password, but outside the US"
    # the same words for a right password, a wrong one and no account; none says why
    wrong, nobody = sign_in(BELGIUM, "anna", "x" * 12), sign_in(BELGIUM, "nobody")
    assert right.json() == wrong.json() == nobody.json() == {"detail": REFUSED_ABROAD}
    assert not any(w in REFUSED_ABROAD.lower() for w in ("us ", "country", "abroad", "states", "region"))
    assert sign_in(BELGIUM, "boss").status_code == 200                    # the owner can't be locked out
    accounts.set_abroad(app_db(), anna.id, True)
    assert sign_in(BELGIUM, "anna").status_code == 200


def test_someone_signed_in_stays_so_abroad():
    accounts.create_user(app_db(), "anna", "Anna", PASSWORD)
    cookie = sign_in(US, "anna").cookies["theo_login"]
    travelling = at(BELGIUM)
    travelling.cookies.set("theo_login", cookie)
    assert travelling.get("/api/me").status_code == 200


def test_signing_up_and_invitations_from_abroad():
    accounts.set_setting(app_db(), "signup_answer", "Mulberry Street")
    r = at(BELGIUM).post("/api/signup", json=NEW)
    assert r.status_code == 400 and r.json()["detail"] == REFUSED_ABROAD
    assert last_event()["detail"] == "outside the US; right answer"
    at(BELGIUM).post("/api/signup", json=NEW | {"answer": "Elm"})
    assert last_event()["detail"] == "outside the US; wrong answer: “Elm”"
    code = accounts.invite(app_db())
    assert at(BELGIUM).get(f"/api/invitations/{code}").json()["detail"] == REFUSED_ABROAD
    joining = {"username": "ben", "name": "Ben", "password": PASSWORD}
    assert at(BELGIUM).post(f"/api/invitations/{code}", json=joining).status_code == 400
    assert last_event()["detail"] == "outside the US; a good code"
    assert accounts.people(app_db()) == []
    assert at(US).post("/api/signup", json=NEW).status_code == 200
    assert at(US).post(f"/api/invitations/{code}", json=joining).status_code == 200   # still unused


def test_without_the_database_nothing_is_refused():
    (data_dir() / countries.FILE).unlink()
    accounts.create_user(app_db(), "anna", "Anna", PASSWORD)
    assert sign_in(BELGIUM, "anna").status_code == 200
    (data_dir() / countries.FILE).write_bytes(b"not a gzip file")
    assert sign_in(BELGIUM, "anna").status_code == 200


def test_the_admin_page_shows_countries_and_exceptions():
    anna = accounts.create_user(app_db(), "anna", "Anna", PASSWORD)
    accounts.create_user(app_db(), "boss", "Boss", PASSWORD, "owner")
    sign_in(BELGIUM, "anna")
    owner = at(US)
    owner.post("/api/login", json={"username": "boss", "password": PASSWORD})
    d = owner.get("/api/admin/events").json()
    assert d["countries"] and d["events"][0]["country"] == "BE"
    assert owner.post(f"/api/admin/people/{anna.id}", json={"abroad": True}).status_code == 200
    assert next(p for p in owner.get("/api/admin/people").json()["people"] if p["id"] == anna.id)["abroad"] is True
    assert sign_in(BELGIUM, "anna").status_code == 200
    (data_dir() / countries.FILE).unlink()
    assert owner.get("/api/admin/events").json()["countries"] is None


def test_fetch_takes_last_months_file_and_keeps_the_old_one_if_the_new_is_bad(monkeypatch):
    path, asked = data_dir() / countries.FILE, []
    os.utime(path, (0, 0))
    assert state.countries.of(data_dir(), US) == "US"
    body = gzip.compress(b"0.0.0.0,255.255.255.255,BE\n")

    def get(url, **_):
        asked.append(url[-14:-7])
        return httpx.Response(404 if "2027-01" in url else 200, content=body, request=httpx.Request("GET", url))

    monkeypatch.setattr(countries.httpx, "get", get)
    with pytest.raises(ValueError, match="only 1 ranges"):
        countries.fetch(data_dir(), date(2027, 1, 1))
    assert asked == ["2027-01", "2026-12"] and state.countries.of(data_dir(), US) == "US"
    monkeypatch.setattr(countries, "FEWEST", 1)
    assert countries.fetch(data_dir(), date(2027, 1, 1)) == ("2026-12", 1)
    assert state.countries.of(data_dir(), US) == "BE"                     # the new file is picked up
    assert not list(data_dir().glob("*.tmp"))
