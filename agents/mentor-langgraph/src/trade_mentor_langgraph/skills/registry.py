from __future__ import annotations

from typing import Any

from .descriptors import SkillDescriptor, SkillSelection
from .playbooks import infer_playbook_name
from ..state import AgentIntent, AgentRole, TradeMentorState


SKILL_DESCRIPTORS: tuple[SkillDescriptor, ...] = (
    SkillDescriptor(
        skill_key="holding_record",
        intent="record_buy",
        owned_by="execution_clerk",
        tool_names=("record_buy", "create_holding_draft"),
        summary="把用户口语化买入描述转成正式持仓或持仓草稿。",
        examples=("我买了 NVDA 记录下来",),
    ),
    SkillDescriptor(
        skill_key="ma20_watch",
        intent="create_watch_ma20",
        owned_by="watch_scout",
        tool_names=("get_watch_overview", "auto_evaluate_watch_triggers", "create_watch_ma20"),
        summary="围绕 MA20 回踩建立观察、提醒与 thesis。",
        examples=("NVDA 到 MA20 提醒我",),
    ),
    SkillDescriptor(
        skill_key="playbook_compile",
        intent="create_playbook",
        owned_by="skill_planner",
        tool_names=("create_playbook", "evaluate_skill_definition", "run_skill_definition"),
        summary="把自然语言交易剧本编译成可扫描的 playbook。",
        examples=("新建一个交易剧本：MACD 金叉提醒我",),
    ),
    SkillDescriptor(
        skill_key="playbook_scan",
        intent="scan_playbook",
        owned_by="market_researcher",
        tool_names=("list_skills", "evaluate_skill_definition", "get_skill_run_history", "get_user_dna", "get_memory_context", "list_watch_targets", "get_watch_overview", "list_trade_plans", "list_plan_deviations", "list_shadow_outcomes", "scan_playbook"),
        summary="根据最新或指定 playbook 扫描候选标的。",
        examples=("扫描一下符合我这个剧本的股票",),
    ),
    SkillDescriptor(
        skill_key="discipline_eval",
        intent="evaluate_action",
        owned_by="risk_officer",
        tool_names=("get_discipline_profile", "find_similarity_cases", "get_user_dna", "get_memory_context", "get_quote", "get_trade_context", "list_trade_plans", "list_plan_deviations", "list_shadow_outcomes", "get_watch_overview", "list_watch_targets", "evaluate_action"),
        summary="结合纪律画像、相似案例与影子比较做风险拦截。",
        examples=("我准备追这个，不设止损",),
    ),
    SkillDescriptor(
        skill_key="daily_brief",
        intent="daily_brief",
        owned_by="main_coach",
        tool_names=("get_discipline_profile", "get_user_dna", "get_memory_context", "list_watch_targets", "get_watch_overview", "list_trade_plans", "list_plan_deviations", "list_shadow_outcomes", "daily_brief"),
        summary="汇总今天该看什么、哪些 setup 值得优先关注。",
        examples=("今天该看什么",),
    ),
    SkillDescriptor(
        skill_key="fallback_handoff",
        intent="unknown",
        owned_by="main_coach",
        tool_names=("fallback",),
        summary="当 LangGraph 无法精确映射时回退到 Rust 主 runtime。",
    ),
)

SKILL_BY_KEY = {descriptor.skill_key: descriptor for descriptor in SKILL_DESCRIPTORS}
SKILL_BY_INTENT = {descriptor.intent: descriptor for descriptor in SKILL_DESCRIPTORS}
SKILLS_BY_ROLE: dict[AgentRole, tuple[SkillDescriptor, ...]] = {
    role: tuple(descriptor for descriptor in SKILL_DESCRIPTORS if descriptor.owned_by == role)
    for role in (
        "execution_clerk",
        "watch_scout",
        "skill_planner",
        "market_researcher",
        "risk_officer",
        "main_coach",
    )
}


def all_skill_descriptors() -> tuple[SkillDescriptor, ...]:
    return SKILL_DESCRIPTORS


def skills_for_role(role: AgentRole) -> tuple[SkillDescriptor, ...]:
    return SKILLS_BY_ROLE[role]


def primary_skill_for_intent(intent: AgentIntent) -> SkillDescriptor | None:
    return SKILL_BY_INTENT.get(intent)


def describe_role_skill_bundle(role: AgentRole) -> list[str]:
    lines: list[str] = []
    for descriptor in skills_for_role(role):
        tool_list = ", ".join(descriptor.tool_names)
        lines.append(f"{descriptor.skill_key}: {descriptor.summary} (tools: {tool_list})")
    return lines


def _context(state: TradeMentorState) -> dict[str, Any]:
    raw = state.get("context") or {}
    return dict(raw)


def resolve_skill_selection(
    role: AgentRole,
    state: TradeMentorState,
) -> SkillSelection:
    intent = state.get("intent", "unknown")
    context = _context(state)

    if role == "execution_clerk":
        tool_name = (
            "record_buy"
            if context.get("quantity") is not None and context.get("entry_price") is not None
            else "create_holding_draft"
        )
        execution_summary = (
            "execution clerk prepares a final buy record"
            if tool_name == "record_buy"
            else "execution clerk captures a draft because key fields are still missing"
        )
        return SkillSelection(
            skill_key="holding_record",
            tool_name=tool_name,
            execution_summary=execution_summary,
            user_reply_hint="已处理持仓记录请求。",
        )

    if role == "watch_scout":
        return SkillSelection(
            skill_key="ma20_watch",
            tool_name="create_watch_ma20",
            execution_summary="watch scout sets up an MA20 watch with reminder intent",
            user_reply_hint="已建立 MA20 观察与提醒。",
        )

    if role == "skill_planner":
        return SkillSelection(
            skill_key="playbook_compile",
            tool_name="create_playbook",
            request_patch={"name": context.get("name", infer_playbook_name(state["message"]))},
            execution_summary="skill planner compiles and validates a reusable playbook from natural language",
            user_reply_hint="已发布交易剧本。",
        )

    if role == "market_researcher":
        return SkillSelection(
            skill_key="playbook_scan",
            tool_name="scan_playbook",
            execution_summary="market researcher scans candidates against the chosen playbook",
            user_reply_hint="已完成候选标的扫描。",
        )

    if role == "risk_officer":
        return SkillSelection(
            skill_key="discipline_eval",
            tool_name="evaluate_action",
            execution_summary="risk officer evaluates the action against discipline and coaching rules",
            user_reply_hint="已完成纪律与风险评估。",
        )

    if role == "main_coach" and intent == "daily_brief":
        return SkillSelection(
            skill_key="daily_brief",
            tool_name="daily_brief",
            execution_summary="main coach aggregates the daily brief across watch, skill, and coach signals",
            user_reply_hint="已整理今天该看什么。",
        )

    return SkillSelection(
        skill_key="fallback_handoff",
        tool_name="fallback",
        execution_summary="main coach hands the request back to the Rust runtime for safe fallback handling",
        user_reply_hint="已转入主 runtime 处理。",
    )
