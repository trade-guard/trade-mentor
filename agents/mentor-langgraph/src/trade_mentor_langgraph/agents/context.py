from __future__ import annotations

import asyncio
from typing import Any

from ..memory.traces import trace
from ..state import AgentRole, ToolTrace, TradeMentorState, ToolName
from ..tools import call_tool, tool_trace_label
from ..tools.protocols import MentorBackend


async def _optional_tool_fetch(
    *,
    backend: MentorBackend,
    role: AgentRole,
    node: str,
    tool_name: ToolName,
    bundle_key: str,
    payload_key: str | None = None,
    request: dict[str, Any] | None = None,
    user_id: str | None = None,
    skill_id: str | None = None,
    symbol: str | None = None,
) -> tuple[dict[str, Any], list[ToolTrace], str | None]:
    path_params = {}
    if user_id is not None:
        path_params["user_id"] = user_id
    if skill_id is not None:
        path_params["skill_id"] = skill_id
    if symbol is not None:
        path_params["symbol"] = symbol

    request_payload = dict(request or {})
    try:
        response = await call_tool(
            backend,
            tool_name,
            request=request_payload,
            user_id=user_id,
            skill_id=skill_id,
            symbol=symbol,
        )
        value = response.get(payload_key, response) if payload_key else response
        return (
            {bundle_key: value},
            [
                trace(
                    node=node,
                    role=role,
                    tool=tool_trace_label(tool_name, **path_params),
                    request=request_payload,
                    response=response,
                    note="non-blocking context hydration",
                )
            ],
            bundle_key,
        )
    except Exception as error:  # pragma: no cover
        return (
            {},
            [
                trace(
                    node=node,
                    role=role,
                    tool=tool_trace_label(tool_name, **path_params),
                    request=request_payload,
                    error=str(error),
                    note="context hydration failed but execution continues",
                )
            ],
            None,
        )


def _merge_context_results(
    results: list[tuple[dict[str, Any], list[ToolTrace], str | None]],
) -> tuple[dict[str, Any], list[ToolTrace], list[str]]:
    bundle: dict[str, Any] = {}
    traces: list[ToolTrace] = []
    loaded_keys: list[str] = []
    for payload, trace_items, loaded_key in results:
        bundle.update(payload)
        traces.extend(trace_items)
        if loaded_key is not None:
            loaded_keys.append(loaded_key)
    return bundle, traces, loaded_keys


async def load_risk_context(
    *,
    state: TradeMentorState,
    backend: MentorBackend,
    evaluation_request: dict[str, Any],
) -> tuple[dict[str, Any], list[ToolTrace], list[str]]:
    user_id = state["user_id"]
    symbol = evaluation_request["symbol"]
    tasks = [
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="get_discipline_profile",
            bundle_key="coach_profile",
            payload_key="profile",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="find_similarity_cases",
            bundle_key="similarity_cases",
            payload_key="cases",
            request=evaluation_request,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="get_user_dna",
            bundle_key="user_dna",
            payload_key="user_dna",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="get_memory_context",
            bundle_key="memory_context",
            payload_key="context_summary",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="get_quote",
            bundle_key="market_quote",
            payload_key="quote",
            symbol=symbol,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="get_trade_context",
            bundle_key="trade_context",
            payload_key="trade_context",
            user_id=user_id,
            symbol=symbol,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="list_trade_plans",
            bundle_key="trade_plans",
            payload_key="plans",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="list_plan_deviations",
            bundle_key="trade_deviations",
            payload_key="deviations",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="list_shadow_outcomes",
            bundle_key="shadow_outcomes",
            payload_key="shadow_outcomes",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="get_watch_overview",
            bundle_key="watch_overview",
            payload_key="overview",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="risk_officer",
            node="risk_context",
            tool_name="list_watch_targets",
            bundle_key="watch_targets",
            payload_key="watch_targets",
            user_id=user_id,
        ),
    ]
    return _merge_context_results(list(await asyncio.gather(*tasks)))


async def load_scan_context(
    *,
    state: TradeMentorState,
    backend: MentorBackend,
    skill_id: str | None,
) -> tuple[dict[str, Any], list[ToolTrace], list[str]]:
    user_id = state["user_id"]
    tasks = [
        _optional_tool_fetch(
            backend=backend,
            role="market_researcher",
            node="scan_context",
            tool_name="get_user_dna",
            bundle_key="user_dna",
            payload_key="user_dna",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="market_researcher",
            node="scan_context",
            tool_name="get_memory_context",
            bundle_key="memory_context",
            payload_key="context_summary",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="market_researcher",
            node="scan_context",
            tool_name="list_watch_targets",
            bundle_key="watch_targets",
            payload_key="watch_targets",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="market_researcher",
            node="scan_context",
            tool_name="get_watch_overview",
            bundle_key="watch_overview",
            payload_key="overview",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="market_researcher",
            node="scan_context",
            tool_name="list_trade_plans",
            bundle_key="trade_plans",
            payload_key="plans",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="market_researcher",
            node="scan_context",
            tool_name="list_plan_deviations",
            bundle_key="trade_deviations",
            payload_key="deviations",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="market_researcher",
            node="scan_context",
            tool_name="list_shadow_outcomes",
            bundle_key="shadow_outcomes",
            payload_key="shadow_outcomes",
            user_id=user_id,
        ),
    ]
    if skill_id:
        tasks.append(
            _optional_tool_fetch(
                backend=backend,
                role="market_researcher",
                node="scan_context",
                tool_name="evaluate_skill_definition",
                bundle_key="skill_evaluation",
                payload_key="evaluation",
                skill_id=skill_id,
            )
        )
        tasks.append(
            _optional_tool_fetch(
                backend=backend,
                role="market_researcher",
                node="scan_context",
                tool_name="get_skill_run_history",
                bundle_key="skill_history",
                payload_key="history",
                skill_id=skill_id,
            )
        )
    return _merge_context_results(list(await asyncio.gather(*tasks)))


async def load_daily_brief_context(
    *,
    state: TradeMentorState,
    backend: MentorBackend,
) -> tuple[dict[str, Any], list[ToolTrace], list[str]]:
    user_id = state["user_id"]
    tasks = [
        _optional_tool_fetch(
            backend=backend,
            role="main_coach",
            node="brief_context",
            tool_name="get_discipline_profile",
            bundle_key="coach_profile",
            payload_key="profile",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="main_coach",
            node="brief_context",
            tool_name="get_user_dna",
            bundle_key="user_dna",
            payload_key="user_dna",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="main_coach",
            node="brief_context",
            tool_name="get_memory_context",
            bundle_key="memory_context",
            payload_key="context_summary",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="main_coach",
            node="brief_context",
            tool_name="list_watch_targets",
            bundle_key="watch_targets",
            payload_key="watch_targets",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="main_coach",
            node="brief_context",
            tool_name="get_watch_overview",
            bundle_key="watch_overview",
            payload_key="overview",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="main_coach",
            node="brief_context",
            tool_name="list_trade_plans",
            bundle_key="trade_plans",
            payload_key="plans",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="main_coach",
            node="brief_context",
            tool_name="list_plan_deviations",
            bundle_key="trade_deviations",
            payload_key="deviations",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="main_coach",
            node="brief_context",
            tool_name="list_shadow_outcomes",
            bundle_key="shadow_outcomes",
            payload_key="shadow_outcomes",
            user_id=user_id,
        ),
    ]
    return _merge_context_results(list(await asyncio.gather(*tasks)))


async def load_watch_context(
    *,
    state: TradeMentorState,
    backend: MentorBackend,
    symbol: str,
    request: dict[str, Any],
) -> tuple[dict[str, Any], list[ToolTrace], list[str]]:
    user_id = state["user_id"]
    tasks = [
        _optional_tool_fetch(
            backend=backend,
            role="watch_scout",
            node="watch_context",
            tool_name="get_watch_overview",
            bundle_key="watch_overview",
            payload_key="overview",
            user_id=user_id,
        ),
        _optional_tool_fetch(
            backend=backend,
            role="watch_scout",
            node="watch_context",
            tool_name="auto_evaluate_watch_triggers",
            bundle_key="watch_auto_evaluation",
            request=request,
        ),
    ]
    return _merge_context_results(list(await asyncio.gather(*tasks)))
