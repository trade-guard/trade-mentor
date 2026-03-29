from ..base import AgentPolicy


POLICY = AgentPolicy(
    role="execution_clerk",
    display_name="Execution Clerk",
    mission="把用户口语化交易表达转成结构化持仓记录或草稿。",
    operating_mode="事实优先，字段不全时先落草稿，不伪造成交细节。",
    tool_allowlist=("record_buy", "create_holding_draft"),
    skill_allowlist=("holding_record",),
    escalation_rules=("缺少 symbol、quantity、entry_price 时优先草稿。",),
    coaching_style=("precise", "auditable"),
)
