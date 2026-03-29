from __future__ import annotations

from ...agents.context import load_daily_brief_context
from ...memory.traces import trace
from ...memory.working import message_context
from ...state import TradeMentorState
from ...tools import call_tool, tool_trace_label
from ...tools.protocols import MentorBackend


async def daily_brief_node(
    state: TradeMentorState,
    backend: MentorBackend,
) -> TradeMentorState:
    context_bundle, context_traces, loaded_keys = await load_daily_brief_context(
        state=state,
        backend=backend,
    )
    try:
        response = await call_tool(backend, "daily_brief", user_id=state["user_id"])
        return {
            "context_bundle": context_bundle,
            "payload": response,
            "reply": state.get("specialist_plan", {}).get(
                "user_reply_hint",
                "LangGraph 已整理今天该看什么。",
            ),
            "reasoning": [f"brief_context={','.join(loaded_keys)}"] if loaded_keys else [],
            "tool_traces": context_traces + [
                trace(
                    node="daily_brief",
                    role="main_coach",
                    tool=tool_trace_label("daily_brief", user_id=state["user_id"]),
                    request={"user_id": state["user_id"]},
                    response=response,
                )
            ],
        }
    except Exception as error:  # pragma: no cover
        return {
            "context_bundle": context_bundle,
            "errors": [str(error)],
            "reasoning": [f"brief_context={','.join(loaded_keys)}"] if loaded_keys else [],
            "tool_traces": context_traces + [
                trace(
                    node="daily_brief",
                    role="main_coach",
                    tool=tool_trace_label("daily_brief", user_id=state["user_id"]),
                    request={"user_id": state["user_id"]},
                    error=str(error),
                )
            ],
        }


async def fallback_node(
    state: TradeMentorState,
    backend: MentorBackend,
) -> TradeMentorState:
    request = {
        "user_id": state["user_id"],
        "session_id": state.get("session_id"),
        "message": state["message"],
        "mode": state.get("mode", "plan_then_act"),
        "context": message_context(state),
    }
    try:
        response = await call_tool(backend, "fallback", request=request)
        result = response.get("result", {})
        reply = result.get("reply", "已走 fallback agent 路径。")
        return {
            "payload": response,
            "reply": reply,
            "tool_traces": [
                trace(
                    node="fallback",
                    role="main_coach",
                    tool=tool_trace_label("fallback"),
                    request=request,
                    response=response,
                    note="fallback to Rust agent runtime for unknown intent",
                )
            ],
        }
    except Exception as error:  # pragma: no cover
        return {
            "errors": [str(error)],
            "tool_traces": [
                trace(
                    node="fallback",
                    role="main_coach",
                    tool=tool_trace_label("fallback"),
                    request=request,
                    error=str(error),
                )
            ],
        }
