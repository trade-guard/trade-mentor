from __future__ import annotations

from typing import Any

from ..state import TradeMentorState


def message_context(state: TradeMentorState) -> dict[str, Any]:
    context = state.get("context") or {}
    return dict(context)


def specialist_patch(state: TradeMentorState) -> dict[str, Any]:
    plan = state.get("specialist_plan") or {}
    patch = plan.get("request_patch") or {}
    if isinstance(patch, dict):
        return dict(patch)
    return {}
