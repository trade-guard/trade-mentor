from __future__ import annotations

from ...agents.context import load_watch_context
from ...agents.parsing import extract_symbol
from ...memory.traces import trace
from ...memory.working import message_context, specialist_patch
from ...state import ToolTrace, TradeMentorState
from ...tools import call_tool, tool_trace_label
from ...tools.protocols import MentorBackend


async def create_watch_ma20_node(
    state: TradeMentorState,
    backend: MentorBackend,
) -> TradeMentorState:
    context = message_context(state)
    context.update(specialist_patch(state))
    traces: list[ToolTrace] = []
    symbol = extract_symbol(state["message"], context)
    if symbol is None:
        return {
            "errors": ["missing symbol for MA20 watch"],
        }

    request = {
        "user_id": state["user_id"],
        "symbol": symbol,
        "instrument_type": context.get("instrument_type", "STOCK"),
        "thesis": context.get("thesis", state["message"]),
        "note": context.get("note"),
        "notify_cooldown_minutes": context.get("notify_cooldown_minutes", 60),
        "require_confirmation": context.get("require_confirmation", True),
    }
    try:
        response = await call_tool(backend, "create_watch_ma20", request=request)
        traces.append(
            trace(
                node="create_watch_ma20",
                role="watch_scout",
                tool=tool_trace_label("create_watch_ma20"),
                request=request,
                response=response,
            )
        )

        watch_context_request = {
            "user_id": state["user_id"],
            "symbol": symbol,
        }
        if context.get("ma_touch_tolerance_bps") is not None:
            watch_context_request["ma_touch_tolerance_bps"] = context["ma_touch_tolerance_bps"]
        if context.get("thesis_invalidated") is not None:
            watch_context_request["thesis_invalidated"] = context["thesis_invalidated"]
        if context.get("custom_rule_matches") is not None:
            watch_context_request["custom_rule_matches"] = context["custom_rule_matches"]

        context_bundle, context_traces, loaded_keys = await load_watch_context(
            state=state,
            backend=backend,
            symbol=symbol,
            request=watch_context_request,
        )
        traces.extend(context_traces)

        return {
            "context_bundle": context_bundle,
            "payload": response,
            "reply": state.get("specialist_plan", {}).get(
                "user_reply_hint",
                f"LangGraph 已为 {symbol} 建立 MA20 观察与提醒。",
            ),
            "reasoning": [f"watch_context={','.join(loaded_keys)}"] if loaded_keys else [],
            "tool_traces": traces,
        }
    except Exception as error:  # pragma: no cover
        traces.append(
            trace(
                node="create_watch_ma20",
                role="watch_scout",
                tool=tool_trace_label("create_watch_ma20"),
                request=request,
                error=str(error),
            )
        )
        return {
            "errors": [str(error)],
            "tool_traces": traces,
        }
