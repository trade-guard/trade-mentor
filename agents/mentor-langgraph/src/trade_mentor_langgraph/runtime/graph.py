from __future__ import annotations

from langgraph.graph import END, START, StateGraph

from ..agents import (
    all_agent_registrations,
    build_specialist_subgraph,
    get_agent_registration,
    invoke_specialist_subgraph,
)
from ..state import TradeMentorState
from ..supervisor import INTENT_ROLE_MAP, route_intent
from ..supervisor.nodes import create_supervisor_route_node, preflight_node
from ..supervisor.planner import MentorPlanner
from ..tools.protocols import MentorBackend
from .finalize import finalize_node


def build_trade_mentor_graph(
    backend: MentorBackend,
    planner: MentorPlanner,
):
    workflow = StateGraph(TradeMentorState)
    registrations = all_agent_registrations()

    def derive_handoff_context(state: TradeMentorState) -> dict[str, object]:
        context = dict(state.get("context") or {})
        payload = state.get("payload") or {}
        intent = state.get("intent")

        if intent == "create_playbook":
            skill = payload.get("skill_definition", {})
            if isinstance(skill, dict):
                if skill_id := skill.get("skill_id"):
                    context["skill_id"] = str(skill_id)
                if skill_name := skill.get("name"):
                    context["name"] = skill_name

        if intent == "record_buy":
            holding = payload.get("holding") or payload.get("holding_draft") or {}
            if isinstance(holding, dict) and holding.get("symbol"):
                context["symbol"] = holding["symbol"]

        if intent == "create_watch_ma20":
            watch_target = payload.get("watch_target", {})
            if isinstance(watch_target, dict) and watch_target.get("symbol"):
                context["symbol"] = watch_target["symbol"]

        return context

    async def checkpoint_result(state: TradeMentorState):
        patch: TradeMentorState = {
            "completed_intents": [state.get("intent", "unknown")],
            "completed_messages": [state.get("message", "")],
        }
        if state.get("reply"):
            patch["reply_parts"] = [state["reply"]]
        if state.get("payload"):
            patch["payload_parts"] = [state["payload"]]
        return patch

    def route_after_checkpoint(state: TradeMentorState) -> str:
        tasks = state.get("intent_tasks") or []
        index = state.get("current_task_index", 0)
        if index + 1 < len(tasks):
            return "advance_task"
        return "finalize"

    async def advance_task(state: TradeMentorState):
        tasks = state.get("intent_tasks") or []
        next_index = state.get("current_task_index", 0) + 1
        next_task = tasks[next_index]
        return {
            "current_task_index": next_index,
            "message": next_task["message"],
            "intent": next_task["intent"],
            "active_role": INTENT_ROLE_MAP[next_task["intent"]],
            "active_skill": "",
            "specialist_plan": {},
            "payload": {},
            "reply": "",
            "context_bundle": {},
            "context": derive_handoff_context(state),
            "reasoning": [f"advance_to={next_task['intent']}"],
        }

    def bind_executor(executor):
        async def run(state: TradeMentorState):
            return await executor(state, backend)

        return run

    specialist_subgraphs = {
        registration.policy.role: build_specialist_subgraph(
            role=registration.policy.role,
            planner=planner,
            executor=bind_executor(registration.executor),
        )
        for registration in registrations
    }

    async def run_specialist(role: str, state: TradeMentorState):
        registration = get_agent_registration(role)
        if state.get("intent") == "unknown" and registration.fallback_executor is not None:
            return await registration.fallback_executor(state, backend)
        return await invoke_specialist_subgraph(specialist_subgraphs[role], state)

    def role_runner(role: str):
        async def run(state: TradeMentorState):
            return await run_specialist(role, state)

        return run

    workflow.add_node("supervisor_route", create_supervisor_route_node(planner))
    workflow.add_node("preflight", preflight_node)
    for registration in registrations:
        workflow.add_node(registration.policy.role, role_runner(registration.policy.role))
    workflow.add_node("checkpoint_result", checkpoint_result)
    workflow.add_node("advance_task", advance_task)
    workflow.add_node("finalize", finalize_node)

    workflow.add_edge(START, "supervisor_route")
    workflow.add_edge("supervisor_route", "preflight")
    workflow.add_conditional_edges(
        "preflight",
        route_intent,
        {
            "record_buy": "execution_clerk",
            "create_watch_ma20": "watch_scout",
            "create_playbook": "skill_planner",
            "scan_playbook": "market_researcher",
            "evaluate_action": "risk_officer",
            "daily_brief": "main_coach",
            "unknown": "main_coach",
        },
    )

    for registration in registrations:
        workflow.add_edge(registration.policy.role, "checkpoint_result")
    workflow.add_conditional_edges(
        "checkpoint_result",
        route_after_checkpoint,
        {
            "advance_task": "advance_task",
            "finalize": "finalize",
        },
    )
    workflow.add_edge("advance_task", "preflight")
    workflow.add_edge("finalize", END)
    return workflow.compile()
