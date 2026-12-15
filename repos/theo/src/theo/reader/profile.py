"""The reader section: who the reader is and what answers lean towards, added after study/CLAUDE.md
for each chat (and a line for the terse summary).

All wording is fixed, in study/reader.yaml; the reader's settings only choose among it (Settings ›
About you and Answers in the web app). A reader on the defaults gets no section at all, so their
prompt is exactly the study prompt. The settings are leanings and tone shifts, not different
answers: study/CLAUDE.md (Perspective) says how the agent uses them.
"""

from __future__ import annotations

from functools import lru_cache

import yaml

from theo.paths import STUDY_DIR

DEFAULT_AUDIENCE, DEFAULT_LENS, DEFAULT_BIBLE = "christian", "reformed", "kjv"


@lru_cache(maxsize=1)
def wording() -> dict:
    return yaml.safe_load((STUDY_DIR / "reader.yaml").read_text())


def audiences() -> set[str]:
    return set(wording()["audiences"])


def traditions() -> set[str]:
    return set(wording()["traditions"])


def lenses() -> set[str]:
    return set(wording()["lenses"])


def bibles() -> set[str]:
    return set(wording()["bibles"])


def _lens(lens: str, tradition: dict | None) -> tuple[str, str]:
    """→ (which lens answers really lean towards: reformed, balanced or own, and its text).
    'My own tradition' with no tradition that has standards falls back to the default."""
    w = wording()["lenses"]
    if lens == "own" and tradition and tradition.get("standards"):
        return "own", w["own"]["text"].format(**tradition).strip()
    if lens == "balanced":
        return "balanced", w["balanced"]["text"].strip()
    return "reformed", ""


def section(audience: str = DEFAULT_AUDIENCE, tradition: str = "", lens: str = DEFAULT_LENS,
            bible: str = DEFAULT_BIBLE) -> str:
    """The '# The reader' text for these settings, or "" when they add nothing."""
    w = wording()
    parts = [w["audiences"].get(audience, w["audiences"][DEFAULT_AUDIENCE]).get("text", "").strip()]
    t = w["traditions"].get(tradition)
    real = bool(t and (t.get("standards") or t.get("lens")))     # a tradition, not 'none' or 'not sure'
    leaning, text = _lens(lens, t)
    parts.append(text)
    if leaning != "balanced":                 # the balanced lens already attributes every view
        inside = leaning == "own" or tradition == "presbyterian"
        if tradition == "non-christian" or audience == "exploring" or (real and not inside):
            parts.append(w["voice"]["outside"].strip())
        if real and not inside:
            parts.append(w["voice"]["background"].format(**t).strip())
    parts.append((w["bibles"].get(bible) or {}).get("text", "").strip())
    parts = [p for p in parts if p]
    return "# The reader\n\n" + "\n\n".join(parts) if parts else ""


def describe(audience: str = DEFAULT_AUDIENCE, tradition: str = "", lens: str = DEFAULT_LENS,
             bible: str = DEFAULT_BIBLE) -> list[list[str]]:
    """The settings as the reader chose them, in the Settings page's own words, for Settings used
    under each answer: [[name, value], ...]. 'My own tradition' says when answers fell back to
    Reformed theology (a background whose standards answers can't centre on)."""
    w = wording()
    a = w["audiences"].get(audience) or w["audiences"][DEFAULT_AUDIENCE]
    t = w["traditions"].get(tradition)
    leaning, _ = _lens(lens, t)
    lens_label = (w["lenses"].get(lens) or w["lenses"][DEFAULT_LENS])["label"]
    if lens == "own":
        own = t["label"] if t else "none chosen"
        lens_label = f"{lens_label} ({own})" + ("" if leaning == "own" or (t and t.get("lens")) else
                                                f", so {w['lenses'][DEFAULT_LENS]['label']}")
    return [["About you", a["label"]],
            ["Church background", t["label"] if t else "Not set"],
            ["Answers centre on", lens_label],
            ["Bible", (w["bibles"].get(bible) or w["bibles"][DEFAULT_BIBLE])["label"]]]


def summary_note(audience: str) -> str:
    """One line for the terse summarizer, so a summary keeps the reader's level ("" for most)."""
    return (wording()["audiences"].get(audience) or {}).get("summary", "")
