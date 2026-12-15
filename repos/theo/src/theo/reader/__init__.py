"""Who the reader is, and how they want to be answered.

profile: the reader described to the agent (audience, tradition, lens, Bible), in the words of
study/reader.yaml. Its functions are this package's interface: reader.section(...).
prefs: the choices a reader makes for a chat (theo.reader.prefs.Prefs), and the prompt they add."""

from theo.reader.profile import (DEFAULT_AUDIENCE, DEFAULT_BIBLE, DEFAULT_LENS, audiences, bibles, describe,
                                 lenses, section, summary_note, traditions, wording)

__all__ = ["DEFAULT_AUDIENCE", "DEFAULT_BIBLE", "DEFAULT_LENS", "audiences", "bibles", "describe", "lenses",
           "section", "summary_note", "traditions", "wording"]
