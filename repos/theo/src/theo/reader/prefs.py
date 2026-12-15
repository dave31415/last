"""Answer preferences: what a reader can ask of every answer, turned into text appended to the
study prompt for that chat.

The text only adjusts the study rules in study/CLAUDE.md (extra attention to some shelves). There
is no free-text instruction: everything a setting adds is fixed wording, and readers ask for
anything else in their question. Length isn't here: the agent always writes the regular answer, a terse one
is summarized from it (theo.chat.summarize), and a thorough one is asked for per answer ("Go deeper"). It never relaxes them: the weight of sources, "which shelf
leads", and citing every claim still apply. How Sources are displayed is a front-end setting
and never reaches the agent.
"""

from __future__ import annotations

from pydantic import BaseModel, Field, field_validator

from st import catalog
from theo.reader import profile as reader


def shelf_prompts() -> dict[str, str]:
    """Shelf ID → how the agent is told the reader favours it (catalog.yaml `shelves:`)."""
    return {s.id: s.prompt for s in catalog.shelves()}


class Prefs(BaseModel):
    shelves: list[str] = Field(default_factory=list)
    # Settings › About you and Answers: choices among the fixed wording in study/reader.yaml
    audience: str = reader.DEFAULT_AUDIENCE
    tradition: str = ""
    lens: str = reader.DEFAULT_LENS
    bible: str = reader.DEFAULT_BIBLE            # the version answers quote verses from

    @field_validator("shelves")
    @classmethod
    def known_shelves(cls, v: list[str]) -> list[str]:
        out = [s for s in dict.fromkeys(v) if s in shelf_prompts()]
        return out

    # an unknown choice (an older or newer page) means the default, never an error
    @field_validator("audience")
    @classmethod
    def known_audience(cls, v: str) -> str:
        return v if v in reader.audiences() else reader.DEFAULT_AUDIENCE

    @field_validator("tradition")
    @classmethod
    def known_tradition(cls, v: str) -> str:
        return v if v in reader.traditions() else ""

    @field_validator("lens")
    @classmethod
    def known_lens(cls, v: str) -> str:
        return v if v in reader.lenses() else reader.DEFAULT_LENS

    @field_validator("bible")
    @classmethod
    def known_bible(cls, v: str) -> str:
        return v if v in reader.bibles() else reader.DEFAULT_BIBLE


def describe(p: Prefs | None) -> list[list[str]]:
    """The chat's settings in the Settings page's words, for Settings used under each answer."""
    p = p or Prefs()
    rows = reader.describe(p.audience, p.tradition, p.lens, p.bible)
    if p.shelves:
        rows.append(["More attention to", "; ".join(shelf_prompts()[s] for s in p.shelves)])
    return rows


def prompt_addition(p: Prefs | None) -> str:
    """The text appended to the system prompt for a chat, or "" when nothing is set: the reader
    section (theo.reader), then favoured shelves."""
    if p is None:
        return ""
    who = reader.section(p.audience, p.tradition, p.lens, p.bible)
    parts = []
    if p.shelves:
        names = "; ".join(shelf_prompts()[s] for s in p.shelves)
        parts.append(f"**Shelves the reader wants more of:** {names}. When they bear on the "
                     "question, search them as well and draw on them where they help. This adds "
                     "to the \"Which shelf leads\" table and the weight of sources; it doesn't "
                     "replace them.")
    prefs = "# The reader's preferences\n\n" + "\n\n".join(parts) if parts else ""
    return "\n\n".join(x for x in (who, prefs) if x)
