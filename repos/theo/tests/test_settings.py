"""Settings: the environment is read in two places only, st.settings and theo.settings."""

from __future__ import annotations

import ast
import re
from pathlib import Path

from st import settings as st_settings
from theo import settings as theo_settings

SRC = Path(__file__).resolve().parents[1] / "src"
ENVIRONMENT = re.compile(r"\bos\.(environ|getenv|putenv|unsetenv)\b|\bfrom os import\b.*\b(environ|getenv)\b")


def test_only_the_settings_modules_touch_the_environment():
    allowed = {SRC / "st" / "settings.py", SRC / "theo" / "settings.py"}
    found = [f"{p.relative_to(SRC)}:{n}: {line.strip()}"
             for p in sorted(SRC.rglob("*.py")) if p not in allowed
             for n, line in enumerate(p.read_text(encoding="utf-8").splitlines(), 1)
             if ENVIRONMENT.search(line)]
    assert not found, "read settings in st.settings or theo.settings and pass them in:\n" + "\n".join(found)


def test_no_module_keeps_state_in_a_global():
    found = [f"{p.relative_to(SRC)}:{n}: {line.strip()}" for p in sorted(SRC.rglob("*.py"))
             for n, line in enumerate(p.read_text(encoding="utf-8").splitlines(), 1)
             if re.match(r"\s*global\s", line)]
    assert not found, "keep state in an object its owner holds (theo.state.AppState):\n" + "\n".join(found)


def test_st_settings_defaults_and_each_variable(tmp_path):
    s = st_settings.load({})
    assert (s.data, s.texts, s.socket) == (st_settings.ROOT / "data", st_settings.ROOT / "texts",
                                           st_settings.ROOT / "data" / "st.sock")
    assert not s.direct and not s.service_only and s.hidden == frozenset() and s.reader_settings == ""
    assert s.typesafe_api_key == "" and s.typesafe_api_key_file == st_settings.DEFAULT_KEY_FILE
    s = st_settings.load({"ST_DATA": str(tmp_path), "ST_TEXTS": "/texts", "ST_DIRECT": "1", "ST_SERVICE_ONLY": "1",
                          "ST_HIDE": "grudem,,bavinck", "THEO_SETTINGS": "[]", "TYPESAFE_API_KEY": " k ",
                          "TYPESAFE_API_KEY_FILE": "/keys/jev"})
    assert s.data == tmp_path and s.texts == Path("/texts")
    assert s.socket == tmp_path / "st.sock"                       # beside the data, unless ST_SOCKET moves it
    assert st_settings.load({"ST_DATA": str(tmp_path), "ST_SOCKET": "/run/st.sock"}).socket == Path("/run/st.sock")
    assert s.direct and s.service_only and s.hidden == {"grudem", "bavinck"} and s.reader_settings == "[]"
    assert s.typesafe_api_key == "k" and s.typesafe_api_key_file == Path("/keys/jev")


def test_what_theo_sets_for_an_agent_is_what_st_loads():
    env = st_settings.for_agent(frozenset({"grudem", "bavinck"}), '[["Bible", "KJV"]]')
    assert env == {"ST_HIDE": "bavinck,grudem", "THEO_SETTINGS": '[["Bible", "KJV"]]'}
    s = st_settings.load(env)
    assert s.hidden == {"grudem", "bavinck"} and s.reader_settings == '[["Bible", "KJV"]]'
    assert st_settings.for_agent() == {}                          # nothing hidden, no settings: nothing set
    assert not s.from_reader                                      # the owner's chat
    assert st_settings.load(st_settings.for_agent(reader=True)).from_reader


def test_theo_settings_defaults_and_each_variable():
    s = theo_settings.load({})
    assert s == theo_settings.Settings()
    assert (s.port, s.auth, s.cache, s.lookups, s.log_level) == (8000, True, True, True, "INFO")
    assert s.upstream == "https://api.anthropic.com" and s.llm_log is None
    assert s.claude_home == Path.home() / ".claude" and s.llm_base == "http://127.0.0.1:8000/llm"
    s = theo_settings.load({"THEO_PORT": "8767", "THEO_AUTH": "off", "THEO_CACHE": "no", "THEO_LOOKUPS": "0",
                            "THEO_LOG_LEVEL": "debug", "THEO_LLM_LOG": "/tmp/llm", "CLAUDE_CONFIG_DIR": "/c"})
    assert (s.port, s.auth, s.cache, s.lookups, s.log_level) == (8767, False, False, False, "DEBUG")
    assert s.llm_log == Path("/tmp/llm") and s.claude_home == Path("/c")
    assert s.llm_base == "http://127.0.0.1:8767/llm"


def test_where_the_agents_api_calls_really_go():
    load = lambda **env: theo_settings.load(env).upstream
    assert load(ANTHROPIC_BASE_URL="https://gateway.example/") == "https://gateway.example"
    # the agent's own copy points back at Theo's pass-through: never upstream
    assert load(ANTHROPIC_BASE_URL="http://127.0.0.1:8000/llm/abc") == "https://api.anthropic.com"
    assert load(THEO_UPSTREAM="https://up.example", ANTHROPIC_BASE_URL="https://gateway.example") == "https://up.example"


def test_serve_options_reach_a_reloading_server(monkeypatch):
    for name in ("THEO_PORT", "THEO_AUTH", "THEO_CACHE"):
        monkeypatch.setenv(name, "")           # so that what export() sets is undone after the test
    chosen = theo_settings.Settings(port=9001, auth=False, cache=False)
    theo_settings.export(chosen)
    again = theo_settings.load()
    assert (again.port, again.auth, again.cache) == (9001, False, False)


def test_theo_uses_only_the_library_s_public_names():
    """Theo asks st for what it needs: no private names imported, no SQL on the index's tables."""
    for path in (st_settings.ROOT / "src" / "theo").rglob("*.py"):
        text = path.read_text()
        assert not re.search(r"^\s*from st[\w.]* import .*\b_\w", text, re.M), path
        assert not re.search(r"\b(FROM|JOIN) (nodes|works|passages|verses|meta)\b", text), path


# Where SQL may be written: the modules that own a database's tables.
SQL_HOMES = ("st/index/", "st/cite.py",
             "theo/store/", "theo/accounts/", "theo/feedback.py", "theo/public.py",
             "theo/llm/costs.py", "theo/llm/llmcache.py",
             "theo/chat/usage.py", "theo/chat/summarize.py", "theo/chat/search.py",
             "theo/scripture/summaries.py", "theo/scripture/explain.py", "theo/scripture/intros.py",
             "theo/search.py")


def test_sql_is_written_only_in_the_modules_that_own_the_tables():
    src = st_settings.ROOT / "src"
    for path in src.rglob("*.py"):
        name = path.relative_to(src).as_posix()
        if not name.startswith(SQL_HOMES):
            assert not re.search(r"\.(execute|executemany|executescript)\(", path.read_text()), name


def test_tables_are_defined_only_in_sql_files():
    for path in (st_settings.ROOT / "src").rglob("*.py"):
        assert "CREATE TABLE" not in path.read_text() and "CREATE VIRTUAL TABLE" not in path.read_text(), path


def test_a_query_is_named_before_it_is_run():
    """db.execute(sql, args), never db.execute("SELECT …", args): the SQL is built on its own line."""
    for path in (st_settings.ROOT / "src").rglob("*.py"):
        for call in ast.walk(ast.parse(path.read_text())):
            if (isinstance(call, ast.Call) and isinstance(call.func, ast.Attribute) and call.args
                    and call.func.attr in ("execute", "executemany", "executescript")):
                assert isinstance(call.args[0], (ast.Name, ast.Attribute, ast.Call)), f"{path}:{call.lineno}"
