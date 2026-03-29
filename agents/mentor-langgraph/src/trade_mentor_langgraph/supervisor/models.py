from __future__ import annotations

from typing import Any

from pydantic import BaseModel, Field

from ..state import AgentIntent, AgentMode, AgentRole, ToolName


class SupervisorDecision(BaseModel):
    intent: AgentIntent
    active_role: AgentRole
    mode: AgentMode
    confidence: float = Field(ge=0.0, le=1.0)
    rationale: str


class SpecialistPlan(BaseModel):
    role: AgentRole
    tool_name: ToolName
    skill_key: str
    request_patch: dict[str, Any] = Field(default_factory=dict)
    execution_summary: str
    user_reply_hint: str
