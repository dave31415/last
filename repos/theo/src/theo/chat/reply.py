"""One answer as it arrives: what the agent's messages have said so far, and the events they
become for the browser (theo.chat.session lists the events)."""

from __future__ import annotations

import sqlite3
import time
from dataclasses import dataclass, field

from claude_agent_sdk import AssistantMessage, StreamEvent, TextBlock, ToolResultBlock, ToolUseBlock, UserMessage

from theo.chat import usage
from theo.chat.links import activity
from theo.chat.sources import citer, tool_detail


def _tool_result_text(block: ToolResultBlock) -> str:
    c = block.content
    if isinstance(c, str):
        return c
    return "\n".join(x.get("text", "") for x in (c or []) if isinstance(x, dict))


def covered(spans: list[tuple[float, float]]) -> float:
    """Seconds during which at least one span was running: tool calls made together overlap, and
    adding up their times counted the overlap twice (so Model + Tools came to more than Total)."""
    total, end = 0.0, float("-inf")
    for a, b in sorted(spans):
        if b > end:
            total += b - max(a, end)
            end = b
    return total


def outcome_of(error: str | None, interrupted: bool, answer: str) -> str:
    """How an answer ended: error, stopped (the reader pressed Stop), empty or ok."""
    if error:
        return "error"
    if interrupted:
        return "stopped"
    return "ok" if answer.strip() else "empty"


@dataclass
class Reply:
    """What the messages of one answer have said so far. Each method takes one kind of message and
    returns the events to send on."""
    db: sqlite3.Connection | None                                # the index, for the lookups' labels
    commands: list[str] = field(default_factory=list)            # every Bash command run
    answer: list[str] = field(default_factory=list)              # the answer's text blocks
    outputs: list[tuple[str, str]] = field(default_factory=list)   # (command, output), for the usage log
    tool_calls: int = 0
    tool_spans: list[tuple[float, float]] = field(default_factory=list)   # (start, end) of each tool call
    hide: usage.StreamFilter = field(default_factory=usage.StreamFilter)  # keeps the usage block out of the stream
    _calls: dict[str, str] = field(default_factory=dict)         # tool_use id -> Bash command
    _tool_start: dict[str, float] = field(default_factory=dict)  # tool_use id -> when the tool was asked for

    def read(self, msg) -> list[dict]:
        """The events for a stream event, an assistant message or tool results (none for others)."""
        if isinstance(msg, StreamEvent):
            return self._streamed(msg)
        if isinstance(msg, AssistantMessage):
            return [ev for b in msg.content for ev in self._said(b, msg.parent_tool_use_id is None)]
        if isinstance(msg, UserMessage) and isinstance(msg.content, list):
            return [self._result(b) for b in msg.content if isinstance(b, ToolResultBlock)]
        return []

    def _streamed(self, msg: StreamEvent) -> list[dict]:
        """A piece of the reply's text, as it is written."""
        ev = msg.event
        if (msg.parent_tool_use_id is None and ev.get("type") == "content_block_delta"
                and ev.get("delta", {}).get("type") == "text_delta"):
            shown = self.hide.feed(ev["delta"]["text"])
            if shown:
                return [{"type": "text", "text": shown}]
        return []

    def _said(self, block, top: bool) -> list[dict]:
        """One block of an assistant message. top: it is the agent's own, not a subagent's."""
        if isinstance(block, ToolUseBlock):
            return self._tool_use(block, top)
        if isinstance(block, TextBlock) and top and block.text.strip():
            self.answer.append(block.text.strip())
        return []

    def _tool_use(self, block: ToolUseBlock, top: bool) -> list[dict]:
        events = []
        self._tool_start[block.id] = time.monotonic()
        self.tool_calls += 1
        if block.name == "Bash":
            self.commands.append(block.input.get("command", ""))
            self._calls[block.id] = block.input.get("command", "")
        if top:
            self.answer = []                       # text before a lookup is a progress note
            self.hide.reset()
            events.append({"type": "reset"})
        events.append({"type": "activity", "tool": block.name,
                       "label": activity(block.name, block.input, citer(self.db)),
                       "detail": tool_detail(block.input)})
        return events

    def _result(self, block: ToolResultBlock) -> dict:
        if block.tool_use_id in self._tool_start:
            self.tool_spans.append((self._tool_start.pop(block.tool_use_id), time.monotonic()))
        output = _tool_result_text(block)
        if block.tool_use_id in self._calls:
            self.outputs.append((self._calls[block.tool_use_id], output))
        return {"type": "result", "detail": output[:600]}
