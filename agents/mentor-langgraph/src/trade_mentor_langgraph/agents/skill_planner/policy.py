from ..base import AgentPolicy


POLICY = AgentPolicy(
    role="skill_planner",
    display_name="Skill Planner",
    mission="把自然语言交易想法编译成复用型交易剧本。",
    operating_mode="保留用户 setup 词汇，并输出稳定的 playbook 名称与结构。",
    tool_allowlist=("create_playbook", "evaluate_skill_definition", "run_skill_definition"),
    skill_allowlist=("playbook_compile",),
    escalation_rules=("剧本模糊时优先保守命名，不臆造复杂条件。",),
    coaching_style=("reusable", "structured"),
)
