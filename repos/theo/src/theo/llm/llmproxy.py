"""A local pass-through for the agent's Anthropic API calls, with a response cache.

Each chat's Claude Code process is pointed here (ANTHROPIC_BASE_URL=http://127.0.0.1:PORT/llm/<sid>),
and every request is forwarded unchanged to the real API, unless theo.llm.llmcache already holds the
response to that exact request, in which case it is replayed. THEO_LLM_LOG=<dir> writes each request
body to that directory (used to see which parts of a request vary between identical questions).
"""

from __future__ import annotations

import itertools
import json
import logging
import secrets
from pathlib import Path

import httpx
from fastapi import APIRouter, Request
from fastapi.responses import Response, StreamingResponse

from theo.llm import costs, llmcache
from theo import settings as theo_settings
from theo.store import AppDb, CacheDb

HOP = {"host", "content-length", "connection", "keep-alive", "transfer-encoding", "accept-encoding",
       "proxy-authorization", "te", "upgrade"}
RESP_DROP = {"content-length", "connection", "keep-alive", "transfer-encoding", "content-encoding"}

log = logging.getLogger("theo.llmproxy")
router = APIRouter()


class Proxy:
    """One server's pass-through (part of theo.state.AppState): the secret paths in use, each
    chat's cache counts, and the connection to the real API."""

    def __init__(self, base: str, upstream: str) -> None:
        """base: this pass-through's own address (theo.settings: llm_base). upstream: where calls
        really go."""
        self.base = base
        self.upstream = upstream
        # The paths in use: each chat's secret key (theo.chat.session.Session.key) and the one-call
        # writers', with what they serve ({"user_id", "chat", "kind"}, for theo.llm.costs). Anything
        # else is refused, so the pass-through can't be used from outside, even for cached responses.
        self.keys: dict[str, dict] = {}
        self.stats = llmcache.Stats()
        self.http: httpx.AsyncClient | None = None        # opened on first use
        self.logged = itertools.count(1)                    # numbers the request bodies written (llm_log)

    def register(self, **meta) -> str:
        """A new secret path, serving `meta`. Give url(key) to the agent; release(key) when done."""
        key = secrets.token_hex(16)
        self.keys[key] = meta
        return key

    def url(self, key: str) -> str:
        """What an agent is given as the API's address (ANTHROPIC_BASE_URL)."""
        return f"{self.base}/{key}"

    def release(self, key: str) -> None:
        self.keys.pop(key, None)
        self.stats.forget(key)

    def client(self) -> httpx.AsyncClient:
        if self.http is None:
            self.http = httpx.AsyncClient(base_url=self.upstream, timeout=httpx.Timeout(600, connect=20))
        return self.http

    async def close(self) -> None:
        if self.http is not None:
            await self.http.aclose()
            self.http = None


def _record(app: AppDb, meta: dict, path: str, ctype: str, payload: bytes, cached: bool = False) -> None:
    """Log a finished Messages API call's tokens and cost (theo.llm.costs) against what its path
    serves (`meta`); never fails the reply."""
    if not path.rstrip("/").endswith("v1/messages"):
        return                                   # token counting and the like cost nothing
    try:
        found = costs.usage_from(ctype, payload)
        if found:
            costs.record(app, meta, *found, cached=cached)
    except Exception:                            # cost tracking must never break an answer
        log.exception("cost record failed", extra={"chat": meta.get("chat")})


def _log(d: Path, n: int, sid: str, path: str, body: bytes) -> None:
    """Write the request's body to the folder `d` (theo.settings: llm_log), as its n-th file."""
    Path(d).mkdir(parents=True, exist_ok=True)
    try:
        data = json.loads(body)
    except ValueError:
        data = {"raw": body.decode("utf-8", "replace")}
    name = f"{n:04d}-{sid[:8]}-{path.replace('/', '_')}.json"
    (Path(d) / name).write_text(json.dumps(data, indent=1, ensure_ascii=False))


def _replay(app: AppDb, cache: CacheDb, proxy: Proxy, sid: str, path: str, k: str, method: str) -> Response | None:
    """The cached response to this request, if there is one (counted, and costed as cached)."""
    cached = llmcache.get(cache, k)
    if not cached:
        return None
    proxy.stats.record(sid, hit=True)
    ctype, payload = cached
    _record(app, proxy.keys[sid], path, ctype, payload, cached=True)
    log.debug("%s %s: from the cache", method, path, extra={"chat": proxy.keys[sid].get("chat")})
    return Response(payload, status_code=200, headers={"content-type": ctype, "x-theo-cache": "hit"})


def _model(body: bytes) -> str:
    try:
        return json.loads(body).get("model", "")
    except ValueError:
        return ""


async def _relay(r: httpx.Response, store, what: str, about: dict) -> Response:
    """Pass the API's response `r` on, streamed if it is a stream, and give its whole body to
    store() when it has all arrived. what: the request, for the log."""
    out_headers = {k: v for k, v in r.headers.items() if k.lower() not in RESP_DROP}
    if "text/event-stream" in r.headers.get("content-type", ""):
        if r.status_code >= 400:
            log.warning("%s: the API answered %d", what, r.status_code, extra=about)

        async def stream():
            buf = bytearray()
            try:
                async for chunk in r.aiter_raw():
                    buf.extend(chunk)
                    yield chunk
                store(bytes(buf))           # only a stream that ran to the end (a stopped one isn't
                                            # recorded: Anthropic bills what it generated before Stop)
            finally:
                await r.aclose()

        return StreamingResponse(stream(), status_code=r.status_code, headers=out_headers)
    content = await r.aread()
    await r.aclose()
    if r.status_code >= 400:
        log.warning("%s: the API answered %d: %s", what, r.status_code,
                    content[:300].decode("utf-8", "replace"), extra=about)
    store(content)
    return Response(content, status_code=r.status_code, headers=out_headers)


@router.api_route("/llm/{sid}/{path:path}", methods=["GET", "HEAD", "POST", "PUT", "DELETE", "PATCH"],
                  include_in_schema=False)
async def forward(sid: str, path: str, request: Request):
    proxy: Proxy = request.app.state.theo.proxy          # theo.state.AppState (which imports this module)
    keys = proxy.keys
    if sid not in keys:
        return Response(status_code=404)
    settings = theo_settings.of(request.app)
    state = request.app.state.theo
    app, cache = state.app_db(settings.data), state.cache_db(settings.data)
    post, what = request.method == "POST", f"{request.method} {path}"
    body = await request.body()
    if post and settings.llm_log:
        _log(settings.llm_log, next(proxy.logged), sid, path, body)
    k = llmcache.key(path, body, {h.lower(): v for h, v in request.headers.items()}) \
        if post and settings.cache else None
    if k and sid not in proxy.stats.bypass:
        replayed = _replay(app, cache, proxy, sid, path, k, request.method)
        if replayed:
            return replayed
    if k:
        proxy.stats.record(sid, hit=False)
    model = _model(body) if k else ""

    headers = {h: v for h, v in request.headers.items() if h.lower() not in HOP}
    headers["accept-encoding"] = "identity"
    upstream = proxy.client().build_request(request.method, "/" + path, params=request.query_params,
                                            headers=headers, content=body)
    about = {"chat": keys[sid].get("chat")}
    try:
        r = await proxy.client().send(upstream, stream=True)
    except httpx.HTTPError as e:                 # Claude Code sees a failed request and retries
        log.warning("%s: no response from the API (%s: %s)", what, type(e).__name__, e, extra=about)
        raise
    log.debug("%s: %d", what, r.status_code, extra=about)
    ctype = r.headers.get("content-type", "")

    def store(payload: bytes) -> None:
        if post and r.status_code == 200:
            _record(app, keys.get(sid) or {}, path, ctype, payload)
        if k and r.status_code == 200 and llmcache.complete(ctype, payload):
            llmcache.put(cache, k, model, ctype, payload, chat=keys.get(sid, {}).get("chat"))

    return await _relay(r, store, what, about)
