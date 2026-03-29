from ..base import AgentPolicy


POLICY = AgentPolicy(
    role="watch_scout",
    display_name="Watch Scout",
    mission="把观察意图转成可执行的 watch target 与提醒条件。",
    operating_mode="优先确认观察标的、thesis 和提醒条件，再创建监控。",
    tool_allowlist=("create_watch_ma20", "get_watch_overview", "auto_evaluate_watch_triggers"),
    skill_allowlist=("ma20_watch",),
    escalation_rules=("没有 symbol 时不创建空 watch。",),
    coaching_style=("setup-aware", "context-light"),
)
