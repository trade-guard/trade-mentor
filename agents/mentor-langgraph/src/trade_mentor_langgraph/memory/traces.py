from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from ..state import AgentRole, ToolTrace


def trace(
    *,
    node: str,
    role: AgentRole,
    tool: str,
    request: Mapping[str, Any],
    response: Mapping[str, Any] | None = None,
    note: str | None = None,
    error: str | None = None,
) -> ToolTrace:
    payload: ToolTrace = {
        "node": node,
        "role": role,
        "tool": tool,
        "request": dict(request),
    }
    if response is not None:
        payload["response"] = dict(response)
    if note is not None:
        payload["note"] = note
    if error is not None:
        payload["error"] = error
    return payload
