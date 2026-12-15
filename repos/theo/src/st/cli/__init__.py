"""st — command-line tools over the systematic theology library.

Output is plain Markdown so that both people and Claude can read it.

`app` is the command; run it with the process's settings: app(obj=st.settings.load()), as
st.client does. Each group of commands has its own module, and importing it adds its commands
to `app`, in this order (the order `st --help` lists them):

  build       fetch, ingest, index, catalog
  library     topic, works, search, toc, read, find, near, sources, cite, term
  scripture   verse, commentary, intros, bible-search, bibles
  gazetteer   places, place, people, person, events, event
  service     log-improvement, server, save-conversation
"""

from st.cli.app import app

# Each of these adds its commands to app as it is imported; the order is the order of --help.
from st.cli import build  # noqa: F401, E402, I001
from st.cli import library  # noqa: F401, E402
from st.cli import scripture  # noqa: F401, E402
from st.cli import gazetteer  # noqa: F401, E402
from st.cli import service  # noqa: F401, E402
from st.cli.library import rerank_search

__all__ = ["app", "rerank_search"]
