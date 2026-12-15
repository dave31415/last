"""The conversations saved on disk (by the Stop hook: st.conversation, which also reads them back),
and whether one can be continued."""

from __future__ import annotations

from pathlib import Path

from claude_agent_sdk import get_session_info

from st import conversation
from st.conversation import saved_sessions
from theo.chat.options import STUDY_DIR


def conversations_dir() -> Path:
    return conversation.CONV_DIR


def resumable(session_id: str) -> bool:
    """A session can be continued if it was saved as a conversation and its transcript exists."""
    if session_id not in saved_sessions():
        return False
    try:
        return get_session_info(session_id, directory=str(STUDY_DIR)) is not None
    except Exception:
        return False
