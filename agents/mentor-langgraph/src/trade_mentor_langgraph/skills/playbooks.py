from __future__ import annotations


def infer_playbook_name(message: str) -> str:
    lowered = message.lower()
    if "macd" in lowered:
        return "MACD Playbook"
    if "ma20" in lowered:
        return "MA20 Playbook"
    return "Custom Playbook"

__all__ = ["infer_playbook_name"]
