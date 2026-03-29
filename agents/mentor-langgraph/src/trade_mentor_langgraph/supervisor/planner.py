from __future__ import annotations

import asyncio
import os
from typing import Protocol

from openai import OpenAI

from ..agents.registry import get_agent_policy
from ..config import MentorLangGraphSettings
from ..skills.registry import resolve_skill_selection
from ..state import AgentRole, AgentMode, TradeMentorState
from .models import SpecialistPlan, SupervisorDecision
from .prompts import (
    specialist_system_prompt,
    specialist_user_prompt,
    supervisor_system_prompt,
    supervisor_user_prompt,
)
from .routing import INTENT_ROLE_MAP, classify_intent


class MentorPlanner(Protocol):
    @property
    def llm_enabled(self) -> bool: ...

    async def route(self, state: TradeMentorState) -> SupervisorDecision: ...

    async def plan_specialist(
        self,
        role: AgentRole,
        state: TradeMentorState,
    ) -> SpecialistPlan: ...


def _normalize_mode(raw_mode: str | None, default_mode: str = "plan_then_act") -> AgentMode:
    if raw_mode in {"plan_then_act", "direct_tools", "react"}:
        return raw_mode
    if default_mode in {"plan_then_act", "direct_tools", "react"}:
        return default_mode  # type: ignore[return-value]
    return "plan_then_act"


def _fallback_specialist_plan(role: AgentRole, state: TradeMentorState) -> SpecialistPlan:
    selection = resolve_skill_selection(role, state)
    return SpecialistPlan(
        role=role,
        tool_name=selection.tool_name,
        skill_key=selection.skill_key,
        request_patch=selection.request_patch,
        execution_summary=selection.execution_summary,
        user_reply_hint=selection.user_reply_hint,
    )


class DeterministicPlanner:
    def __init__(self, default_mode: str = "plan_then_act") -> None:
        self._default_mode = default_mode

    @property
    def llm_enabled(self) -> bool:
        return False

    async def route(self, state: TradeMentorState) -> SupervisorDecision:
        intent = classify_intent(state["message"])
        return SupervisorDecision(
            intent=intent,
            active_role=INTENT_ROLE_MAP[intent],
            mode=_normalize_mode(state.get("mode"), self._default_mode),
            confidence=0.65,
            rationale="deterministic keyword routing",
        )

    async def plan_specialist(
        self,
        role: AgentRole,
        state: TradeMentorState,
    ) -> SpecialistPlan:
        return _fallback_specialist_plan(role, state)


class OpenAIPlanner:
    def __init__(
        self,
        *,
        api_key: str | None,
        supervisor_model: str,
        specialist_model: str,
        default_mode: str = "plan_then_act",
    ) -> None:
        self._client = OpenAI(api_key=api_key)
        self._supervisor_model = supervisor_model
        self._specialist_model = specialist_model
        self._default_mode = default_mode

    @property
    def llm_enabled(self) -> bool:
        return True

    async def route(self, state: TradeMentorState) -> SupervisorDecision:
        response = await asyncio.to_thread(
            self._client.responses.parse,
            model=self._supervisor_model,
            input=[
                {"role": "system", "content": supervisor_system_prompt()},
                {"role": "user", "content": supervisor_user_prompt(state)},
            ],
            text_format=SupervisorDecision,
        )
        decision = response.output_parsed
        decision.mode = _normalize_mode(state.get("mode"), decision.mode)
        return decision

    async def plan_specialist(
        self,
        role: AgentRole,
        state: TradeMentorState,
    ) -> SpecialistPlan:
        response = await asyncio.to_thread(
            self._client.responses.parse,
            model=self._specialist_model,
            input=[
                {"role": "system", "content": specialist_system_prompt(role)},
                {"role": "user", "content": specialist_user_prompt(role, state)},
            ],
            text_format=SpecialistPlan,
        )
        plan = response.output_parsed
        fallback = _fallback_specialist_plan(role, state)
        allowed_tools = set(get_agent_policy(role).tool_allowlist)

        if plan.role != role or plan.tool_name not in allowed_tools:
            return fallback

        if not plan.skill_key:
            plan.skill_key = fallback.skill_key
        if not plan.execution_summary:
            plan.execution_summary = fallback.execution_summary
        if not plan.user_reply_hint:
            plan.user_reply_hint = fallback.user_reply_hint
        return plan


def build_default_planner(settings: MentorLangGraphSettings) -> MentorPlanner:
    api_key = settings.openai_api_key or os.getenv("OPENAI_API_KEY")
    if settings.enable_llm_planner and api_key:
        return OpenAIPlanner(
            api_key=api_key,
            supervisor_model=settings.openai_supervisor_model,
            specialist_model=settings.openai_specialist_model,
            default_mode=settings.default_mode,
        )
    return DeterministicPlanner(default_mode=settings.default_mode)
