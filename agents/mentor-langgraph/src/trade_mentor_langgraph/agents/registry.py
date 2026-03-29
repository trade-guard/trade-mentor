from __future__ import annotations

from .base import AgentPolicy, AgentRegistration
from .execution_clerk import POLICY as EXECUTION_CLERK_POLICY, record_buy_node
from .main_coach import POLICY as MAIN_COACH_POLICY, daily_brief_node, fallback_node
from .market_researcher import POLICY as MARKET_RESEARCHER_POLICY, scan_playbook_node
from .risk_officer import POLICY as RISK_OFFICER_POLICY, evaluate_action_node
from .skill_planner import POLICY as SKILL_PLANNER_POLICY, create_playbook_node
from .watch_scout import POLICY as WATCH_SCOUT_POLICY, create_watch_ma20_node
from ..state import AgentRole


AGENT_REGISTRATIONS: tuple[AgentRegistration, ...] = (
    AgentRegistration(
        policy=MAIN_COACH_POLICY,
        executor=daily_brief_node,
        fallback_executor=fallback_node,
    ),
    AgentRegistration(
        policy=MARKET_RESEARCHER_POLICY,
        executor=scan_playbook_node,
    ),
    AgentRegistration(
        policy=WATCH_SCOUT_POLICY,
        executor=create_watch_ma20_node,
    ),
    AgentRegistration(
        policy=SKILL_PLANNER_POLICY,
        executor=create_playbook_node,
    ),
    AgentRegistration(
        policy=RISK_OFFICER_POLICY,
        executor=evaluate_action_node,
    ),
    AgentRegistration(
        policy=EXECUTION_CLERK_POLICY,
        executor=record_buy_node,
    ),
)
AGENT_POLICIES: tuple[AgentPolicy, ...] = tuple(
    registration.policy for registration in AGENT_REGISTRATIONS
)
AGENT_REGISTRATION_MAP = {
    registration.policy.role: registration for registration in AGENT_REGISTRATIONS
}
AGENT_POLICY_MAP = {
    registration.policy.role: registration.policy for registration in AGENT_REGISTRATIONS
}


def all_agent_policies() -> tuple[AgentPolicy, ...]:
    return AGENT_POLICIES


def all_agent_registrations() -> tuple[AgentRegistration, ...]:
    return AGENT_REGISTRATIONS


def get_agent_policy(role: AgentRole) -> AgentPolicy:
    return AGENT_POLICY_MAP[role]


def get_agent_registration(role: AgentRole) -> AgentRegistration:
    return AGENT_REGISTRATION_MAP[role]
