"""theo — run the Theo web app."""

from __future__ import annotations

import json
from dataclasses import replace
from pathlib import Path

import typer
import uvicorn

from st.bible import BOOKS
from st.index.database import IndexDb
from theo.paths import SOURCE, WEB_DIST
import asyncio

from theo import accounts, bookqueue, countries
from theo.llm import costs, llmcache
from theo.scripture import intros
from theo.chat import usage
from theo import settings as theo_settings
from theo.api import create_app
from theo.settings import Settings
from theo.store import AppDb, CacheDb, UsageDb

app = typer.Typer(add_completion=False, no_args_is_help=True, help="Theo, the study library's web app.")


@app.callback()
def main():
    """Theo, the study library's web app."""


def _settings(ctx: typer.Context) -> Settings:
    """The settings this run of `app` was given (run)."""
    if not isinstance(ctx.obj, Settings):
        raise RuntimeError("the theo commands need their settings: app(obj=theo.settings.load())")
    return ctx.obj


def run() -> None:
    """The `theo` command: load the settings once and give them to the command that runs."""
    app(obj=theo_settings.load())


@app.command()
def serve(ctx: typer.Context, port: int = typer.Option(8000, "--port", "-p"),
          host: str = typer.Option("127.0.0.1", "--host", help="0.0.0.0 to listen beyond this machine (a server)"),
          reload: bool = typer.Option(False, "--reload", help="Restart on code changes (development)"),
          no_cache: bool = typer.Option(False, "--no-cache",
                                        help="Don't use or fill the API response cache (same as THEO_CACHE=0)"),
          no_auth: bool = typer.Option(False, "--no-auth",
                                       help="No sign-in: you are the owner (this machine only)")):
    """Serve Theo on http://127.0.0.1:PORT (this machine only, unless --host)."""
    if no_auth and host not in ("127.0.0.1", "localhost"):
        raise typer.BadParameter("--no-auth only works with --host 127.0.0.1", param_hint="--no-auth")
    settings = _settings(ctx)
    if not settings.auth and host not in ("127.0.0.1", "localhost"):
        raise typer.BadParameter("THEO_AUTH=off (no sign-in: everyone is the owner) only works with "
                                 "--host 127.0.0.1. Unset it to serve Theo to others.", param_hint="--host")
    # The port: the agent's API calls come back through this server.
    settings = replace(settings, port=port, cache=settings.cache and not no_cache,
                       auth=settings.auth and not no_auth)
    if settings.auth and accounts.owner(AppDb(settings.data)) is None:
        typer.echo("No owner account yet: create one with `theo user add USERNAME --owner` "
                   "(or use --no-auth on this machine).")
    typer.echo(f"API response cache: {'on' if settings.cache else 'off'} ({CacheDb(settings.data).path})")
    if not (WEB_DIST / "index.html").exists():
        typer.echo("Note: web/dist is not built, so only the API is served. "
                   "Run `npm run build` in web/, or `npm run dev` there for development.")
    if reload:
        # uvicorn starts the app afresh, in another process, on each change: it is given the app's
        # name, and the settings go by the environment (create_app loads them there).
        theo_settings.export(settings)
        uvicorn.run("theo.api:create_app", factory=True, host=host, port=port, reload=True,
                    reload_dirs=[str(SOURCE)])
    else:
        uvicorn.run(create_app(settings), host=host, port=port)


cache_app = typer.Typer(no_args_is_help=True, help="The API response cache (data/llm_cache.db).")
app.add_typer(cache_app, name="cache")


@cache_app.command("info")
def cache_info(ctx: typer.Context):
    """How many responses are cached, their size, and how often they were reused."""
    cache_db = CacheDb(_settings(ctx).data)
    i = llmcache.info(cache_db)
    typer.echo(f"{i['path']}\n{i['entries']:,} responses, {i['bytes'] / 1e6:.1f} MB, reused {i['hits']:,} times (counts restart when Refresh replaces a response)"
               + (f"\noldest {i['oldest']}, newest {i['newest']}" if i["entries"] else ""))
    typer.echo(f"cache is {'on' if _settings(ctx).cache else 'off (THEO_CACHE=0)'}")


@cache_app.command("clear")
def cache_clear(ctx: typer.Context, yes: bool = typer.Option(False, "--yes", "-y", help="Don't ask for confirmation")):
    """Delete every cached response."""
    cache_db = CacheDb(_settings(ctx).data)
    n = llmcache.info(cache_db)["entries"]
    if not n:
        typer.echo("The cache is already empty.")
        return
    if not yes:
        typer.confirm(f"Delete all {n:,} cached responses?", abort=True)
    llmcache.clear(cache_db)
    typer.echo(f"Deleted {n:,} cached responses.")


@app.command("usage")
def usage_report(ctx: typer.Context):
    """What context the agent was sent and what it used (data/usage.db)."""
    usage_db = UsageDb(_settings(ctx).data)
    index_db = IndexDb(_settings(ctx).index_db)
    typer.echo(usage.report_text(usage_db, index_db))


user_app = typer.Typer(no_args_is_help=True, help="Accounts (data/app.db).")
app.add_typer(user_app, name="user")


def _new_password() -> str:
    return typer.prompt("Password (10+ characters)", hide_input=True, confirmation_prompt=True)


@user_app.command("add")
def user_add(ctx: typer.Context, username: str,
             name: str = typer.Option(None, "--name", help="Display name (default: the username)"),
             owner: bool = typer.Option(False, "--owner", help="The owner: every work, no quota, can invite")):
    """Create an account directly (the owner's, usually; friends join by invitation)."""
    app_db = AppDb(_settings(ctx).data)
    try:
        u = accounts.create_user(app_db, username, name or username, _new_password(), "owner" if owner else "friend")
    except accounts.AccountError as e:
        raise typer.BadParameter(str(e))
    typer.echo(f"Created {u.role} {u.username}.")


@user_app.command("list")
def user_list(ctx: typer.Context):
    """Every account, with its role, status, questions and whether it is disabled."""
    app_db = AppDb(_settings(ctx).data)
    for u in accounts.people(app_db):
        typer.echo(f"- {u['username']} ({u['name']}) · {u['role']} · {u['status']}"
                   + (" (waiting for approval)" if u["waiting"] else "")
                   + f" · {u['total']} questions · since {u['created'][:10]}"
                   + (" · disabled" if u["disabled"] else ""))


@user_app.command("approve")
def user_approve(ctx: typer.Context, username: str,
                 limit: int = typer.Option(None, "--limit", help="Questions a day (default: the admin page's Questions a day)")):
    """Approve someone who signed up: from their free trial to the daily limit."""
    app_db = AppDb(_settings(ctx).data)
    try:
        uid = next(u["id"] for u in accounts.people(app_db) if u["username"].lower() == username.lower())
        accounts.set_status(app_db, uid, "approved")
        if limit is not None:
            accounts.set_limit(app_db, uid, limit)
    except StopIteration:
        raise typer.BadParameter(f"No user {username!r}")
    except accounts.AccountError as e:
        raise typer.BadParameter(str(e))
    typer.echo(f"{username} approved.")


@user_app.command("password")
def user_password(ctx: typer.Context, username: str):
    """Set a new password for an account."""
    app_db = AppDb(_settings(ctx).data)
    try:
        accounts.set_password(app_db, username, _new_password())
    except accounts.AccountError as e:
        raise typer.BadParameter(str(e))
    typer.echo("Password changed.")


@user_app.command("disable")
def user_disable(ctx: typer.Context, username: str,
                 enable: bool = typer.Option(False, "--enable", help="Enable it again")):
    """Stop an account signing in (and sign it out everywhere), or --enable it again."""
    app_db = AppDb(_settings(ctx).data)
    try:
        accounts.set_disabled(app_db, username, not enable)
    except accounts.AccountError as e:
        raise typer.BadParameter(str(e))
    typer.echo(f"{username} {'enabled' if enable else 'disabled'}.")


@app.command("invite")
def invite(ctx: typer.Context,
           note: str = typer.Option("", "--note", "-n", help="Who it's for, to recognise it later"),
           url: str = typer.Option(None, "--url", help="Theo's address (default: the admin page's Site address, else localhost)")):
    """Make an invitation link for a friend (valid for 14 days, usable once)."""
    app_db = AppDb(_settings(ctx).data)
    token = accounts.invite(app_db, "friend", note)
    base = (url or accounts.site_url(app_db) or "http://127.0.0.1:8000").rstrip("/")
    typer.echo(f"{base}/join/{token}")


@app.command("signup")
def signup(ctx: typer.Context,
           question: str = typer.Option(None, "--question", help="The question (default: the street the church is on)"),
           close: bool = typer.Option(False, "--close", help="Close sign-up (invitations still work)")):
    """Open sign-up: set the question new readers must answer, and its answer (asked for here, so
    it stays out of the shell history; kept in data/app.db, never in the repository)."""
    app_db = AppDb(_settings(ctx).data)
    if close:
        accounts.set_setting(app_db, "signup_answer", "")
        typer.echo("Sign-up is closed.")
        return
    if question:
        accounts.set_setting(app_db, "signup_question", question)
    q, _ = accounts.signup_question(app_db)
    answer = typer.prompt(f"Answer to \"{q}\"", hide_input=True)
    accounts.set_setting(app_db, "signup_answer", " ".join(answer.split()))
    typer.echo(f"Sign-up is open. New readers answer \"{q}\" and get {accounts.trial_questions(app_db)} free questions.")


@app.command("countries")
def countries_fetch(ctx: typer.Context):
    """Download which country each address is in (DB-IP's free database), so that signing in and
    signing up are kept to the US. Run monthly; a running Theo picks up the new file by itself."""
    month, count = countries.fetch(_settings(ctx).data)
    typer.echo(f"Country database for {month}: {count:,} ranges of addresses.")


@app.command("costs")
def costs_report(ctx: typer.Context, days: int = typer.Option(7, "--days", "-d", help="How many days back")):
    """What the API cost, by user, purpose, model and day (data/app.db; the Console has the bill)."""
    app_db = AppDb(_settings(ctx).data)
    typer.echo(costs.report_text(app_db, days))


@app.command("book-queue")
def book_queue(ctx: typer.Context):
    """Gather the books answers recommend adding into improvements/book-queue.md, most often first
    (theo.bookqueue). Asks a small model only about sections it hasn't seen."""
    app_db = AppDb(_settings(ctx).data)
    path, n, new, todo = bookqueue.run(app_db)
    typer.echo(f"{path}: {todo} works to consider, from {n} sections ({new} new).")


intros_app = typer.Typer(no_args_is_help=True, help="Introductions to the books of the Bible (data/app.db).")
app.add_typer(intros_app, name="intros")


@intros_app.command("write")
def intros_write(ctx: typer.Context,
                 books: list[str] = typer.Argument(None, help='Books, e.g. Romans "1 Cor" Psalms'),
                 every: bool = typer.Option(False, "--all", help="All 66 books"),
                 again: bool = typer.Option(False, "--again", help="Write again those already written")):
    """Write books' introductions ahead of time, for the Bible reader (one call each, about 5–10
    cents; cost kind `intro`). Books already written are left alone unless --again."""
    if every == bool(books):
        raise typer.BadParameter("Name the books, or give --all (not both).")
    names = [name for name, _ in BOOKS] if every else []
    for b in books or []:
        name = intros.book_of(b)
        if not name:
            raise typer.BadParameter(f"Not a book of the Bible: {b!r}")
        names.append(name)
    app_db = AppDb(_settings(ctx).data)
    todo = [n for n in dict.fromkeys(names) if again or not intros.saved(app_db, n, hidden_too=True)]
    if not todo:
        typer.echo("All written already (--again to write them again).")
        return
    db = IndexDb(_settings(ctx).index_db).connect(intros.withheld())

    def done(book: str, r: dict | str) -> None:
        if isinstance(r, str):
            typer.echo(f"{intros.title(book)}: failed ({r})")
        else:
            names = ", ".join(dict.fromkeys(s["name"] for s in r["sources"]))
            flag = f" · CHECK: {'; '.join(r['problems'])}" if r["problems"] else ""
            typer.echo(f"{intros.title(book)}: written, {len(r['text'].split())} words, from {names}{flag}")
    typer.echo(f"Writing {len(todo)} introductions…")
    failed = asyncio.run(intros.write_many(app_db, db, todo, done=done))
    if failed:
        raise typer.Exit(1)


@intros_app.command("export")
def intros_export(ctx: typer.Context, file: Path = typer.Argument(..., help="The JSON file to write")):
    """Write every introduction to a file, to copy to another Theo (deploy/push-intros.sh)."""
    data = intros.export(AppDb(_settings(ctx).data))
    file.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
    typer.echo(f"{file}: {len(data['intros'])} introductions.")


@intros_app.command("import")
def intros_import(ctx: typer.Context, file: Path = typer.Argument(..., help="A file from theo intros export"),
                  overwrite: bool = typer.Option(False, "--replace", help="Replace books already written here")):
    """Add the introductions in a file from `theo intros export`. Books already written here are
    left alone unless --replace."""
    try:
        done = intros.import_(AppDb(_settings(ctx).data), json.loads(file.read_text(encoding="utf-8")), overwrite)
    except ValueError as e:
        typer.echo(str(e), err=True)
        raise typer.Exit(1)
    for k, books in done.items():
        if books:
            typer.echo(f"{k.capitalize()}: {len(books)} ({', '.join(intros.title(b) for b in books)})")
    if done["skipped"]:
        typer.echo("(--replace to replace those already written here)")


@intros_app.command("list")
def intros_list(ctx: typer.Context):
    """The introductions written so far, with any the check flagged or the owner hid."""
    kept = intros.all_saved(AppDb(_settings(ctx).data))
    for r in kept:
        typer.echo(f"- {r['title']} · {r['created'][:10]} · {len(r['text'].split())} words"
                   + (" · hidden" if r["hidden"] else "") + (f" · CHECK: {'; '.join(r['problems'])}" if r["problems"] else ""))
    typer.echo(f"{len(kept)} of 66 written.")
