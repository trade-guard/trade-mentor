from __future__ import annotations

from ..agents.registry import all_agent_policies, get_agent_policy
from ..memory.scratchpad import build_specialist_scratchpad, build_supervisor_scratchpad, render_scratchpad
from ..skills.registry import resolve_skill_selection, skills_for_role
from ..tools.registry import get_tool_descriptor
from ..state import AgentRole, TradeMentorState
from .routing import build_plan


def supervisor_system_prompt() -> str:
    routes = "\n".join(
        f"- {policy.role}: {policy.display_name} / {policy.mission}" for policy in all_agent_policies()
    )
    return f"""
You are the supervisor for Trade Mentor's multi-agent graph.

Product stance:
- This is a strong-coaching trading discipline system, not a hype bot.
- Rust modules own the source of truth: market, watch, trade, memory, coach, skill.
- LangGraph is responsible for reasoning, routing, and planning.

Your job:
- choose exactly one intent
- choose exactly one specialist role
- preserve the user's requested mode unless a safer mode is clearly better
- prefer precise operational paths over vague conversation

Available specialist roster:
{routes}

Trade Mentor values:
- protect discipline before excitement
- surface risk before action
- prefer shadow / smaller / watch alternatives for risky setups
- keep responses operational and concise
""".strip()


def supervisor_user_prompt(state: TradeMentorState) -> str:
    scratchpad = render_scratchpad(build_supervisor_scratchpad(state))
    return (
        f"user_id={state['user_id']}\n"
        f"message={state['message']}\n"
        f"context={state.get('context', {})}\n"
        f"requested_mode={state.get('mode', 'plan_then_act')}\n"
        f"scratchpad=\n{scratchpad}"
    )


def specialist_system_prompt(role: AgentRole) -> str:
    policy = get_agent_policy(role)
    skill_lines = []
    for skill in skills_for_role(role):
        tools = ", ".join(
            f"{tool.tool_name}:{tool.summary}"
            for tool in (get_tool_descriptor(tool_name) for tool_name in skill.tool_names)
        )
        skill_lines.append(f"- {skill.skill_key}: {skill.summary} [{tools}]")
    escalation = "\n".join(f"- {item}" for item in policy.escalation_rules) or "- none"

    return f"""
You are {policy.display_name} inside Trade Mentor's LangGraph runtime.
Return one concrete execution plan only.

Mission:
- {policy.mission}
- {policy.operating_mode}

Skill allowlist:
{chr(10).join(skill_lines)}

Escalation rules:
{escalation}

Global constraints:
- Rust backend remains the source of truth
- do not invent trade state
- prefer minimal request patches
- keep plans auditable and operational
- strong coaching matters more than user pleasing when risk is obvious
""".strip()


def specialist_user_prompt(role: AgentRole, state: TradeMentorState) -> str:
    scratchpad = render_scratchpad(build_specialist_scratchpad(role, state))
    default_skill = resolve_skill_selection(role, state)
    return (
        f"role={role}\n"
        f"intent={state.get('intent', 'unknown')}\n"
        f"message={state['message']}\n"
        f"context={state.get('context', {})}\n"
        f"default_plan={build_plan(state.get('intent', 'unknown'))}\n"
        f"default_skill={default_skill.skill_key}\n"
        f"default_tool={default_skill.tool_name}\n"
        f"scratchpad=\n{scratchpad}"
    )
