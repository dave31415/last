"""Every test runs on the small fixture library in tests/fixtures/ (see make.py there), never on
the real data/ or texts/: ST_DATA and ST_TEXTS are set before any `st` module is imported, and
the index is built once per test session into a temporary directory."""

from __future__ import annotations

import os
import shutil
import tempfile
from pathlib import Path

import pytest

FIXTURES = Path(__file__).resolve().parent / "fixtures"
_DATA = Path(tempfile.mkdtemp(prefix="st-test-data-"))
os.environ["ST_DATA"] = str(_DATA)
os.environ["ST_TEXTS"] = str(FIXTURES / "texts")


def pytest_addoption(parser):
    parser.addoption("--update-golden", action="store_true",
                     help="Record the st commands' output afresh (tests/test_cli_golden.py)")


@pytest.fixture(scope="session", autouse=True)
def library():
    """The fixture library, ingested and indexed into ST_DATA."""
    from st.index.build import build
    from st.index.database import IndexDb
    from st.settings import load
    settings = load()
    shutil.copytree(FIXTURES / "books", settings.books_dir)
    stats = build(IndexDb(settings.index_db), settings.books_dir, settings.texts, FIXTURES / "glossary.yaml")
    yield stats
    shutil.rmtree(_DATA, ignore_errors=True)


@pytest.fixture(autouse=True)
def no_sign_in(monkeypatch):
    """API tests run as the local owner (`theo serve --no-auth`); tests/test_accounts.py turns
    sign-in back on."""
    from tests.theo_app import configure    # here: the app's modules read ST_DATA when imported
    configure(monkeypatch, auth=False)


@pytest.fixture(autouse=True)
def fresh_attempt_counter():
    """Failed sign-ins and invitation codes are counted per address; each test starts at zero."""
    from tests.theo_app import state
    state.sign_in_failures.clear()
    yield
    state.sign_in_failures.clear()


@pytest.fixture(autouse=True)
def no_save_wait(monkeypatch):
    """No Stop hook runs in tests, so don't wait for one to save the conversation after an answer."""
    import theo.chat.session
    monkeypatch.setattr(theo.chat.session, "SAVE_WAIT", 0)
