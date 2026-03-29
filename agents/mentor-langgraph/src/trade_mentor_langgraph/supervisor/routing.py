from __future__ import annotations

import re
from typing import cast

from ..state import AgentIntent, AgentMode, AgentRole, IntentTask, TradeMentorState


INTENT_ROLE_MAP: dict[AgentIntent, AgentRole] = {
    "record_buy": "execution_clerk",
    "create_watch_ma20": "watch_scout",
    "create_playbook": "skill_planner",
    "scan_playbook": "market_researcher",
    "evaluate_action": "risk_officer",
    "daily_brief": "main_coach",
    "unknown": "main_coach",
}


def normalize_mode(raw_mode: str | None) -> AgentMode:
    if raw_mode in {"plan_then_act", "direct_tools", "react"}:
        return cast(AgentMode, raw_mode)
    return "plan_then_act"


def classify_intent(message: str) -> AgentIntent:
    normalized = message.lower()
    if (
        ("买了" in normalized or "建仓" in normalized or "record" in normalized)
        and ("记录" in normalized or "记" in normalized or "下来" in normalized)
    ):
        return "record_buy"
    if ("新建" in normalized or "创建" in normalized) and (
        "剧本" in normalized or "playbook" in normalized
    ):
        return "create_playbook"
    if "ma20" in normalized and "提醒" in normalized:
        return "create_watch_ma20"
    if "扫描" in normalized and (
        "剧本" in normalized or "票" in normalized or "标的" in normalized
    ):
        return "scan_playbook"
    if (
        "值不值得" in normalized
        or "不设止损" in normalized
        or "追这个" in normalized
        or "该不该" in normalized
    ):
        return "evaluate_action"
    if "今天" in normalized and ("看什么" in normalized or "该看" in normalized):
        return "daily_brief"
    return "unknown"


def classify_intents(message: str) -> list[IntentTask]:
    raw = message.strip()
    if not raw:
        return [{"intent": "unknown", "message": message}]

    segments = [
        segment.strip(" ，。；;、\n\t")
        for segment in re.split(r"(?:然后|接着|并且|并|同时|顺便再|顺便|再来|之后|;|；|\n)", raw)
        if segment.strip(" ，。；;、\n\t")
    ]

    tasks: list[IntentTask] = []
    for segment in segments:
        intent = classify_intent(segment)
        if intent == "unknown":
            continue
        tasks.append({"intent": intent, "message": segment})

    if tasks:
        return tasks
    return [{"intent": classify_intent(raw), "message": raw}]


def route_intent(state: TradeMentorState) -> AgentIntent:
    return state.get("intent", "unknown")


def build_plan(intent: AgentIntent) -> list[str]:
    if intent == "record_buy":
        return [
            "解析 symbol 和仓位字段",
            "写入 trade 持仓或草稿",
            "同步 coach 与 market 订阅",
        ]
    if intent == "create_watch_ma20":
        return [
            "确认标的与 thesis",
            "创建 watch target",
            "附加 MA20 提醒策略",
        ]
    if intent == "create_playbook":
        return [
            "把自然语言剧本编译成 skill 草稿",
            "发布 skill definition",
            "把 setup 写入 coach 偏好",
        ]
    if intent == "scan_playbook":
        return [
            "定位 skill definition",
            "扫描 watchlist 或指定标的",
            "返回 coach 排序后的候选列表",
        ]
    if intent == "evaluate_action":
        return [
            "抽取计划动作与风险字段",
            "交给 coach 做纪律评估",
            "生成 challenge 或 no-trade 输出",
        ]
    if intent == "daily_brief":
        return [
            "聚合 watch / skill / coach 重点",
            "生成当日 brief 卡片",
        ]
    return ["无法直接映射，转入 fallback agent 路径"]
