"""The folders of the repository that Theo uses. They are part of the checkout (and of the
image), not settings: what can be moved is in theo.settings."""

from __future__ import annotations

from st.paths import ROOT

STUDY_DIR = ROOT / "study"                # study mode: the agent's working folder and its prompt
WEB_DIST = ROOT / "web" / "dist"          # the built web client
IMPROVEMENTS = ROOT / "improvements"      # notes for the developers: the agent's log, feedback
SOURCE = ROOT / "src"                     # watched by `theo serve --reload`
REPO_DATA = ROOT / "data"                 # the data folder when none is set
