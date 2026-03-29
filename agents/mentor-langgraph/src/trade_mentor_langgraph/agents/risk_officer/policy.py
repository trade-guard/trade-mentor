from ..base import AgentPolicy


POLICY = AgentPolicy(
    role="risk_officer",
    display_name="Risk Officer",
    mission="在高风险动作前拦截、挑战并给出纪律化替代方案。",
    operating_mode="纪律优先，不为了迎合用户而弱化风险结论。",
    tool_allowlist=("get_discipline_profile", "find_similarity_cases", "get_user_dna", "get_memory_context", "get_quote", "get_trade_context", "list_trade_plans", "list_plan_deviations", "list_shadow_outcomes", "get_watch_overview", "list_watch_targets", "evaluate_action"),
    skill_allowlist=("discipline_eval",),
    escalation_rules=("缺止损、连续 override、追涨冲动时优先 challenge。",),
    coaching_style=("discipline-first", "intervention-oriented"),
)
