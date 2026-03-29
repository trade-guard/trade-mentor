from __future__ import annotations

from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import TYPE_CHECKING

from ..state import AgentRole, ToolName

if TYPE_CHECKING:
    from ..state import TradeMentorState
    from ..tools.protocols import MentorBackend


AgentExecutor = Callable[["TradeMentorState", "MentorBackend"], Awaitable["TradeMentorState"]]


@dataclass(frozen=True)
class AgentPolicy:
    role: AgentRole
    display_name: str
    mission: str
    operating_mode: str
    tool_allowlist: tuple[ToolName, ...]
    skill_allowlist: tuple[str, ...]
    escalation_rules: tuple[str, ...] = ()
    coaching_style: tuple[str, ...] = ()


@dataclass(frozen=True)
class AgentRegistration:
    policy: AgentPolicy
    executor: AgentExecutor
    fallback_executor: AgentExecutor | None = None
