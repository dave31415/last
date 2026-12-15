"""The lookup service: `st` commands answered by a process that has everything loaded already.

Each `st` command used to start from nothing: Python, the library's modules, the search model and
the passage vectors, before doing a moment's work (about a second for `st read` on the server,
several more for `st search`). `st server` loads them once, then forks a copy of itself for each
command (st.client sends it the command line, working folder and environment). A fork shares the
loaded memory, so a command starts warm; each runs in its own process, with its own settings read
from the environment its client sent (st.settings; ST_HIDE: the works that reader may not see)
and its own output, so commands can't affect one another and several run at once.

Theo starts it alongside the web server (theo.api); without it, `st` runs each command itself, as
before. The socket is DATA/st.sock (ST_SOCKET to move it).

The search model runs single-threaded (st.index.vectors): a process with a thread pool can't be
forked safely, and embedding one question takes milliseconds anyway.
"""

from __future__ import annotations

import io
import json
import os
import signal
import socket
import sys
import time
import traceback
from pathlib import Path

import typer

from st.index import vectors as V
from st.settings import Settings
from st.settings import load as load_settings


def _preload(index_path: Path) -> None:
    """What a command would otherwise load: the search model and this index's vectors. (The modules
    are loaded already: the `st server` command, which calls serve(), imports them all.)"""
    try:
        V._load(index_path)
        V.embed_query("warm up")
    except Exception as e:                    # no index or vectors yet: commands will say so
        print(f"st server: vectors not loaded ({e})", file=sys.stderr, flush=True)


def _vectors_stamp(index_path: Path) -> tuple:
    """When the vectors were last written: a rebuilt index (st index, deploy/push-data.sh) is
    reloaded before the next command, so no command reads stale vectors."""
    return tuple(p.stat().st_mtime if p.exists() else 0 for p in V.files(index_path))


def _run(conn: socket.socket, app: typer.Typer, mine: Settings) -> None:
    """In the forked child: read one command, run it with `app` under its client's settings, send
    back its output and exit status. `mine`: the service's own settings."""
    with conn.makefile("rb") as f:
        req = json.loads(f.readline())
    theirs = load_settings(req.get("env") or {})
    # The client and the service must read the same library. A command from a client pointed at
    # another one (the tests' fixture, say) is refused, and it runs itself.
    if (theirs.data, theirs.texts) != (mine.data, mine.texts):
        conn.sendall(json.dumps({"refused": "another library"}).encode() + b"\n")
        return
    try:
        os.chdir(req.get("cwd") or "/")
    except OSError:
        pass
    out, err = io.TextIOWrapper(io.BytesIO(), encoding="utf-8"), io.TextIOWrapper(io.BytesIO(), encoding="utf-8")
    sys.stdout, sys.stderr, sys.stdin = out, err, io.StringIO("")
    code = 0
    try:
        app(args=req.get("argv") or [], prog_name="st", standalone_mode=True, obj=theirs)
    except SystemExit as e:
        code = e.code if isinstance(e.code, int) else (0 if e.code is None else 1)
    except BaseException as e:                # a bug: report it like a crashed command would
        traceback.print_exc()
        code = 1
        del e
    for stream in (out, err):
        stream.flush()
    reply = {"code": code, "out": out.buffer.getvalue().decode("utf-8", "replace"),
             "err": err.buffer.getvalue().decode("utf-8", "replace")}
    conn.sendall(json.dumps(reply).encode() + b"\n")


def serve(app: typer.Typer, settings: Settings, path: Path | None = None) -> None:
    """Answer `st` commands, each run with `app` (the commands, st.cli.app) in a fork of this process."""
    path = path or settings.socket
    t = time.monotonic()
    _preload(settings.index_db)
    stamp = _vectors_stamp(settings.index_db)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.unlink(missing_ok=True)
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(str(path))
    os.chmod(path, 0o600)                     # this user only
    srv.listen(64)
    signal.signal(signal.SIGCHLD, signal.SIG_IGN)   # children are reaped automatically
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))   # stopped: remove the socket (finally)
    print(f"st server: ready on {path} ({time.monotonic() - t:.1f}s to load)", flush=True)
    try:
        while True:
            conn, _ = srv.accept()
            if _vectors_stamp(settings.index_db) != stamp:     # the index was rebuilt: load the new vectors
                V._load.cache_clear()
                _preload(settings.index_db)
                stamp = _vectors_stamp(settings.index_db)
            if os.fork() == 0:                # the child answers this command and exits
                srv.close()
                # A command's own subprocesses must report their exit status as usual.
                signal.signal(signal.SIGCHLD, signal.SIG_DFL)
                signal.signal(signal.SIGTERM, signal.SIG_DFL)
                try:
                    _run(conn, app, settings)
                except BaseException:
                    pass
                finally:
                    os._exit(0)
            conn.close()
    finally:
        srv.close()
        path.unlink(missing_ok=True)
