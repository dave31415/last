"""The lookup service (st.server) and the `st` client (st.client): commands answered by the warm
service give exactly what running them directly gives, each with its own environment."""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import pytest


def st(*args, env=None):
    """Run `st` through the client, as the agent's Bash tool does."""
    r = subprocess.run([sys.executable, "-m", "st.client", *args], capture_output=True, text=True,
                       env={**os.environ, **(env or {})}, timeout=120)
    return r.returncode, r.stdout, r.stderr


@pytest.fixture
def service():
    # A short folder: a socket's path may be at most 104 characters on a Mac, and pytest's own
    # temporary folders are longer than that.
    folder = Path(tempfile.mkdtemp(prefix="st-"))
    sock = folder / "st.sock"
    proc = subprocess.Popen([sys.executable, "-m", "st.client", "server"], env={**os.environ, "ST_SOCKET": str(sock)},
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    for _ in range(300):
        if sock.exists():
            break
        time.sleep(0.1)
    if not sock.exists():
        proc.kill()
        pytest.fail("the service didn't start:\n" + proc.communicate()[0])
    yield str(sock)
    proc.terminate()
    proc.wait(10)
    assert not sock.exists()                              # it cleans up after itself
    shutil.rmtree(folder, ignore_errors=True)


def test_commands_through_the_service_match_running_them_directly(service):
    on = {"ST_SOCKET": service, "ST_SERVICE_ONLY": "1"}   # answered by the service, or fails
    for args in (["read", "hc.ld1.q1"], ["toc", "hc"], ["search", "comfort in life and death", "-c", "all", "-k", "2"],
                 ["read", "no.such.node"], ["nosuchcommand"]):
        assert st(*args, env=on) == st(*args, env={"ST_DIRECT": "1"}), args
    code, out, _ = st("read", "hc.ld1.q1", env=on)
    assert code == 0 and out


def test_each_command_keeps_its_own_environment(service):
    """ST_HIDE (the works a reader may not see) is the client's, command by command."""
    on = {"ST_SOCKET": service, "ST_SERVICE_ONLY": "1"}   # answered by the service, or fails
    shown = st("read", "hc.ld1.q1", env=on)
    hidden = st("read", "hc.ld1.q1", env={**on, "ST_HIDE": "hc"})
    assert shown[0] == 0 and hidden[0] != 0
    assert hidden == st("read", "hc.ld1.q1", env={"ST_DIRECT": "1", "ST_HIDE": "hc"})
    assert st("read", "hc.ld1.q1", env=on) == shown         # the next command isn't affected


def test_a_client_on_another_library_runs_the_command_itself(service, tmp_path):
    code, out, err = st("read", "hc.ld1.q1", env={"ST_SOCKET": service, "ST_DATA": str(tmp_path / "elsewhere")})
    assert code != 0 and "index" in (out + err).lower()       # it looked in the other (empty) library


def test_without_a_service_st_runs_the_command_itself(tmp_path):
    stale = tmp_path / "st.sock"
    stale.write_text("")                                      # a socket file left behind, nothing listening
    assert st("read", "hc.ld1.q1", env={"ST_SOCKET": str(stale)}) == st("read", "hc.ld1.q1", env={"ST_DIRECT": "1"})
    assert st("read", "hc.ld1.q1", env={"ST_SOCKET": str(tmp_path / "none.sock")})[0] == 0
    assert st("read", "hc.ld1.q1", env={"ST_SOCKET": str(stale), "ST_SERVICE_ONLY": "1"})[0] == 3


def test_the_stop_hook_runs_in_its_own_process(monkeypatch):
    """save-conversation reads the hook's JSON on stdin, which a command run by the service never
    sees: handed over, every conversation went unsaved."""
    from st import client
    import st.cli
    monkeypatch.setattr(client, "_via_service", lambda argv, sock: pytest.fail(f"handed to the service: {argv}"))
    ran = []
    monkeypatch.setattr(st.cli, "app", lambda **kw: ran.append(sys.argv[1:]))
    monkeypatch.setattr(sys, "argv", ["st", "save-conversation"])
    monkeypatch.delenv("ST_DIRECT", raising=False)
    monkeypatch.delenv("ST_SERVICE_ONLY", raising=False)
    client.main()
    assert ran == [["save-conversation"]]
