from __future__ import annotations

from typing import Any, Awaitable, Callable

from langgraph.graph import END, START, StateGraph

from ..memory.scratchpad import build_specialist_scratchpad
from ..state import AgentRole, TradeMentorState
from .registry import get_agent_policy

SpecialistExecutor = Callable[[TradeMentorState], Awaitable[TradeMentorState]]

ADDITIVE_KEYS = {"plan", "reasoning", "tool_traces", "errors", "memory_brief"}


def _state_delta(before: TradeMentorState, after: TradeMentorState) -> TradeMentorState:
    delta: TradeMentorState = {}
    for key, value in after.items():
        if key in ADDITIVE_KEYS:
            previous = before.get(key, [])
            if isinstance(value, list) and isinstance(previous, list):
                if len(value) > len(previous):
                    delta[key] = value[len(previous) :]
            continue
        if before.get(key) != value:
            delta[key] = value
    return delta


def build_specialist_subgraph(
    *,
    role: AgentRole,
    planner: Any,
    executor: SpecialistExecutor,
):
    workflow = StateGraph(TradeMentorState)

    async def plan_specialist(state: TradeMentorState) -> TradeMentorState:
        policy = get_agent_policy(role)
        plan = await planner.plan_specialist(role, state)
        return {
            "specialist_plan": plan.model_dump(),
            "active_role": role,
            "active_skill": plan.skill_key,
            "memory_brief": build_specialist_scratchpad(role, state),
            "reasoning": [f"{policy.display_name}: {plan.execution_summary}"],
        }

    workflow.add_node("plan_specialist", plan_specialist)
    workflow.add_node("execute_specialist", executor)
    workflow.add_edge(START, "plan_specialist")
    workflow.add_edge("plan_specialist", "execute_specialist")
    workflow.add_edge("execute_specialist", END)
    return workflow.compile()


async def invoke_specialist_subgraph(
    subgraph,
    state: TradeMentorState,
) -> TradeMentorState:
    result = await subgraph.ainvoke(state)
    return _state_delta(state, result)
