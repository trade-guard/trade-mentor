from __future__ import annotations

from ...agents.parsing import extract_side, extract_symbol
from ...agents.context import load_risk_context
from ...memory.traces import trace
from ...memory.working import message_context, specialist_patch
from ...state import TradeMentorState
from ...tools import call_tool, tool_trace_label
from ...tools.protocols import MentorBackend


async def evaluate_action_node(
    state: TradeMentorState,
    backend: MentorBackend,
) -> TradeMentorState:
    context = message_context(state)
    context.update(specialist_patch(state))
    symbol = extract_symbol(state["message"], context)
    if symbol is None:
        return {"errors": ["missing symbol for evaluate_action"]}

    request = {
        "user_id": state["user_id"],
        "symbol": symbol,
        "intended_side": extract_side(state["message"], context),
        "requested_action": state["message"],
        "entry_price": context.get("entry_price"),
        "stop_loss": context.get("stop_loss"),
        "take_profit": context.get("take_profit"),
        "setup_tag": context.get("setup_tag"),
        "notes": context.get("notes", state["message"]),
        "override_count": context.get("override_count", 0),
    }
    context_bundle, context_traces, loaded_keys = await load_risk_context(
        state=state,
        backend=backend,
        evaluation_request=request,
    )
    try:
        response = await call_tool(backend, "evaluate_action", request=request)
        intervention = response.get("evaluation", {}).get("intervention")
        reply = (
            intervention.get("message")
            if isinstance(intervention, dict)
            else "当前动作未命中高风险模式，可以继续观察或按计划执行。"
        )
        return {
            "context_bundle": context_bundle,
            "payload": response,
            "reply": state.get("specialist_plan", {}).get("user_reply_hint", reply),
            "reasoning": [f"risk_context={','.join(loaded_keys)}"] if loaded_keys else [],
            "tool_traces": context_traces + [
                trace(
                    node="evaluate_action",
                    role="risk_officer",
                    tool=tool_trace_label("evaluate_action"),
                    request=request,
                    response=response,
                )
            ],
        }
    except Exception as error:  # pragma: no cover
        return {
            "context_bundle": context_bundle,
            "errors": [str(error)],
            "reasoning": [f"risk_context={','.join(loaded_keys)}"] if loaded_keys else [],
            "tool_traces": context_traces + [
                trace(
                    node="evaluate_action",
                    role="risk_officer",
                    tool=tool_trace_label("evaluate_action"),
                    request=request,
                    error=str(error),
                )
            ],
        }
