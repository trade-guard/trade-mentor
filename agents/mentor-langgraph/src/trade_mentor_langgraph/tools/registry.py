from __future__ import annotations

from typing import Any

from .descriptors import ToolDescriptor
from ..state import ToolName


TOOL_DESCRIPTORS: dict[ToolName, ToolDescriptor] = {
    "record_buy": ToolDescriptor(
        tool_name="record_buy",
        http_method="POST",
        path_template="/api/flows/record-buy",
        backend_method="record_buy",
        summary="写入正式持仓。",
    ),
    "create_holding_draft": ToolDescriptor(
        tool_name="create_holding_draft",
        http_method="POST",
        path_template="/api/trade/holdings/drafts",
        backend_method="create_holding_draft",
        summary="先写持仓草稿，等待字段补全。",
    ),
    "create_watch_ma20": ToolDescriptor(
        tool_name="create_watch_ma20",
        http_method="POST",
        path_template="/api/flows/watch/ma20",
        backend_method="create_watch_ma20",
        summary="建立 MA20 观察目标和提醒。",
    ),
    "get_watch_overview": ToolDescriptor(
        tool_name="get_watch_overview",
        http_method="GET",
        path_template="/api/watch/overview/{user_id}",
        backend_method="get_watch_overview",
        summary="读取自选股总览，包含缓存行情、指标和信号。",
    ),
    "auto_evaluate_watch_triggers": ToolDescriptor(
        tool_name="auto_evaluate_watch_triggers",
        http_method="POST",
        path_template="/api/watch/triggers/auto-evaluate",
        backend_method="auto_evaluate_watch_triggers",
        summary="基于缓存行情自动判断 watch 触发条件是否命中。",
    ),
    "create_playbook": ToolDescriptor(
        tool_name="create_playbook",
        http_method="POST",
        path_template="/api/flows/playbooks",
        backend_method="create_playbook",
        summary="创建并发布交易剧本。",
    ),
    "list_trade_plans": ToolDescriptor(
        tool_name="list_trade_plans",
        http_method="GET",
        path_template="/api/trade/users/{user_id}/plans",
        backend_method="list_trade_plans",
        summary="列出用户当前交易计划。",
    ),
    "list_plan_deviations": ToolDescriptor(
        tool_name="list_plan_deviations",
        http_method="GET",
        path_template="/api/trade/deviations/{user_id}",
        backend_method="list_plan_deviations",
        summary="列出用户近期交易计划偏离记录。",
    ),
    "list_shadow_outcomes": ToolDescriptor(
        tool_name="list_shadow_outcomes",
        http_method="GET",
        path_template="/api/trade/shadow-outcomes/{user_id}",
        backend_method="list_shadow_outcomes",
        summary="列出用户近期影子订单结果。",
    ),
    "get_discipline_profile": ToolDescriptor(
        tool_name="get_discipline_profile",
        http_method="GET",
        path_template="/api/coach/profile/{user_id}",
        backend_method="get_discipline_profile",
        summary="获取用户纪律画像。",
    ),
    "find_similarity_cases": ToolDescriptor(
        tool_name="find_similarity_cases",
        http_method="POST",
        path_template="/api/coach/similarity",
        backend_method="find_similarity_cases",
        summary="检索与当前动作相似的历史案例。",
    ),
    "get_user_dna": ToolDescriptor(
        tool_name="get_user_dna",
        http_method="GET",
        path_template="/api/memory/dna/{user_id}",
        backend_method="get_user_dna",
        summary="获取用户长期偏好 DNA。",
    ),
    "get_memory_context": ToolDescriptor(
        tool_name="get_memory_context",
        http_method="GET",
        path_template="/api/memory/context/{user_id}",
        backend_method="get_memory_context",
        summary="获取最近一次上下文摘要。",
    ),
    "get_quote": ToolDescriptor(
        tool_name="get_quote",
        http_method="GET",
        path_template="/api/market/quotes/{symbol}",
        backend_method="get_quote",
        summary="获取单个 symbol 的最新缓存行情。",
    ),
    "get_trade_context": ToolDescriptor(
        tool_name="get_trade_context",
        http_method="GET",
        path_template="/api/trade/context/{user_id}/{symbol}",
        backend_method="get_trade_context",
        summary="获取单个 symbol 的当前交易上下文快照。",
    ),
    "list_watch_targets": ToolDescriptor(
        tool_name="list_watch_targets",
        http_method="GET",
        path_template="/api/watch/targets/{user_id}",
        backend_method="list_watch_targets",
        summary="列出用户当前 watch target。",
    ),
    "list_skills": ToolDescriptor(
        tool_name="list_skills",
        http_method="GET",
        path_template="/api/skills/{user_id}",
        backend_method="list_skills",
        summary="列出用户当前可用的技能定义。",
    ),
    "get_skill_run_history": ToolDescriptor(
        tool_name="get_skill_run_history",
        http_method="GET",
        path_template="/api/skills/{skill_id}/history",
        backend_method="get_skill_run_history",
        summary="读取 skill 运行历史。",
    ),
    "evaluate_skill_definition": ToolDescriptor(
        tool_name="evaluate_skill_definition",
        http_method="GET",
        path_template="/api/skills/{skill_id}/evaluate",
        backend_method="evaluate_skill_definition",
        summary="评估 skill 定义质量。",
    ),
    "run_skill_definition": ToolDescriptor(
        tool_name="run_skill_definition",
        http_method="POST",
        path_template="/api/skills/{skill_id}/run",
        backend_method="run_skill_definition",
        summary="对 skill 做一次显式执行。",
    ),
    "scan_playbook": ToolDescriptor(
        tool_name="scan_playbook",
        http_method="POST",
        path_template="/api/skills/{skill_id}/scan",
        backend_method="scan_skill",
        summary="执行剧本扫描。",
    ),
    "evaluate_action": ToolDescriptor(
        tool_name="evaluate_action",
        http_method="POST",
        path_template="/api/coach/evaluate",
        backend_method="evaluate_action",
        summary="调用教练引擎做当前动作评估。",
    ),
    "daily_brief": ToolDescriptor(
        tool_name="daily_brief",
        http_method="GET",
        path_template="/api/inbox/brief/{user_id}",
        backend_method="daily_brief",
        summary="获取日内重点简报。",
    ),
    "fallback": ToolDescriptor(
        tool_name="fallback",
        http_method="POST",
        path_template="/api/agent/messages",
        backend_method="agent_message",
        summary="回退到 Rust 主 agent runtime。",
    ),
}


def get_tool_descriptor(tool_name: ToolName) -> ToolDescriptor:
    return TOOL_DESCRIPTORS[tool_name]


def tool_trace_params(
    *,
    user_id: str | None = None,
    skill_id: str | None = None,
    symbol: str | None = None,
) -> dict[str, str]:
    params: dict[str, str] = {}
    if user_id is not None:
        params["user_id"] = user_id
    if skill_id is not None:
        params["skill_id"] = skill_id
    if symbol is not None:
        params["symbol"] = symbol
    return params


def tool_trace_label(tool_name: ToolName, **path_params: Any) -> str:
    descriptor = get_tool_descriptor(tool_name)
    path = descriptor.path_template
    if path_params:
        try:
            path = path.format(**path_params)
        except KeyError:
            path = descriptor.path_template
    return f"{descriptor.http_method} {path}"
