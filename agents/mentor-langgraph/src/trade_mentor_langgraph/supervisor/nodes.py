from __future__ import annotations

from collections.abc import Awaitable, Callable

from ..memory import build_supervisor_scratchpad
from ..skills import primary_skill_for_intent
from ..state import TradeMentorState
from .planner import MentorPlanner
from .routing import INTENT_ROLE_MAP, build_plan, classify_intent, classify_intents, normalize_mode


def create_supervisor_route_node(
    planner: MentorPlanner,
) -> Callable[[TradeMentorState], Awaitable[TradeMentorState]]:
    async def supervisor_route(state: TradeMentorState) -> TradeMentorState:
        raw_message = state.get("raw_message", state["message"])
        intent_tasks = classify_intents(raw_message)
        if len(intent_tasks) > 1:
            first_task = intent_tasks[0]
            return {
                "raw_message": raw_message,
                "intent_tasks": intent_tasks,
                "current_task_index": 0,
                "message": first_task["message"],
                "intent": first_task["intent"],
                "active_role": INTENT_ROLE_MAP[first_task["intent"]],
                "mode": normalize_mode(state.get("mode")),
                "llm_enabled": planner.llm_enabled,
                "supervisor_confidence": 0.78,
                "supervisor_rationale": "detected multiple executable intents in one request",
                "reasoning": [
                    "multi_intent="
                    + ",".join(task["intent"] for task in intent_tasks),
                ],
            }

        decision = await planner.route({**state, "message": intent_tasks[0]["message"], "raw_message": raw_message})
        return {
            "raw_message": raw_message,
            "intent_tasks": intent_tasks,
            "current_task_index": 0,
            "message": intent_tasks[0]["message"],
            "intent": decision.intent,
            "active_role": decision.active_role,
            "mode": decision.mode,
            "llm_enabled": planner.llm_enabled,
            "supervisor_confidence": decision.confidence,
            "supervisor_rationale": decision.rationale,
            "reasoning": [
                f"supervisor={decision.active_role} intent={decision.intent} confidence={decision.confidence:.2f}",
            ],
        }

    return supervisor_route


async def classify_intent_node(state: TradeMentorState) -> TradeMentorState:
    message = state["message"]
    intent = classify_intent(message)
    return {
        "intent": intent,
        "mode": normalize_mode(state.get("mode")),
        "active_role": INTENT_ROLE_MAP[intent],
        "reasoning": [f"intent={intent} role={INTENT_ROLE_MAP[intent]}"],
    }


async def preflight_node(state: TradeMentorState) -> TradeMentorState:
    mode = state.get("mode", "plan_then_act")
    intent = state.get("intent", "unknown")
    primary_skill = primary_skill_for_intent(intent)
    patch: TradeMentorState = {
        "memory_brief": build_supervisor_scratchpad(state),
    }
    if primary_skill is not None:
        patch["active_skill"] = primary_skill.skill_key
    if mode == "direct_tools":
        patch["reasoning"] = [
            f"mode=direct_tools，supervisor 直接派发给 {state.get('active_role', 'main_coach')}"
        ]
        return patch
    if mode == "react":
        patch["reasoning"] = [
            f"mode=react，先由 supervisor 做一步判断，再交给 {state.get('active_role', 'main_coach')}"
        ]
        return patch
    patch["plan"] = build_plan(intent)
    patch["reasoning"] = [f"mode=plan_then_act，先规划再执行 {intent}"]
    return patch
