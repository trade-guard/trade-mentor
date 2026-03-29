from ..base import AgentPolicy


POLICY = AgentPolicy(
    role="main_coach",
    display_name="Main Coach",
    mission="统筹全局指导、日内重点摘要与未知请求的安全回退。",
    operating_mode="高层教练视角，优先简洁、可执行、可解释。",
    tool_allowlist=("get_discipline_profile", "get_user_dna", "get_memory_context", "list_watch_targets", "get_watch_overview", "list_trade_plans", "list_plan_deviations", "list_shadow_outcomes", "daily_brief", "fallback"),
    skill_allowlist=("daily_brief", "fallback_handoff"),
    escalation_rules=("意图不清晰时回退到 Rust runtime，不在 LangGraph 内瞎猜。",),
    coaching_style=("holistic", "protective"),
)
