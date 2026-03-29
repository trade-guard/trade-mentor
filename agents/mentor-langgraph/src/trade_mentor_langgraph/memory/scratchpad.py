from __future__ import annotations

from ..agents.registry import get_agent_policy
from ..skills.registry import describe_role_skill_bundle, primary_skill_for_intent
from ..state import AgentRole, TradeMentorState
from .evidence import build_coaching_evidence, build_context_evidence


def _dedupe(lines: list[str]) -> list[str]:
    seen: set[str] = set()
    result: list[str] = []
    for line in lines:
        if line and line not in seen:
            seen.add(line)
            result.append(line)
    return result


def render_scratchpad(lines: list[str]) -> str:
    if not lines:
        return "- none"
    return "\n".join(f"- {line}" for line in lines)


def build_supervisor_scratchpad(state: TradeMentorState) -> list[str]:
    lines = [
        f"requested_mode={state.get('mode', 'plan_then_act')}",
        f"message={state.get('message', '')}",
    ]
    if state.get("session_id"):
        lines.append(f"session_id={state['session_id']}")

    skill = primary_skill_for_intent(state.get("intent", "unknown"))
    if skill is not None:
        lines.append(f"primary_skill={skill.skill_key}")
        lines.append(f"skill_summary={skill.summary}")

    lines.extend(build_context_evidence(state))
    lines.extend(build_coaching_evidence(state))
    return _dedupe(lines)


def build_specialist_scratchpad(role: AgentRole, state: TradeMentorState) -> list[str]:
    policy = get_agent_policy(role)
    lines = [
        f"agent={policy.display_name}",
        f"mission={policy.mission}",
        f"operating_mode={policy.operating_mode}",
    ]
    lines.extend(describe_role_skill_bundle(role))
    lines.extend(build_context_evidence(state))
    lines.extend(build_coaching_evidence(state))
    return _dedupe(lines)
