from __future__ import annotations

from ...agents.parsing import extract_symbol
from ...memory.traces import trace
from ...memory.working import message_context, specialist_patch
from ...state import TradeMentorState
from ...tools import call_tool, tool_trace_label
from ...tools.protocols import MentorBackend


async def record_buy_node(
    state: TradeMentorState,
    backend: MentorBackend,
) -> TradeMentorState:
    context = message_context(state)
    context.update(specialist_patch(state))
    symbol = extract_symbol(state["message"], context)
    if symbol is None:
        error = "missing symbol for record_buy"
        return {
            "errors": [error],
            "tool_traces": [
                trace(
                    node="record_buy",
                    role="execution_clerk",
                    tool="local.validation",
                    request=context,
                    error=error,
                )
            ],
        }

    try:
        if context.get("quantity") is not None and context.get("entry_price") is not None:
            request = {
                "user_id": state["user_id"],
                "symbol": symbol,
                "instrument_type": context.get("instrument_type", "STOCK"),
                "quantity": context["quantity"],
                "entry_price": context["entry_price"],
                "stop_loss": context.get("stop_loss"),
                "take_profit": context.get("take_profit"),
                "account_label": context.get("account_label"),
                "setup_tag": context.get("setup_tag"),
                "side": context.get("side", "LONG"),
            }
            response = await call_tool(backend, "record_buy", request=request)
            return {
                "payload": response,
                "reply": state.get("specialist_plan", {}).get(
                    "user_reply_hint",
                    f"LangGraph 已通过 trade flow 记录 {symbol} 持仓。",
                ),
                "tool_traces": [
                    trace(
                        node="record_buy",
                        role="execution_clerk",
                        tool=tool_trace_label("record_buy"),
                        request=request,
                        response=response,
                    )
                ],
            }

        request = {
            "user_id": state["user_id"],
            "symbol": symbol,
            "instrument_type": context.get("instrument_type", "STOCK"),
            "side": context.get("side", "LONG"),
            "quantity": context.get("quantity"),
            "entry_price": context.get("entry_price"),
            "stop_loss": context.get("stop_loss"),
            "take_profit": context.get("take_profit"),
            "account_label": context.get("account_label"),
            "setup_tag": context.get("setup_tag"),
        }
        response = await call_tool(backend, "create_holding_draft", request=request)
        return {
            "payload": response,
            "reply": state.get("specialist_plan", {}).get(
                "user_reply_hint",
                f"LangGraph 已先把 {symbol} 记成持仓草稿。",
            ),
            "tool_traces": [
                trace(
                    node="record_buy",
                    role="execution_clerk",
                    tool=tool_trace_label("create_holding_draft"),
                    request=request,
                    response=response,
                )
            ],
        }
    except Exception as error:  # pragma: no cover - integration only
        return {
            "errors": [str(error)],
            "tool_traces": [
                trace(
                    node="record_buy",
                    role="execution_clerk",
                    tool="record_buy",
                    request=context,
                    error=str(error),
                )
            ],
        }
