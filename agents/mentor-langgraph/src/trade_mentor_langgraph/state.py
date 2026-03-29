from __future__ import annotations

from operator import add
from typing import Annotated, Any, Literal, TypedDict

AgentMode = Literal["plan_then_act", "direct_tools", "react"]
AgentIntent = Literal[
    "record_buy",
    "create_watch_ma20",
    "create_playbook",
    "scan_playbook",
    "evaluate_action",
    "daily_brief",
    "unknown",
]
AgentRole = Literal[
    "main_coach",
    "market_researcher",
    "watch_scout",
    "skill_planner",
    "risk_officer",
    "execution_clerk",
]

ToolName = Literal[
    "record_buy",
    "create_holding_draft",
    "create_watch_ma20",
    "get_watch_overview",
    "auto_evaluate_watch_triggers",
    "create_playbook",
    "list_trade_plans",
    "list_plan_deviations",
    "list_shadow_outcomes",
    "get_discipline_profile",
    "find_similarity_cases",
    "get_user_dna",
    "get_memory_context",
    "get_quote",
    "get_trade_context",
    "list_watch_targets",
    "list_skills",
    "get_skill_run_history",
    "evaluate_skill_definition",
    "run_skill_definition",
    "scan_playbook",
    "evaluate_action",
    "daily_brief",
    "fallback",
]


class ToolTrace(TypedDict, total=False):
    node: str
    role: AgentRole
    tool: str
    request: dict[str, Any]
    response: dict[str, Any]
    note: str
    error: str


class IntentTask(TypedDict):
    intent: AgentIntent
    message: str


class TradeMentorState(TypedDict, total=False):
    user_id: str
    raw_message: str
    message: str
    session_id: str | None
    mode: AgentMode
    context: dict[str, Any]
    intent: AgentIntent
    intent_tasks: list[IntentTask]
    current_task_index: int
    active_role: AgentRole
    llm_enabled: bool
    supervisor_confidence: float
    supervisor_rationale: str
    active_skill: str
    specialist_plan: dict[str, Any]
    completed_intents: Annotated[list[AgentIntent], add]
    completed_messages: Annotated[list[str], add]
    plan: Annotated[list[str], add]
    reasoning: Annotated[list[str], add]
    memory_brief: Annotated[list[str], add]
    context_bundle: dict[str, Any]
    reply_parts: Annotated[list[str], add]
    payload_parts: Annotated[list[dict[str, Any]], add]
    tool_traces: Annotated[list[ToolTrace], add]
    payload: dict[str, Any]
    reply: str
    errors: Annotated[list[str], add]
