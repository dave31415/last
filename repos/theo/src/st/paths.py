"""Where the project is.

ROOT is the project folder: the code, catalog.yaml, and the files kept in git under data/
(corrections.yaml, loci.yaml, genealogy.yaml). The folders that can be moved, data/ and texts/, are
settings (st.settings: Settings.data, .texts, .books_dir, .index_db), passed to what needs them."""

from __future__ import annotations

from st import settings

ROOT = settings.ROOT
