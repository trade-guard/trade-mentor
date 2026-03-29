from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from ..state import ToolName
from .protocols import MentorBackend


async def call_tool(
    backend: MentorBackend,
    tool_name: ToolName,
    *,
    request: Mapping[str, Any] | None = None,
    user_id: str | None = None,
    skill_id: str | None = None,
    symbol: str | None = None,
) -> dict[str, Any]:
    payload = request or {}

    if tool_name == "create_holding_draft":
        return await backend.create_holding_draft(payload)
    if tool_name == "record_buy":
        return await backend.record_buy(payload)
    if tool_name == "create_watch_ma20":
        return await backend.create_watch_ma20(payload)
    if tool_name == "get_watch_overview":
        if user_id is None:
            raise ValueError("user_id is required for get_watch_overview")
        return await backend.get_watch_overview(user_id)
    if tool_name == "auto_evaluate_watch_triggers":
        return await backend.auto_evaluate_watch_triggers(payload)
    if tool_name == "create_playbook":
        return await backend.create_playbook(payload)
    if tool_name == "list_trade_plans":
        if user_id is None:
            raise ValueError("user_id is required for list_trade_plans")
        return await backend.list_trade_plans(user_id)
    if tool_name == "list_plan_deviations":
        if user_id is None:
            raise ValueError("user_id is required for list_plan_deviations")
        return await backend.list_plan_deviations(user_id)
    if tool_name == "list_shadow_outcomes":
        if user_id is None:
            raise ValueError("user_id is required for list_shadow_outcomes")
        return await backend.list_shadow_outcomes(user_id)
    if tool_name == "get_discipline_profile":
        if user_id is None:
            raise ValueError("user_id is required for get_discipline_profile")
        return await backend.get_discipline_profile(user_id)
    if tool_name == "find_similarity_cases":
        return await backend.find_similarity_cases(payload)
    if tool_name == "get_user_dna":
        if user_id is None:
            raise ValueError("user_id is required for get_user_dna")
        return await backend.get_user_dna(user_id)
    if tool_name == "get_memory_context":
        if user_id is None:
            raise ValueError("user_id is required for get_memory_context")
        return await backend.get_memory_context(user_id)
    if tool_name == "get_quote":
        if symbol is None:
            raise ValueError("symbol is required for get_quote")
        return await backend.get_quote(symbol)
    if tool_name == "get_trade_context":
        if user_id is None:
            raise ValueError("user_id is required for get_trade_context")
        if symbol is None:
            raise ValueError("symbol is required for get_trade_context")
        return await backend.get_trade_context(user_id, symbol)
    if tool_name == "list_watch_targets":
        if user_id is None:
            raise ValueError("user_id is required for list_watch_targets")
        return await backend.list_watch_targets(user_id)
    if tool_name == "list_skills":
        if user_id is None:
            raise ValueError("user_id is required for list_skills")
        return await backend.list_skills(user_id)
    if tool_name == "get_skill_run_history":
        if skill_id is None:
            raise ValueError("skill_id is required for get_skill_run_history")
        return await backend.get_skill_run_history(skill_id)
    if tool_name == "evaluate_skill_definition":
        if skill_id is None:
            raise ValueError("skill_id is required for evaluate_skill_definition")
        return await backend.evaluate_skill_definition(skill_id)
    if tool_name == "run_skill_definition":
        if skill_id is None:
            raise ValueError("skill_id is required for run_skill_definition")
        return await backend.run_skill_definition(skill_id, payload)
    if tool_name == "scan_playbook":
        if skill_id is None:
            raise ValueError("skill_id is required for scan_playbook")
        return await backend.scan_skill(skill_id, payload)
    if tool_name == "evaluate_action":
        return await backend.evaluate_action(payload)
    if tool_name == "daily_brief":
        if user_id is None:
            raise ValueError("user_id is required for daily_brief")
        return await backend.daily_brief(user_id)
    if tool_name == "fallback":
        return await backend.agent_message(payload)

    raise ValueError(f"unsupported tool: {tool_name}")
