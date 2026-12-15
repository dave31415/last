"""The `st` command itself, and what its commands share.

Whoever runs `app` gives it the process's settings: app(obj=st.settings.load()). The commands
read them from the Typer context (_settings, _db, _judge) and pass on what the library needs.
The commands are in the modules beside this one; st.cli (the package) imports them all."""

from __future__ import annotations

import typer
from typer.core import TyperGroup

from st import jev
from st.index.database import IndexDb
from st import rerank as R
from st.errors import StError
from st.index import query as Q
from st.render import size
from st.settings import Settings


class _Group(TyperGroup):
    """Library errors (st.errors) are printed as "Error: …" with exit status 1, not a traceback."""

    def invoke(self, ctx):
        try:
            return super().invoke(ctx)
        except StError as e:
            typer.echo(f"Error: {e}", err=True)
            raise typer.Exit(1) from e


app = typer.Typer(cls=_Group, add_completion=False, no_args_is_help=True,
                  help="Search, browse and read the systematic theology library.")


_size = size


def _settings(ctx: typer.Context) -> Settings:
    """The settings this run of `app` was given."""
    if not isinstance(ctx.obj, Settings):
        raise RuntimeError("the st commands need their settings: app(obj=st.settings.load())")
    return ctx.obj


def _db(ctx: typer.Context) -> Q.Connection:
    """The index, without the works this reader may not see."""
    s = _settings(ctx)
    return IndexDb(s.index_db).connect(s.hidden)


def _judge(ctx: typer.Context) -> R.Judge:
    """Jev, asked with this run's key, remembering its answers beside this index."""
    s = _settings(ctx)
    return R.Judge(jev.credentials(s), s.index_db)
