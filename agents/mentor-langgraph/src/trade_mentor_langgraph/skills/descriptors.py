from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

from ..state import AgentIntent, AgentRole, ToolName


@dataclass(frozen=True)
class SkillDescriptor:
    skill_key: str
    intent: AgentIntent
    owned_by: AgentRole
    tool_names: tuple[ToolName, ...]
    summary: str
    examples: tuple[str, ...] = ()


@dataclass(frozen=True)
class SkillSelection:
    skill_key: str
    tool_name: ToolName
    execution_summary: str
    user_reply_hint: str
    request_patch: dict[str, Any] = field(default_factory=dict)
