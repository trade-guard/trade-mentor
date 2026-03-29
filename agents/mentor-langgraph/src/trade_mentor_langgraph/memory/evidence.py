from __future__ import annotations

from typing import Any

from ..state import TradeMentorState


def _context(state: TradeMentorState) -> dict[str, Any]:
    raw = state.get("context") or {}
    return dict(raw)


def build_context_evidence(state: TradeMentorState) -> list[str]:
    context = _context(state)
    lines: list[str] = []

    if symbol := context.get("symbol"):
        lines.append(f"focus_symbol={symbol}")
    if setup_tag := context.get("setup_tag"):
        lines.append(f"setup_tag={setup_tag}")
    if skill_id := context.get("skill_id"):
        lines.append(f"skill_id={skill_id}")
    if symbols := context.get("symbols"):
        lines.append(f"candidate_symbols={symbols}")
    if quantity := context.get("quantity"):
        lines.append(f"quantity={quantity}")
    if entry_price := context.get("entry_price"):
        lines.append(f"entry_price={entry_price}")
    if stop_loss := context.get("stop_loss"):
        lines.append(f"stop_loss={stop_loss}")
    if take_profit := context.get("take_profit"):
        lines.append(f"take_profit={take_profit}")

    return lines


def build_coaching_evidence(state: TradeMentorState) -> list[str]:
    context = _context(state)
    message = state.get("message", "")
    lines: list[str] = []

    if context.get("override_count", 0):
        lines.append(f"override_count={context['override_count']}")
    if context.get("stop_loss") in (None, "", 0) and (
        "不设止损" in message or "追这个" in message or "买" in message
    ):
        lines.append("risk_signal=missing_stop_loss")
    if state.get("intent") == "evaluate_action":
        lines.append("coach_focus=discipline_first")
    if state.get("intent") == "scan_playbook":
        lines.append("ranking_signal=prefer user-proven setups")
    if state.get("supervisor_rationale"):
        lines.append(f"supervisor_rationale={state['supervisor_rationale']}")

    return lines
