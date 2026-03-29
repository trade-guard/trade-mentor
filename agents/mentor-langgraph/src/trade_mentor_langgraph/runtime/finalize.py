from __future__ import annotations

from ..state import TradeMentorState


async def finalize_node(state: TradeMentorState) -> TradeMentorState:
    reply_parts = [part for part in state.get("reply_parts", []) if part]
    if not reply_parts and state.get("reply"):
        reply_parts = [state["reply"]]

    if reply_parts:
        if len(reply_parts) == 1:
            return {"reply": reply_parts[0]}
        lines = [f"{index + 1}. {part}" for index, part in enumerate(reply_parts)]
        return {"reply": "已完成多步请求：\n" + "\n".join(lines)}
    errors = state.get("errors", [])
    if errors:
        return {
            "reply": f"LangGraph 执行失败：{errors[-1]}",
        }
    return {
        "reply": "LangGraph 已完成请求，但没有生成额外说明。",
    }
