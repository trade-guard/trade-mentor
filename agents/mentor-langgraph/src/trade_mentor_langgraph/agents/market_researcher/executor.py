from __future__ import annotations

from ...agents.context import load_scan_context
from ...memory.traces import trace
from ...memory.working import message_context, specialist_patch
from ...state import ToolTrace, TradeMentorState
from ...tools import call_tool, tool_trace_label
from ...tools.protocols import MentorBackend


async def scan_playbook_node(
    state: TradeMentorState,
    backend: MentorBackend,
) -> TradeMentorState:
    context = message_context(state)
    context.update(specialist_patch(state))
    traces: list[ToolTrace] = []
    loaded_keys: list[str] = []
    context_bundle: dict[str, object] = {}
    skill_id = context.get("skill_id")

    try:
        if not skill_id:
            listing = await call_tool(backend, "list_skills", user_id=state["user_id"])
            traces.append(
                trace(
                    node="scan_playbook",
                    role="market_researcher",
                    tool=tool_trace_label("list_skills", user_id=state["user_id"]),
                    request={"user_id": state["user_id"]},
                    response=listing,
                    note="resolved latest published skill because skill_id was omitted",
                )
            )
            skills = listing.get("skills", [])
            if not skills:
                return {
                    "errors": ["no skill definitions found for scan"],
                    "tool_traces": traces,
                }
            skill_id = skills[0]["skill_id"]

        scan_context_bundle, scan_context_traces, loaded_keys = await load_scan_context(
            state=state,
            backend=backend,
            skill_id=str(skill_id),
        )
        context_bundle.update(scan_context_bundle)
        traces.extend(scan_context_traces)

        request = {"user_id": state["user_id"]}
        if context.get("symbols") is not None:
            request["symbols"] = context["symbols"]

        response = await call_tool(
            backend,
            "scan_playbook",
            skill_id=str(skill_id),
            request=request,
        )
        match_count = len(response.get("matches", []))
        traces.append(
            trace(
                node="scan_playbook",
                role="market_researcher",
                tool=tool_trace_label("scan_playbook", skill_id=str(skill_id)),
                request=request,
                response=response,
            )
        )
        return {
            "context_bundle": context_bundle,
            "payload": response,
            "reply": state.get("specialist_plan", {}).get(
                "user_reply_hint",
                f"LangGraph 已扫描完成，命中 {match_count} 个候选标的。",
            ),
            "reasoning": [f"scan_context={','.join(loaded_keys)}"] if loaded_keys else [],
            "tool_traces": traces,
        }
    except Exception as error:  # pragma: no cover
        traces.append(
            trace(
                node="scan_playbook",
                role="market_researcher",
                tool="scan_playbook",
                request=context,
                error=str(error),
            )
        )
        payload: TradeMentorState = {"errors": [str(error)], "tool_traces": traces}
        if context_bundle:
            payload["context_bundle"] = context_bundle
        if loaded_keys:
            payload["reasoning"] = [f"scan_context={','.join(loaded_keys)}"]
        return payload
